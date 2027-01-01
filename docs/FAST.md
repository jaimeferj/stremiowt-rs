# The fast protocol, version 3 over a stream and 2 in requests

What two of our apps speak to each other. With an original program on either side everything stays as `PROTOCOL.md`
says. Nobody chooses a protocol, and nobody is told which one is in use. Who decided what is in
[adr/fast-protocol.md](adr/fast-protocol.md). The code is in `wt-fast`, `wt-relay` (`fast.rs`, `rooms.rs`) and
`wt-session` (`line.rs`).

**Only the way changes, not the messages.** The room messages of 3.6, the rules about them and the page's script stay
as they are, with two exceptions: the host can pass their role (section 8), and a room in which everyone is on a stream starts
its film together (section 9). What changes is how a message gets from one person to another:

| | 3.6 | Fast |
|---|---|---|
| Connection | a request for every answer and every message | one that stays open |
| The same text again, every 5 s | sent whole | compressed against what was sent before: a few bytes |
| A message lost with its connection | lost | sent again, once |
| When was this said? | taken as the moment it arrived | known, so the guest is not behind by the delay |

"The relay" is the place where the room is; "the host" is a role that someone in the room has. The relay treats the
host like anyone else, wherever they are.

## 1. Finding out

A guest's first poll carries one more header:

```
X-WT-Fast: 2; turn=1
```

The first number is the highest version the sender knows for requests; both use the lower one. Version 2 is version 1 with the
messages of section 8. The hello and the welcome (section 3) settle it again for their stream, as `fast`. There the highest is 3,
which adds section 9. A request never says 3, because polls cannot do that part. The body of our relay's answer to such a poll
begins with that number too (section 5). The original reads no header but `Content-Length`, so it answers as always, with
an array, and from then on the guest sends plain 3.6 requests, without the header, for as long as the session lasts. Our
relay answers in the new form only to whoever sent the header, so an original guest gets the answers of 3.6 byte for byte.

This header, until the first answer, is the only thing an original relay ever gets that an original guest would not send.
After it, what our two apps add is in the address (section 5).

Whoever is handed a stream that is not a tunnel (section 2) knows from the invite that the relay is ours, and starts with
section 3.

## 2. The stream

The protocol runs over any `wt_ports::ByteStream`: ordered, reliable bytes in both directions. How it was opened is not
its business.

- **Through the tunnel or over the LAN**: a WebSocket at `GET /fast`, because Cloudflare carries those. The
  bytes of the stream are the contents of its binary messages; where one message ends means nothing. Without the
  `X-WT-Fast` header or without a WebSocket handshake this path is a 404, as in 3.6.
- **Directly** (issue #6): whoever opens the stream hands it over, with `Relay::serve` on the relay's side and
  `SessionConfig::streams` on the guest's.

The guest speaks first. Closing the stream is the only way to say goodbye, and a stream that ends says nothing about its
person: they stay in the room for as long as 3.6 allows (45 s).

## 3. What goes over it

Frames: one byte for the kind, two for the length, then the contents. Numbers are big-endian.

| From the guest | Contents |
|---|---|
| 0 hello | JSON: `fast`, `v` (`"3.6"`), `room`, `id`, `name`, `visit`, `turn`, `seen` |
| 1 message | when it was said (4 bytes), then the JSON of `POST …/send` |
| 2 beat | last message seen (4), the guest's own clock (4) |

| From the relay | Contents |
|---|---|
| 0 welcome | JSON: `fast`, `visit`, `got`, `time`; or `refused`: `full`, `version` (with `v`), `busy`, `late` |
| 1 message | when it was said (4), then the same JSON a poll would bring, compressed |
| 2 beat | last message got (4), the guest's clock again (4), the relay's clock (4) |

- **Clocks** count milliseconds. The relay's is the one of the room.
- **Compression** goes only from the relay to the guest: one raw deflate stream per connection, flushed after each
  message, without the four bytes that every flush ends in (as in RFC 7692). The guest refuses a message that grows
  beyond 1 MiB. The other way there is little to gain, and the host would have to unpack what strangers send.
- **Beats**: the guest sends one right after its own messages, after 50 messages from the relay, and after 15 s without
  one. The relay answers each. When one is not answered and nothing else arrives either for 5 s, the stream is dead. The
  relay closes a stream that has been silent for 25 s, as long as it holds a poll in 3.6; the 45 s start then. Cloudflare
  closes silent ones after 100 s, so beats also keep it open.
- **Reading at most 100 messages per second** from one guest: more have to wait in the network. Over HTTP the cost of a
  request does the same.

## 4. Nothing lost, nothing twice

Both directions are numbered, from 1, without gaps. The numbers do not travel with the messages: a stream starts after
the last one that the other side has, and both count.

- The relay keeps what it has for a guest until the guest says that it has seen it. This is the queue of 3.6, with its
  limit of 200.
- The guest keeps what it says until the relay has got it.
- Whoever gets a number again drops it.

**visit** names one stay in the room; the relay draws it when someone joins. The numbers belong to it. A guest that was
away for longer than 45 s has left the room, as in 3.6. It gets a new visit, starts at 1 again and drops what it still
wanted to say. A visit that the relay does not know gets a new one, too. Until the guest hears of it, it goes on naming
the old one, or none, and the relay knows that this is the same guest. Once it has named the new one, whoever still names
the one before is late, or is someone else who knows the `id`. Late means a lower turn, and gets no answer. The other one
gets a visit of their own, so a high turn never keeps the owner out: as in 3.6, each can take the place from the other.

**turn** says which way is the newest. The guest counts every poll and every hello, and the relay gives the messages to
the highest turn only, never to two. A poll that was slower than the hello sent after it is closed without an answer, and
so is one that was still held, or whose answer was still being written. The relay already had this rule: in 3.6 a newer
poll takes the place of an older one.

So a guest can change between polls and streams, or from one stream to another, at any moment and in the middle of
anything. The others are not told: joining and leaving depend on the person's place in the room, not on the connection.

## 5. Falling back

When no stream works, the guest polls and posts as in 3.6, with the numbers at the end of the address:

| | |
|---|---|
| poll | `&fast=2;turn=…;visit=…;seen=…` |
| send | `&fast=2;visit=…;number=…;ago=…` (of this message) |

They are not in the header, because someone on the way may drop headers they do not know. If that began after the first
answer, a poll would be one of 3.6, and what it brings would count as arrived. (The relay reads them there, too.)

The answer to a poll is text. Its first line is `2; visit=…; last=…; ago=…,…`: the number of the last message in it, or of
the last one the guest has, and how long ago each one was said, in ms. Then comes one message per line. These numbers are
not in a header either, for the same reason. And the messages are not in an array, which would be one level deeper than
each message alone: too deep for some that a stream carries. There are 64 KiB of messages in it at most, or one message:
an answer that takes longer than the guest waits would be sent again and again. The rest is for the next poll.

`visit` is hexadecimal; a guest without one sends only the header `2; turn=…`. A `send` that the relay already has gets
the 204 it would have got. One with another visit gets `403 not in room`. A message over 8192 bytes, which 3.6 refuses,
is not sent. The guest sends one at a time, and the same one again after 1.5 s until it is there. Before the first
answer it does not know the relay, so what it says is sent once, as in 3.6.

The guest tries a WebSocket as soon as it knows that the relay is ours. When a stream ends or does not open, it goes on
polling and tries again after 1 s, 5 s, 30 s and then every 5 minutes. A stream that lasted 2 minutes starts this list
again. While the new one opens, polling goes on; it stops when the hello goes out. Only a failing poll without a stream
shows as "disconnected".

A stream that is handed over goes before a WebSocket. When it ends, the guest goes on through the tunnel. A session may
also have no address to poll, only streams: then it is disconnected after 5 s without one, and what
happens after a minute is in [DIRECT.md](DIRECT.md).

## 6. The rules of the room

There is one implementation for both ways. A message from a stream goes into the same function as a `send`: 20 people, 8192
bytes, host only, host controls, flood, `from`. A message that a `send` would have refused is dropped, and counts as got.

What only a stream makes possible has limits of its own:

- Before the hello is complete: 16 streams at a time, 10 s, 2048 bytes. The next one is closed at once.
- 64 streams in all. The next one is told `busy` and polls instead.
- An unknown frame, or one longer than its kind may be, closes the stream.

And what a numbered poll makes possible: its answer is a copy, since the messages stay in the queue until the next poll says
that they arrived. So it is small (section 5), and is given up after 45 s if nobody reads it.

Someone's `id` is what lets a stream take their place, as it is with polls in 3.6. So it must never reach anyone but the
relay. It is in the hello and in the address of requests, never in a message. A stream with the host's id can do what a
poll and a `send` with it can do, and no more. Being on a stream, or on the relay's own computer, gives nobody a right,
apart from what section 8 says about home.

What different people write is compressed together. Someone who sees the length of the encrypted messages and also writes
in the room could guess at texts. No secret goes through there: ids and visits are in the hello and the welcome, which are
not compressed.

## 7. Time

The guest knows the relay's clock from the beats: it takes the one with the shortest round trip of the last 8 and
assumes that both ways took the same. Every message says when it was said, so the guest gives the page
the right `receivedAt`, and the page's script does what it has always done with it: play on from there.
The time of day on either computer plays no part.

To what comes over a stream it also adds `timed: true`, which never goes over the network. Without it `receivedAt` is only when
the message came, as with 3.6, or, from an answer to a poll, how old it was when the relay wrote the answer: nobody knows how
long that was on its way. With it the page knows how far it is from the host, and closes a small gap with the player's speed:
from 40 ms on, within about 10 s, by 5 % at the most. A film that stands still is lined up from 50 ms on, in any room. Why, and
what ends it, is in [a record of its own](adr/stay-close.md). A `sync` gets `timed: true` only while the room has an agreement
(section 9), so with anyone else in the room the film of a guest is left alone as in 3.6.

The relay does not believe a guest who says that something was said in the future or over a minute ago.

A message from someone on 3.6 counts as said when it reached the relay.

## 8. Passing the host

The host is a role: someone in the room has it, and the relay says who. **Home** is the person on the relay's own
computer. They have the role first, and get it back whenever nobody else can have it. A relay may hold more than one room. The
role is only about the one where home is: nobody in another room has it, whatever id they come with.

These are ordinary messages, in the frames and requests above. The relay reads them only from someone on version 2, and
passes them on to nobody. From anyone else they are an unknown type and go to the others like any other.

| To the relay | From | What it does |
|---|---|---|
| `host-ask` with `to`: a name, or null | the host | asks that person to take the role, instead of anyone asked before. Null takes the question back |
| `host-answer` with `yes` | whoever is asked | says yes, or no |
| `host-pass` with `to`: a name, or null, and `kept` | the host | gives the role to that person, if they said yes, or nothing happens. Null: it goes home |

What comes back is one message, `host-is`. It says how things are now, not what happened. Everyone on version 2 gets one
when they come in, and another when theirs changes:

- `who`: the host's name. `you`: whether that is the one who reads this. `admin`: whether host controls are on, so that nobody
  goes by what they missed. A change of `admin` alone sends no `host-is`: the `admin` message tells that.
- `asks`: true for whoever is asked. `yes`: whether they said yes.
- Only for the host: `can`, the names that can be asked, and `asked`, the one who is.
- Only for a new host, once: `kept`, as the last one gave it.
- Only on a stream of version 3: `rsClock: true` while the room has an agreement (section 9).

The host also gets one after every `host-pass`, also when the role stays. Without it they would not know whether to try again. A
queue that is full (200 messages) still takes a `host-is`, up to twice that: whoever missed one would act on what was before.

It has no `from`. The relay writes `from` on everything it passes on, so nobody else can send one: a `host-is` with a
`from` is an unknown type.

**Who can be asked**: someone in the same room who speaks version 2, is not the host, and is the only one with that name.
People are only known by their names, and an id never leaves the relay (section 6). The question belongs to the id, so
nobody else can answer it by taking the name.

**Nothing but the relay changes the role.** Both sessions go on as before until its `host-is` arrives. It is queued
between the messages of the room where the role changed, so everyone agrees on what the old host said and what the new one.

**When.** The host's app passes the role as soon as there is a yes and nothing of the host's is under way: nobody is
waited for, the wheel is not turning, and the next host is not loading. A question without an answer ends after 60 s. A yes
stays until the role is passed, the host takes the question back, or the person leaves, says no after all, or shares their
name with someone new. `host-pass` says who it is for, because any of that may have happened while it was on its way.

**When the host is lost**, after 45 s like anyone, or falls back to plain 3.6, the role goes home without a `kept`. So
everyone keeps track of what the host has under way without acting on it: who is waited for, whether the wheel is
turning, and which films were refused. Whoever becomes the host goes on from there. They end the wait when the last one
is ready, call off a wheel that still turns, because only the old host knew its films, and answer a `need-sync` that nobody
answered. The old host may come back.
They hear from the relay that they are not the host any more, let their own page go on, and ask where the room is.

**`kept`** is what the others may not know: `notWaited`, the names the host does not wait for, and `refused`, the ids of the
films that were refused or vetoed. At most 20 names and 200 films, so that it fits in one message (8 KB) with everything else in
it. The new host checks it like any message from someone else.

**The rules of the room follow the role.** What only the host may say is refused from the old one from that moment. Two
rules are ours:

- `sync` is refused from anyone but the host once the role has moved for the first time. Until then it passes, as in the
  original. Otherwise the last `sync` of the old host could arrive after the change.
- A host away from home switches the host controls with the `admin` message. At home the program steers the relay
  directly, and the message only tells the others.

**The room's list of films stays at home**, in the file of whoever opened the room. They answer `roulette-list-get`,
`-add` and `-remove` whoever the host is, and `-clear` from the host. So the relay takes `roulette-list` from home, too. To
draw from the list, a host elsewhere asks for it like anyone else, and gives up after 5 s. Their own file is not touched. The list's
[series](PROTOCOL.md#6-roulette) are at home too, in a file of their own.

**The relay for [calls](CALLS.md) stays at home**, too, and only home says that it is there. A call does not notice that the host
changes.

**Someone with the original** in the room sees none of this. Their program takes `wait`, `go` and `sync` from whoever sends
them. The role cannot go to them, and the app says why.

## 9. Starting together

Fast messages are not enough to be at the same place: somebody has to say where, and when. Why it is done like this is in
[a record](adr/stay-close.md).

**Only when everyone can.** The relay puts `rsClock: true` in `host-is` while everyone in the room has a stream of version 3 and
a name that nobody else there has. When that changes, everyone gets another `host-is`, and what was agreed before is over. The
relay looks again at each message: without an agreement it drops `rs-clock` and takes `rsClock` out of the others, also out of
what is still queued for somebody whose connection changed. So a poll, version 2 and 3.6 never get any of this. A new stream in the
place of one that has not ended yet also ends what was agreed, for everyone, and then it begins again: what was queued for the old
one is lost.

**A moment** is `lead`, in ms, after the message itself was said. Everyone knows that on the relay's clock (section 7), so it is the
same moment for all, however long the message was on its way.

| Message | From | |
|---|---|---|
| `play`, `pause`, `seek` with `rsClock`: a number | a guest | The number of this action. Each one is higher than the last |
| `sync` with `rsClock`: `heard`, `best` | the host | `heard`: by name, the last action that the host's page had heard of when it said this. It comes at once after an action, not only every 5 s. A guest passes over a `sync` that does not know an action the guest knows, their own or someone else's. `best`: the host's shortest round trip, if it is not 0 |
| `rs-clock`, `what: "prepare"` with `id`, `time`, `hash` | the host | Stand there and load a reserve. The last thing to wait for before a `go` |
| `rs-clock`, `"ready"` with `id`, `time` or `away: true` | a guest | Done, and where the film stands; or this person is not at that film, or has no Stremio open |
| `go` with `rsClock`: `id`, `lead`, `trip` | the host | The film goes on at `time` at that moment |
| `rs-clock`, `"gap"` with `time` | a guest | The film here is behind, and was there when this was said |
| `rs-clock`, `"meet"` with `time`, `hash`, `rsClock` as in `go` | the host | A film that plays is at `time` at that moment. Whoever is ahead stands until then; whoever is not does nothing |
| `rs-clock`, `"ack"` with `id` | a guest | The `go` or `meet` arrived |
| `rs-clock`, `"start"`, otherwise like the `go` | the host | The `go` again, once, if an `ack` is missing after the host's round trip, the longest one and 50 ms, 0.4 s at most. `lead` is what is left of it, and may be below 0. A `meet` is said again as it is |

- What a guest says with `rs-clock` goes to the host only.
- `ready` and `gap` also bring `trip` and `best`, the last and the shortest round trip of that guest. `lead` is twice the longest last
  one, from 0.25 to 2 s, and `trip` in a `go` says which one that was, for the log.
- A `ready` that is more than 0.1 s from `time` is asked for again, once.
- A play, pause or jump during all this calls it off. If the room was about to go on, it lines up again where it is now, or stays
  paused if that is what somebody wanted last.
- After a `go` or `meet` the host sends no `sync` with something its page said before it. So a guest who gets one that does not fit
  the plan, more than a second off or paused, drops the plan.
- Usually everyone is ready in less than a second. Only after that does the host say in a `wait` who is not.
- `away: true` also comes from the program itself, when there is no page that could answer: at once if Stremio is closed, and after
  3 s if the page only went away, because one that loads again is back by then. The host does the same for its own page.
- If such a page had said that it loads, the program takes that back (`buffer` with `on: false`), then or when a new page is there,
  which says it again if it loads too. A page tells its program that it is new, as only the connection between them may have been
  away. In a room without a clock it stays, as in 3.6.
- The host lines nobody up while its own page cannot say which film is on. Then `go` comes alone, as in a room without a clock.
- A page that is there but never answers holds up the start until the host chooses to go on without that person, with one exception:
  when somebody else should become the host, the room starts after 3 s without whoever has not answered, and then the role goes.
  Somebody whose page said that it loads (`buffer`) is still waited for.
- One person can make the room meet once a minute, and only for a gap from 0.3 to 2.5 s that is wider than the clocks may be wrong:
  the shortest round trip of the host and of that guest together. Nobody stands by themselves for less either.

## 10. Why like this

**Measured** on 28 messages written for this purpose (syncs, pauses, chat, a new film), contents only.

| Format | Bytes |
|---|---:|
| JSON, as in 3.6 | 7317 |
| MessagePack | 6617 |
| JSON, each message deflated on its own | 4732 |
| **JSON, one deflate stream** | **812** |
| the same with a 4 KB window | 824 |
| the same at the fastest level | 848 |
| MessagePack, one deflate stream | 820 |

Most of a sync is the same as in the one before, so little is left of it. A binary format would save nothing on top, and
would need its own answer for unknown types and for numbers that must reach the page as they were written.

**Rejected:**

- *Playback as one numbered state* instead of messages. The page's script and the waiting work on 3.6's messages, and
  3.6 guests in the same room need them. A second model beside it would have to agree with the first in every odd case. With
  numbers and times on the messages, what it promised is there without it.
- *Leaving out the syncs that say nothing new.* It would save about 20 bytes every 5 s. The relay would have to
  understand playback, and the guest would have to notice when the host stops.
- *Permessage-deflate* of WebSocket: our library does not have it, and a direct stream has no WebSocket.
- *Server-sent events*: Cloudflare's quick tunnels do not carry them, and they only go one way.
- *Trying the WebSocket first*, before any poll: every original host would get a request that no original guest sends, and
  joining it would take longer.
- *Marking our client ids or invites* instead of a header. It would hide a signal in what has to be random, and
  invites are shared with the original.

## 11. Not decided

- Showing in the app which protocol is in use.
