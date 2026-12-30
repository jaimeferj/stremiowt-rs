# One person's subtitle for everyone

Somebody presses "Use my subtitle for everyone" in the panel, and the others get the same one. Who decided what is in
[adr/share-the-subtitle.md](adr/share-the-subtitle.md). This is about which subtitle is used, never about its timing.

| Where | What it does |
|---|---|
| `wt-stremio/page/subtitles.js` | everything a subtitle needs: reading it, finding it in Stremio's list, comparing, showing it, the panel and the notices |
| `wt-session/src/subtitles.rs` | everything the room needs: who shared what, the text in pieces, those who come later |
| `wt-protocol` (`room.rs`, `page.rs`) | the messages |

## What happens

1. **The sharer's page** takes the subtitle in use, reads its text from where Stremio itself has it, and gives both to the session.
2. **The session** tells the room what it is (`rs-subtitle`), without the text.
3. **Each of the others** looks for it in their own Stremio's list, and compares the contents. If it is there, it is chosen as if they had
   clicked on it in Stremio's menu.
4. **If it is not there**, their session asks for the text, and Stremio loads it as if they had dropped a file on the film.
5. **They see who shared it**, with a button to go back to their own. The sharer sees who has it and who could not use it, and why.

A subtitle inside the video is found by its place, language and name. Its text cannot be read, so step 4 does not exist for it.

Nothing here waits for anything: the film goes on in all cases.

## Finding the same subtitle

- `itemHash`: the first 16 bits of the SHA-256 of the add-on's name, the subtitle's id in it, and the language. Left out for a file from disk, and
  when one of the three is an address.
- `textHash`: the whole SHA-256 of the text as UTF-8, without a mark at the start, blanks at the end of lines, or more than one empty line in a
  row.

The short one only says which of the list to read, four at most each time the list grows. Without it, those with the same name and language are
read. Files that Stremio already has are all compared, and one that was another is not read again. The text decides. The page keeps looking until 6 s after the film is ready, because add-ons answer late.

There is no hash of the subtitle's address. It may hold the key of somebody's account, and others could try keys until the hash is the same.

If nobody's list has it, or it cannot be loaded, the text comes from the room, and it has to have the same `textHash`.

## In the room

Four messages of our own. The original hands them to its page, whose script passes over types it does not know, so its people see nothing.
`from` is left out. No field is called `time`, because programs take that for a place in the film.

| Type | Fields | Sent when |
|---|---|---|
| `rs-subtitle` | `id, seq, by, to, video, length, name, lang, kind`, then `itemHash, textHash` for `kind: "text"` or `at, of` for `kind: "track"` | somebody shares; and again, with `to`, for each person who joins |
| `rs-subtitle-get` | `id, to, next` | `to` is asked for the pieces from `next` on |
| `rs-subtitle-part` | `id, n, of, data` | one piece of the text |
| `rs-subtitle-got` | `id, how, why` | `how` is `heard` at once, and later `list`, `file`, `inside` or `no`. Only `no` has a `why`: `format`, `lost`, `inside`, `player` |

- **`id`** is 16 random hexadecimal digits. **`seq`** says which of two is the later one, then `id` does, so that everybody ends with the same one
  when two people share at once. It is the clock in seconds, or the last one plus one if that is higher. More than a day ahead of our own clock,
  the message is dropped: nobody could share anything after it.
- **`video`** is the film or episode as the page names it in `open`. A film from a private source is `#/player/other/prive` for everyone, so for
  those the length has to be the same too.
- **The text** goes as zlib, in base64url without `=`, cut into pieces of 7920 characters: the relay takes 8192 bytes. An ordinary subtitle is 5 to
  15 pieces.
- **The receiver sets the pace.** The holder sends 16 pieces for each `rs-subtitle-get`, one after the other, and stops. The receiver asks again
  with the first one it lacks. So the 200 messages that the relay keeps for a person are never used up.
- **The pieces travel beside the other messages**, not in their queue. A pause does not wait for any of them. On [the fast way](FAST.md)
  everything is numbered and goes in order, so there it waits for one piece at most.
- **Pieces go to everyone**, because the relay knows no other way. Two people who need the text at once share them.
- **Without news for 5 s** the receiver asks the next person who has it, up to three times.
- **Someone who joins** is told by whoever shared it, or by the first of those who have it if that person has left.
- **Someone who says nothing for 15 s**, not even `heard`, has a program that does not know these messages. The sharer is told.

The room keeps only the last subtitle, and only in the memory of our programs.

## Between the session and the page

| From the page | |
|---|---|
| `subtitle-share` | as `rs-subtitle` without `id, seq, by, to`, and `text` with it |
| `subtitle-need {id}` | it is not in the list: get the text |
| `subtitle-done {id, how, why?, text?}` | how it went. With `list` the text comes along, so that this person can give it to others too |
| `subtitle-back {id}` | this person went back to their own |

| To the page | |
|---|---|
| `subtitle` | as `rs-subtitle`, with `mine` and `back`. Also after each reload |
| `subtitle-text {id, text}`, `subtitle-lost {id}` | the answer to `subtitle-need` |
| `subtitle-got {id, from, how, why}` | only to the sharer. `how` can be `silent` |

## What comes from others is not trusted

- **No address goes out or in**, not even as a hash. A name with `//` in it, also when it is written with `%`, is left out, in the page and again
  in the session.
- **What only our session says to our page** (`subtitle-text` and the others) is dropped when it comes from the room.
- **1 MiB of text at most**, counted while it is unpacked.
- **Only SRT, VTT and ASS**, recognised by their contents and not by their name: there has to be a line with both its times.
- **20 files for each film at most.** Stremio keeps every file until the film is closed, and has no way to remove one.
- **The page checks the text against `textHash`** before Stremio sees it. The session gives a text to others only after its own page has used it.
- **Long runs of blanks are taken out**: a search in the text can take minutes on those.

## Stremio's own page

There is no official way to know which subtitle is in use, or to choose one: Stremio keeps both in the state of its React components. The script
looks there for the player (what has `addLocalSubtitles`) and for the menu (what has `onExtraSubtitlesTrackSelected`), by those names. If a later
Stremio changes them, sharing says that Stremio did not accept it and nothing else breaks. `interop/native/subtitles.sh` shows it at once.

- Stremio chooses a subtitle by itself when a film opens: one inside the video in the app's language if there is one, and that is what "back to
  mine" goes back to.
- It keeps a subtitle selected that did not load, and passes over a second click on it. The script looks at its events, and puts the one before
  back. When the one in use is the room's already, `extraSubtitlesPreview` shows whether it loaded. If that is empty it is chosen again.
- Whoever chooses another one in Stremio's menu while the room's is still loading keeps that one, as they do later.
- ASS is shown when it comes from an add-on or from the room; Stremio does not take it from a file dropped on the film.

## The tests

- `cargo test -p wt-stremio`: the script in a small page with a stand-in for Stremio's player and menu.
- `cargo test -p wt-session --test session`: the room's part, with a real relay.
- `interop/rooms.sh --only a_shared_subtitle rs,cs,rs cs,rs`: with the original's program in the room, as host and as guest.
- `interop/stand-in.sh subtitles`: two whole programs, from one page to the other, with [a stand-in for Stremio](adr/stand-in-for-stremio.md) in a real browser.
- `interop/native/subtitles.sh`: two real Stremio apps in one room, sealed off as [STREMIO.md](STREMIO.md) says. With `Ana` or `Bruno` after it,
  the host or the guest has the program itself, as people get it.

The last one passed on 2026-12-29 in all three ways: the same subtitle found in the other's add-on, which had another key in its address; one that
only one add-on has; one of 172,185 letters, in 15 pieces and 0.4 to 0.6 s; a file from disk; ASS; one inside the video; going back, and taking it
again; joining later; reloading the page; and leaving and joining again. No message of the 42 to 47 about subtitles had an address or a key in it,
and the log of the program had no address, no key and no subtitle.

## Not tested

- Real subtitle services and a real account: the add-ons are small ones made for the test.
- An add-on that lists the subtitle and then does not give it, in the real app. The page tests have it.
- A long text through a real tunnel. In the tests everything is on one computer.
