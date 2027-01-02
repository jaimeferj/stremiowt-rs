# Protocol 3.6

What StremioWT 4.2.x says on the wire, taken from its source at commit
[`c29683a`](https://github.com/ilysay/stremio-watch-together/tree/c29683a0f59e3093c366e18e7eb4a428c68357a9).
`interop/fetch-upstream.sh` puts that source in `interop/upstream/`; file names below are relative to it.
When this document and the source disagree, the source is right: fix the document.

## 1. Roles

- The **host** runs the **relay**, an HTTP server that passes messages between the people in a room. It never
  looks at most of them.
- Everyone, the host included, runs a **session**: a client of the relay, tied to the script in Stremio's page.
- The host reaches its relay on `127.0.0.1`; friends reach it through a Cloudflare tunnel or the local network.

The host is whoever polls with the id the relay was told about (`HostId`). That id never travels to others.

## 2. Values and JSON

The original uses .NET's `System.Text.Json` with its default escaping, over loosely typed dictionaries.
`wt-protocol` reproduces it and `interop/golden.sh` checks it against the real code.

- **Strings**: printable ASCII is written as is, except `"`, `&`, `'`, `+`, `<`, `>`, `\` and `` ` ``. Those and
  everything outside ASCII become `\uXXXX` with upper-case digits (`"` is `\u0022`), pairs for characters
  above U+FFFF, `�` for half a pair. `\b \t \n \f \r \\` keep the short form. `/` is not escaped.
- **Numbers**: integers that fit 64 bits stay integers; anything else is a 28-digit decimal, and keeps the
  zeros it was written with (`1.50`). One too large for a decimal, such as `1e300`, cannot be read. A number made by
  the program is a double, in its shortest form: `42000`, `1E-05`, `1.23E+17`.
- **Objects** keep their key order. A repeated key takes the last value in the first position.
- 64 levels of nesting can be read, the message itself included, but only 63 written (a 64th if it is empty).
- Lengths are counted in UTF-16 units.

The Windows program runs on .NET Framework 4.8, whose serializer (`JavaScriptSerializer`) writes the same content as other text.
Never compare text from a client; read it. What differs:

- Only control characters, `"`, `&`, `'`, `<`, `>`, `\`, U+0085, U+2028 and U+2029 are escaped, with lower-case digits (`\u003c`) and
  `\"` for the quote. Accents and emoji go out as they are.
- Doubles have 15 digits if those are enough, else 17.
- It can read 100 levels, and at most 1,000 members in one object. Text that looks like `"\/Date(5)\/"` is a date to it. Only Android
  escapes `/`, so it takes someone there who types exactly `/Date(5)/` in the chat.

`interop/golden.sh` checks both directions with Microsoft's published source of that code: we read what Windows writes, and Windows reads
what we write, as the same content (`tests/golden/netfx.tsv`).

The Android program uses Android's `org.json`: `/` goes out as `\/`, control characters are escaped, all other text goes out as it is. It
only sends text, whole numbers, `true` and `false`. The same values were taken through that code once (Android 14, 4,900 texts), with no
difference in either direction.

## 3. The relay (`src/Network/Relay.cs`)

HTTP/1.1, one request per connection. Listens on port 8787, or on a free one if it is taken.

### 3.1 Requests and answers

A head is read up to 16,384 bytes. A longer or unfinished one, or a request line with fewer than two parts,
closes the connection without an answer. The HTTP version is not looked at. Header names ignore case; the first of a
repeated header wins. In the query, parts without `=` are ignored, the first of a repeated key wins, keys are not
decoded, and in values `+` is a space before `%XX` is decoded (an invalid `%` sequence stays as it is).

Every answer has these headers in this order, 204 included:

```
HTTP/1.1 {status}
Content-Type: text/plain; charset=utf-8        (application/json; charset=utf-8 for a poll's 200)
Cache-Control: no-store
Access-Control-Allow-Origin: *
Content-Length: {bytes}
Connection: close
```

Checks run in this order:

| Case | Status | Body |
|---|---|---|
| path is not `/r/{room}/poll` or `/r/{room}/send` | `200 OK` for `/`, else `404 Not Found` | `Stremio Watch Together relay\n` |
| room (upper-cased) is not `[A-Z0-9]{3,16}`, or `id` is empty or over 64 | `400 Bad Request` | `bad room or id` |
| not `GET …/poll` nor `POST …/send` | `405 Method Not Allowed` | empty |

Path and room are matched by .NET patterns that end in `$`, which lets one line feed through at the end. A room with
one is another room.

### 3.2 `GET /r/{room}/poll?id=&name=&v=3.6`

| Case | Status | Body |
|---|---|---|
| `v` is not `3.6` | `409 Conflict` | `3.6` |
| a new id, and 20 people are in the room | `403 Forbidden` | `salon plein` |
| otherwise | `200 OK` | a JSON array of messages, possibly `[]` |

- `name`: blank becomes `Invité`; cut to 32. The one given on joining stays, whatever later polls say.
- A new id joins: `presence` goes to everyone, the newcomer included, and this first poll answers at once.
- A later poll answers at once if something is queued, else it is held for up to 25 s.
- Two polls for one id: the older is let go and answers `[]`; the newer keeps the queue.
- 200 messages are kept per person; later ones are lost until the next poll.
- Whoever has no poll open and gave no sign for more than 45 s is removed, checked every 5 s, and `presence` says so.
  A sign is a poll beginning or ending, or a `send` whose body arrived whole, even one that is refused or dropped.
  All who go in one check are removed before the first of them is announced.
- The relay does not notice that a held poll's client is gone: the poll counts as open until it ends, and takes the
  queue with it.

### 3.3 `POST /r/{room}/send?id=`

The body is one JSON object with a string `type`. One without it is delivered all the same. Checked in this order:

| Case | Status | Body |
|---|---|---|
| `Content-Length` missing, unreadable, not positive or over 8192 | `400 Bad Request` | `bad length` |
| shorter body than announced | closed without an answer | |
| `id` is not in the room | `403 Forbidden` | `not in room` |
| not JSON, or a number in it is too large (section 2) | `400 Bad Request` | `bad json` |
| not an object | `400 Bad Request` | `bad msg` |
| dropped by a rule below | `204 No Content` | empty |
| nested too deeply to be written again (section 2) | closed without an answer | |
| delivered | `204 No Content` | empty |

A sender is not told that a message was dropped. The rules:

1. **Host only**, always: `admin`, `wait`, `go`, `roulette-ask`, `roulette-check`, `roulette-spin`,
   `roulette-open`, `roulette-error`, `roulette-vote-open`, `roulette-votes`, `roulette-vetoed`,
   `roulette-request`, `roulette-list`, `roulette-list-clear`.
2. **Host controls**: while on, `open`, `play`, `pause` and `seek` from anyone but the host.
3. **Flood**: `chat`, `roulette-react`, `roulette-list-add` and `roulette-list-remove` share 5 messages per 10 s
   and person. One that is dropped does not count; one that cannot be written does.

What is left gets `from` (the sender's name, replacing any `from` it had) and goes to everyone but the sender.

`presence` is the only message the relay writes: `{type, event: "join"|"leave", who, members: [name…]}`. It has no `from`, which tells it apart from
one that somebody in the room made up. Our relay also writes `rs-call-gone`, for somebody who did not say it themselves, and drops what somebody says about
another person's place in the call: see [CALLS.md](CALLS.md#who-is-in-it). It gives `rs-pong` only to whoever it is `to`, and `rs-ping` to nobody who polls
like the original or has 100 messages waiting. The roulette's own rules for `rs-roulette-*` are in section 6.

## 4. Host controls

**Off by default, on every platform.** Guests can then open, play, pause and seek for the whole room, and the
host's player follows. The host can switch it on and off at any time; the protocol is the same either way.
The original's Linux app forces it on (`linux/MainWindow.cs:266`, `linux/MainWindow.Panel.cs:87`). Do not copy
that: no forced switch, and no `adminLocked` in the panel's state.

When the host switches it, the relay applies rule 2 from then on, the host's page gets `admin`, and the room gets
`{type: "admin", on}`. While it is on, the host repeats `{admin, on: true}` whenever someone joins. A guest passes
it to its page, which then blocks the guest's own controls.

## 5. The session (`src/Session/`)

### 5.1 Connection

The client id is 16 hexadecimal characters (Android: 32). Polls follow one another, each with 40 s to answer.
409, and 403 with `plein` in the body, end the session. Any other failure shows as disconnected and is retried after
1.5 s. When the relay hangs up without an answer, .NET itself asks four times in a row before that counts as one failure.
Posts carry `Content-Type: application/json; charset=utf-8` and `Content-Length`; a failed post is logged and not retried.

A session shows as connected again once a poll is answered. In a silent room that takes up to 25 s.

On each connection or reconnection, before the first messages are read: `info` is posted, the page gets `status`,
and a guest posts `need-sync` 300 ms later.

### 5.2 Messages in a room

`from` is left out below: every message that arrives has it. "Page" means the message is what the page wrote,
unchanged.

| Type | From | Fields | Sent when |
|---|---|---|---|
| `open` | anyone (page) | `private, hash, v5?` | a video is opened |
| `play`, `pause` | anyone (page) | `time, hash, v5?` | |
| `seek` | anyone (page) | `time, paused, hash, v5?` | |
| `need-sync` | guest; anyone (page) | | a guest joins or its Stremio is back; or the page asks. A host posts its own page's too, and nobody answers |
| `buffer` | guest (page) | `on: true, progress, hash, v5?` or `on: false, time?, hash, v5?` | loading starts, moves on, ends (`time` after a reserve) |
| `sync` | host | page state (`hash, v5?, paused, time, length`), then `force` | every 5 s (`force: false`); answering `need-sync` (`true`) |
| `wait` | host | `names, progress: {name: 0–100}` | the people waited for, or their progress, changed |
| `go` | host | `paused, time?, hash?, exact?` | nobody is waited for any more |
| `admin` | host | `on` | see section 4 |
| `chat` | anyone | `text, gif` (`null` if none) | |
| `info` | anyone | `shell: "4"\|"5"\|"web"` | on connecting, and when someone joins |
| `slow` | anyone | `speed, need, peers` | our torrent is too slow, once per video |
| `rating` | anyone | `imdb, title, rating` | someone rates a film |
| `roulette-*` | | | section 6 |
| `rs-call-*` | anyone, `rs-call-relay` only whoever opened the room | | only ours: who is in the call, see [CALLS.md](CALLS.md#who-is-in-it) |
| `rs-ping` | anyone | `id, at` | only ours: every 2 s while the panel shows [the ping](adr/ping-in-the-room.md). `id` is random for each session, `at` is the sender's own clock |
| `rs-pong` | anyone | `to, id, at` | only ours: at once after an `rs-ping`, with its `id` and `at`. `to` is who asked |
| `rs-…` | anyone | | not the original's, whose page passes over them: [a shared subtitle](SUBTITLES.md) |

Times are milliseconds. `hash` is Stremio's address (`#/player/…`); `v5` is the same video for the other Stremio.

### 5.3 What a session does with them

- `sync`, `go`, `open`, `play`, `pause`, `seek` and **unknown types** go to the page with `receivedAt` (Unix ms) added.
  A `time` that is not a number loses the message, except on an unforced `sync`. Our program adds `timed: true` if the relay
  says when the message was sent ([FAST.md](FAST.md#7-time)). A `sync` gets it only while everyone has agreed on a clock,
  together with `doubt`: how far the two clocks may be out, in ms.
- `presence`: the page gets `status`, and a toast unless it is about our own arrival. If someone else joined, `info` is
  posted. Someone who left is no longer waited for. Ours ignores one that has a `from`; the original believes it.
- `need-sync`, host: that person is no longer "opening" (5.4), though a `buffer on` of theirs still counts, and `sync`
  with `force: true` is posted. Nothing is posted while the host's own page has no state to read, as when its player is
  loading; the `go` that follows puts that person in place.
- `chat`: line breaks become spaces, trimmed, 300 characters; a GIF must match the allow-list (`src/Chat/Chat.cs`), else it is
  dropped. 700 ms between our own messages.
- `slow`: numbers are kept within 0–1e9, 0–1e9 and 0–10000; one notice per person and minute.
- `rating`: kept within 0.5–5.
- `rs-ping`: ours answers, and `rs-pong` with our `id` goes to the program as a number. Neither goes to the page.
- `rs-call-*`: ours goes to the program and not to the page. To the original it is an unknown type, which its page ignores.

### 5.4 Waiting for each other (`Session.Waiting.cs`, host only)

- Someone is **loading** from `buffer on` to `buffer off`, and **opening** from an `open` by someone else until their
  own `need-sync`, `buffer` or `open`. Videos are compared by the first five `/` parts of `hash`.
- While anyone is loading or opening, apart from those the host chose not to wait for, the room waits. `wait` is posted
  when names (sorted) or progress differ from the last one.
- When the last one is ready, `go` is posted. `paused` is how the host's page was when the wait began. `time` and
  `hash` come from the host's page, but if the last person waited for sent a `time` with `buffer off`, that is used,
  with `exact: true`.
- A host's page that has just been loaded again doesn't know whether the film was paused, and Stremio plays it. The original
  then says `paused: false`, which starts a room that somebody had paused. Ours says what the last `pause`, `play` or `open` was,
  or what its page said in the last `sync` outside a wait.
- After a stall Stremio Web, and in our program also mpv in Stremio 5, can [load a reserve](adr/reserve-after-a-stall.md)
  while waited for. This uses the same `progress` and `time` as the original. The host can stop waiting for a person
  or wait again in the panel. No timeout makes that choice.
- The original can read the host's page for a `sync` while a `go` is on its way there. It then says `paused: true`, and
  guests stop until the next one, or for good if they jump before it. With a `wait` it is the other way round: they play on.
  Ours reads the page again once it has heard the `wait` or `go`.
- When the room waits for the host's own video, nobody pauses that player, so the original's `sync` says `paused: false`.
  Guests play on, and are taken back by the next one. Ours says `paused: true` while they wait for
  it ([why](adr/paused-while-the-host-loads.md)).
- A `sync` can also cross a guest's `pause`, `play` or `seek`. That guest then does as it says, against everyone else, until
  the next one. Ours does not: its page passes over a `sync` with `force: false` from less than 1.5 s after its own action
  ([why](adr/own-action-counts.md)). When everyone is on a stream of ours, it does not go by time:
  [the host says what it has heard](FAST.md#9-starting-together).
- When the host goes on to the next episode, Stremio changes the address first and loads the film a moment later. A `sync` in
  between has the new episode's address and the old film's time. Guests pass over it, except with
  `force: true` or under "Host controls": then they may open the episode at that time. Our own page as host says nothing until
  its player has the new film.
- A page whose player is already paused by a `wait` does not report that it lacks data itself.
- The page's copy of `wait` is `{type, names, mine, progress}`, with `toi` in place of our own name.

## 6. Roulette (`Session.Roulette.cs`, `Session.RouletteList.cs`, `src/Roulette/`)

The host decides everything. A round has a number; answers for another round are ignored.

| Type | From | Fields | |
|---|---|---|---|
| `roulette-ask` | host | `round, by` | asks for tastes; waits up to 8 s |
| `roulette-taste` | guest | `round, genres: {genre: 0–1}, titles` | |
| `roulette-check` | host | `round, ids` | asks who has seen these (60 at most); waits up to 5 s |
| `roulette-seen` | guest | `round, seen` | |
| `roulette-spin` | host | `round, by, mode, battle, mystery, reels, picks, eliminated, winner, common, source, compat, fits, vetoUsed, items` | the draw |
| `roulette-error` | host | | no draw this time |
| `roulette-vote-open` | host | `round, seconds: 12` | the page's animation ended, or 30 s (battle: 60 s) passed |
| `roulette-vote` | guest | `round, yes` | |
| `roulette-votes` | host | `round, yes, no, result: null\|"yes"\|"no"\|"none"` | after each vote, and at the end |
| `roulette-veto` | guest | `round` | once per person and evening |
| `roulette-vetoed` | host | `by` | |
| `roulette-open` | host | `id, name` | the film was accepted; pages open it |
| `roulette-react` | anyone | `e`, one of 🔥 😂 😱 🤞 😍 💀 👏 🍿 | |
| `roulette-list-get` | guest | | the host answers with `roulette-list` |
| `roulette-list-add`, `-remove` | guest | `id` | same |
| `roulette-list` | host | `films, max: 50, note?: "full"\|"notfound"` | the whole list |

- `mode`: `classic`, `horror`, `nanar`, `90s`, `gem`, `short`. `source`: `taste`, `genres`, `list`.
- `items`: `{id, name, year, poster, genres, rating, trailer}`, 12 films, or 20 for a battle. `picks` are the positions in
  `items` where each reel stops (one, or up to three for a battle), `reels` the positions shown on each reel, `winner` a
  position in `items`, `eliminated` the order in which finalists go out, `compat` up to four `{a, b, pct}`.
- `films`: `{id, name, year, poster, genres, rating, minutes, trailer, by}`.
- `by` in `roulette-vetoed` is a name. When the host gives the veto, its own page gets `toi` instead; a guest's page gets the
  guest's name.
- A list over 8192 bytes is refused by the relay like any other body. Only the host then sees it.
- Film ids are `tt` and 1 to 10 digits. The pattern ends in `$`, so one line feed at the end passes too.
- A guest reads at most 40 genres with names up to 30 characters.
- `roulette-request` and `roulette-list-clear` are protected by the relay, but 4.2.x never sends them.

**Only between our programs** ([why](adr/roulette-together.md)): everybody starts the wheel, and the list has series. Our relay gives these to nobody
who polls like the original. "Home" is whoever opened the room, also when somebody else is the host.

| Type | From | Fields | |
|---|---|---|---|
| `rs-roulette-here` | anyone | | "my program can do this"; again whenever somebody comes in |
| `rs-roulette-start` | guest | `mode, battle, mystery, source, genres` | the host turns the wheel, and says the guest's name in `by`. Nothing while one turns or the room votes. Refused under "Host controls" |
| `rs-roulette-spin` | host | as `roulette-spin`, with `series: true` in some `items` | instead of it, when the draw has a series |
| `rs-roulette-open` | host | `id, name` | a series was accepted; pages open its page |
| `rs-roulette-list` | home | `at, series, more` | the list's series from place `at` on, 12 at a time, before each `roulette-list` |
| `rs-roulette-list-add`, `-remove` | guest | `id` | home answers with both lists |

- Asking, voting, vetoes and reactions are the original's messages, also for a draw with series.
- Series are offered, sent into the wheel and shown only while everybody in the room has said `rs-roulette-here`. Two people with one name count as
  somebody who has not.
- `series` has the fields of `films`. Both together are at most 50, so `max` in `roulette-list` is 50 less the series: a program that knows only films
  sees a shorter list.
- An older relay of ours gives them to everybody and lets anybody send them. So each program takes `rs-roulette-spin` and `rs-roulette-open` only from
  the host, and the host's takes no `rs-roulette-start` under "Host controls".
- Clearing the list leaves the series in it while they are hidden. If somebody who can't comes in during the vote, an accepted series doesn't open:
  `roulette-error`, and it stays in the list.
- `rs-roulette-start` and the two for the list count for the flood rule with the original's.

## 7. Between the app and the page (`src/Stremio/inject.js`)

The app calls `window.__wt.onNode(message)`; the page calls `window.__wtSend(text)` with one JSON object. This never leaves the
machine, but the script is the original's, so the shapes must match. `wt_protocol::page` has every message for
the page. From the page, besides the playback messages of 5.2:

- `debug {text}`, `torrent {hash|null, idx}`, `watched {imdb, kind}`
- `chat {text, gif?}`, `gif-search {q, id}`
- `roulette {mode, battle, mystery, source, genres}`, `roulette-go {id}`, `roulette-done {round}`,
  `roulette-vote {yes}`, `roulette-veto`, `roulette-react {e}`, `roulette-trailer {yt}`, `roulette-feedback {good}`,
  `roulette-list-get`, `-add {id}`, `-remove {id}`, `-clear`
- `rs-roulette-get`, `rs-roulette-list-add {id}`, `-remove {id}`: ours. The page gets `rs-roulette {start, series, items}`: whether this person can start
  the wheel, whether series are offered, and those in the list. `roulette-open` has `series: true` for a series
- `panel {action, …}`: for the app, not the session
- `subtitle-…`: ours, see [SUBTITLES.md](SUBTITLES.md)

The app reads `window.__wt.state()`, `window.__wt.duration()` and `window.__wt.shell`.

## 8. Invites (`src/Invite.cs`)

`WT-` and the base64url, without `=`, of `{"s":"<server>","r":"<room>"}`. The room is 6 hexadecimal digits. **The server must
be `https://<name>.trycloudflare.com` or `http://<private IPv4>:<port>`**; anything else is not an invite. This is a
security check, not a convenience.

A short code is 8 characters of `0123456789ABCDEFGHJKMNPQRSTVWXYZ`, with at least one digit and one letter; `O` is read as `0`, `I`
and `L` as `1`. A server keeps them: `POST /room` with `{"code","s","r"}` answers `{"ok":true}`, or 409 when the code is taken;
`GET /room/{code}` answers `{"s","r"}`, or 404. The only such server belongs to the original author, and stremiowt-rs
[never uses it](adr/no-telemetry.md). Ours have 10 characters and [another way](adr/short-codes-in-irohs-lookup.md).

## 9. Not ported

Telemetry, bug reports and the updater (they report to, or update from, the original project), and the film diary.
