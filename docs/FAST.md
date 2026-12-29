# The fast protocol, version 1

What two of our apps speak to each other. With an original program on either side everything stays as `PROTOCOL.md`
says. Nobody chooses a protocol, and nobody is told which one is in use. Who decided what is in
[adr/fast-protocol.md](adr/fast-protocol.md). The code is in `wt-fast`, `wt-relay` (`fast.rs`, `rooms.rs`) and
`wt-session` (`line.rs`).

**Only the way changes, not the messages.** The room messages of 3.6, the rules about them and the page's script stay
as they are. What changes is how a message gets from one person to another:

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
X-WT-Fast: 1; turn=1
```

The first number is the highest version the sender knows; both use the lower one. The hello and the welcome (section 3)
say it again as `fast`. The body of our relay's answer to such a poll begins with that number too (section 5). The original
reads no header but `Content-Length`, so it answers as always, with an array, and from then on the guest sends plain 3.6
requests, without the header, for as long as the session lasts. Our relay answers in the new form only to whoever sent the
header, so an original guest gets the answers of 3.6 byte for byte.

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
| poll | `&fast=1;turn=…;visit=…;seen=…` |
| send | `&fast=1;visit=…;number=…;ago=…` (of this message) |

They are not in the header, because someone on the way may drop headers they do not know. If that began after the first
answer, a poll would be one of 3.6, and what it brings would count as arrived. (The relay reads them there, too.)

The answer to a poll is text. Its first line is `1; visit=…; last=…; ago=…,…`: the number of the last message in it, or of
the last one the guest has, and how long ago each one was said, in ms. Then comes one message per line. These numbers are
not in a header either, for the same reason. And the messages are not in an array, which would be one level deeper than
each message alone: too deep for some that a stream carries. There are 64 KiB of messages in it at most, or one message:
an answer that takes longer than the guest waits would be sent again and again. The rest is for the next poll.

`visit` is hexadecimal; a guest without one sends only the header `1; turn=…`. A `send` that the relay already has gets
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
poll and a `send` with it can do, and no more. Being on a stream, or on the relay's own computer, gives nobody a right.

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
what ends it, is in [a record of its own](adr/stay-close.md).

The relay does not believe a guest who says that something was said in the future or over a minute ago.

A message from someone on 3.6 counts as said when it reached the relay.

## 8. Why like this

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

## 9. Not decided

- Showing in the app which protocol is in use.
