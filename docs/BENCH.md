# What a room and its messages cost

For the size and processor time of [one message at a time](#what-one-message-costs), use `wt-bench messages` on Linux.

`wt-bench run` plays whole rooms. It measures how much our program sends and receives, how often, and how fast a room reacts.
`wt-bench report` compares the
numbers with `crates/wt-bench/limits.json` and fails when one is over its limit, so a change that makes the program
heavier is seen before it goes in. GitHub runs it for each pull request that [can alter the numbers](adr/fewer-runs-for-a-pull-request.md), with the tables on the
page of that run ([why, and what it costs](adr/network-limits.md)). Times have no limit: the report shows
them, next to what they were before.

```sh
cargo build --release -p wt-bench
target/release/wt-bench run > numbers.json                      # measure
target/release/wt-bench report numbers.json crates/wt-bench/limits.json [before.json]
target/release/wt-bench limits numbers.json > crates/wt-bench/limits.json
```

`run fast quiet talk` measures only those two, and only between our own programs. The report has three tables: our own
programs with each other, one of ours with an original, and what the first saves over the second.

## How it measures

Real sessions (`wt-session`) and a real relay (`wt-relay`) talk over real sockets on this computer. Between each guest
and the relay there is a small proxy that takes 40 ms each way and counts what passes. Stremio is the model of its page
from `wt-interop`, which goes on by itself as the real one does. Nothing leaves the computer.

For protocol 3.6 the proxy takes our `X-WT-Fast` header out of every request. Then both ends see an original program in
the other, as in a room with one ([FAST.md](FAST.md)).

Time is made up, dates included: two hours pass in seconds, and 40 ms are 40 ms however slow or busy the computer is. So
a limit can be close to the number. 14 runs on a busy laptop and one on GitHub gave the same bursts everywhere, and the
same bytes and requests for 3.6. Between our own programs, what happens at the same instant does not always happen in the
same order. When everyone joins, that is 12 to 15 requests and 1.2 % of the bytes; in the rest, less than 0.2 % of the bytes.

Wait a minute before you run it again. Each run leaves about 18 500 of the computer's 28 000 free ports taken for that long.
Without ports it stops with "everyone watches: not for …", and other programs cannot connect either.

## The numbers

| Number | Meaning |
|---|---|
| Bytes | What the guests sent and received, all of them together, HTTP headers included. |
| Bursts | How often something was sent or arrived. Bytes at the same instant count once. Every burst wakes up the program and the network. |
| Requests | How many times a guest connected to the relay. A stream is one. |
| Reaction | From someone's action until everyone sees it: the mean. When a video stops it counts twice: until the others wait, and until everyone goes on. What someone missed without a connection counts from the moment they have one again: the time without one is ours, not the protocol's. |
| Apart | How far the guests' players were from the host's once everyone had reacted, looked at once per second: the mean. While they react, one may still be in another film, and the reaction says how long that lasts. |
| Widest | The same between the two in the room who are the furthest from each other, the host included: two guests may be on both sides of the host. |

The host's own session is on the same computer as the relay, so its traffic does not count.

**What makes people drift apart.** The original's rule corrects nobody who is less than 1 s away when the film starts or goes
on, and nobody who is less than 2.5 s away later. So whoever starts 0.9 s away stays there, and whoever starts 1.1 s away ends
up in place: chance, and not the protocol, made it 40 ms in one situation and 880 ms in another. Between our own programs
everybody [starts together](adr/stay-close.md), whoever is ahead waits, and a small gap is closed with the speed. With 3.6 the
guest does not know when a message was said, so only a film that stands is lined up:

| Situation, 29 December 2026 | People | Apart, before | Apart, ours | Widest, before | Widest, ours | Apart, with 3.6 |
|---|---:|---:|---:|---:|---:|---:|
| Everyone joins while the host watches | 4 | 710 | 0 | 710 | 0 | 120 |
| 10 minutes in which nobody does anything | 4 | 710 | 0 | 710 | 0 | 120 |
| 10 minutes in which nobody does anything | 20 | 784 | 0 | 1030 | 0 | 880 |
| One guest's video stops for 5 s, the others wait | 4 | 570 | 0 | 1000 | 0 | 93 |
| One guest loses the connection for 10 s and misses a pause | 4 | 500 | 22 | 790 | 67 | 53 |
| One guest's player falls 1.5 s behind | 4 | 737 | 116 | 1500 | 348 | 620 |

These are means over a minute, or ten, in which a gap may still be closing. The player of the model does at once what it is
told, so a 0 only says that the plan was right; how close real ones get is measured by `interop/native/proof.sh apart` ([INTEROP.md](INTEROP.md#the-whole-program)).

"A film of two hours" adds up the situations in a room of 4, each as many times as it happens in an evening (`times` in
`situations.rs`), and divides by the 3 guests. How often each one happens is a guess.

What it said on 29 December 2026, for each guest in a room of 4 during a film of two hours:

| | 3.6 | Fast |
|---|---:|---:|
| Bytes | 1 016 443 | 83 595 |
| Bursts | 3 204 | 2 593 |
| Requests | 1 610 | 9 |

## The limits

Bytes, bursts and requests have one. `limits` writes 15 % above the measured number, and 5 % for the film of two hours.
The second one catches a change that makes everything a little worse and nothing much worse.

A situation without a limit fails, and so does a limit without a situation: otherwise a number could stop being watched
without anyone noticing. When a limit has to go up, the pull request says why.

## What it does not measure

- What TCP, TLS and Cloudflare add. Opening a connection costs nothing here. This favours 3.6: Cloudflare keeps the
  guest's own connection open between requests, but the first one and every retry pay for it.
- Rooms with both protocols. Each guest costs there what they cost in a room of their own kind.
- Lost packets and a delay that changes. The delay is always 40 ms, a guess at two homes in one country.
- The processor time and memory of the whole program. See [PERFORMANCE.md](PERFORMANCE.md).
- Real Stremio, which takes its own time to open a film, seek and pause.

## What one message costs

```sh
cargo build --release -p wt-bench
target/release/wt-bench messages
```

On Linux, about a second after the build. No Stremio, internet connection or quiet computer needed. Here is one run on
29 December 2026 on an Intel Core Ultra 7 355. The computer had other work too, which changes the times and not the bytes. Three
runs before people started together took 32 to 33 ms for the film.

Bytes per message and estimated number of messages in a two-hour film:

| Message | Contents | 3.6: sent | 3.6: received | Ours: sent | Ours: received | In a film |
|---|---:|---:|---:|---:|---:|---:|
| `sync`: where the film is, every 5 s | 364 | 683 | 647 | 430 | 35 | 1 440 |
| `beat`: still there, every 15 s | 8 | – | – | 34 | – | 480 |
| `pause` | 319 | 638 | 606 | 362 | 44 | 12 |
| `play` | 318 | 637 | 605 | 361 | 44 | 12 |
| `seek`: a jump | 333 | 652 | 620 | 376 | 44 | 36 |
| `open`: another film | 315 | 634 | 602 | 358 | 72 | 2 |
| `buffer on`: loading, and how far | 325 | 644 | 612 | 368 | 35 | 9 |
| `buffer off`: loaded | 331 | 650 | 618 | 374 | 43 | 3 |
| `wait`: everyone waits | 61 | 379 | 343 | 102 | 31 | 9 |
| `go`: everyone goes on | 104 | 423 | 387 | 145 | 41 | 3 |
| `chat` | 76 | 394 | 362 | 117 | 67 | 30 |
| `info`: which Stremio it is | 27 | 345 | 313 | 68 | 15 | 2 |
| `need-sync`: where is the film? | 20 | 338 | 306 | 61 | 14 | 2 |
| `rs-subtitle`: a subtitle for everyone | 299 | 618 | 586 | 342 | 102 | 1 |
| `rs-subtitle-part`: a piece of its text | 7 995 | 8 315 | 8 283 | 8 038 | 6 052 | 10 |
| `roulette-spin`: a draw, 12 films | 2 628 | 2 948 | 2 912 | 2 672 | 217 | 1 |
| `host-ask`: will you be the host? | 33 | – | – | 97 | 26 | 1 |
| `host-answer`: yes | 33 | – | – | 98 | 26 | 1 |
| `host-pass`: give the role back | 67 | – | – | 132 | 26 | 1 |

Processor time per message on our streams (µs):

| Message | Sender | Relay, 2 people | Relay, 4 people | Receiver |
|---|---:|---:|---:|---:|
| `sync` | 6 | 8 | 14 | 6 |
| `beat` | 3 | 1 | 1 | – |
| `pause` | 5 | 9 | 18 | 7 |
| `play` | 4 | 8 | 16 | 6 |
| `seek` | 4 | 8 | 17 | 6 |
| `open` | 5 | 11 | 26 | 9 |
| `buffer on` | 4 | 8 | 15 | 5 |
| `buffer off` | 4 | 9 | 17 | 5 |
| `wait` | 3 | 7 | 12 | 7 |
| `go` | 3 | 7 | 15 | 7 |
| `chat` | 9 | 9 | 21 | 7 |
| `info` | 3 | 5 | 10 | 4 |
| `need-sync` | 3 | 5 | 9 | 3 |
| `rs-subtitle` | 4 | 14 | 32 | 16 |
| `rs-subtitle-part` | 41 | 244 | 759 | 33 |
| `roulette-spin` | 17 | 48 | 91 | 25 |
| `host-ask` | 9 | 12 | 13 | 5 |
| `host-answer` | 7 | 10 | 11 | 9 |
| `host-pass` | 12 | 10 | 17 | 11 |

Estimate for two hours and two people: 37 ms of processor time, and 159 KB on the network (1 082 KB in 3.6).

### How to read the tables

- **Contents** is the JSON before the relay adds the sender's name. A `beat` is two four-byte numbers instead.
- **Sent** counts both ways on the sender's connection. In 3.6 that is a POST and its answer. On our stream it includes
  the beat sent with the message and the relay's reply. Our sender does not compress.
- **Received** counts one other person's copy. In 3.6 it includes the next poll request. On our stream the relay
  compresses separately for each person, using what it has already sent them. The byte counts include
  HTTP headers for 3.6 and WebSocket frames for our stream. They exclude TCP, TLS and the tunnel.
- A dash means there is no such message or receiver. When passing the host, the relay sends news of the role, not
  the original question or answer. The host can act on a yes straight away. `host-pass` here gives the role back.

The last line multiplies the unrounded medians by the counts in the first table. For processor time it adds the sender,
the relay for two and one receiver, except that a beat has no other receiver. For bytes it counts only the guest's
connection: received for a host message, sent for a guest message, half each for things either can do. A KB is 1,000 bytes.

This is an estimate, not the room of four above. For example, it counts a beat every 15 seconds even though a message
can take its place. It leaves out joining, retries and follow-up messages not listed here. It includes a shared subtitle:
ten full pieces alone cost about 70 KB. They also take the most processor time per message. The text is already packed,
but the relay still compresses the whole message for each of the other people.

### How it counts

`wt-session`, `wt-relay` and `wt-fast` talk over pipes in memory. Each room first plays five minutes on a made-up clock,
then sends every example once before counting. We vary the times, chat, roulette draws and subtitle data. Each stream
column shows the median of four more tries in each of 20 rooms. Except for the relay for two, the stream numbers come
from rooms of four: another guest can hear a message without also having to do the host's work, such as answering `need-sync`.

Each session and the relay take turns on one thread. Linux counts only that thread's processor time
(`clock_gettime` with `CLOCK_THREAD_CPUTIME_ID`). We subtract the median of 100 empty turns. The sender gets a second turn
for the relay's answer. Times can still change with the processor and its speed; they have no pass mark.

The page answers at once. Some messages start at a page event, others at a timer or with a message ready to post.
This does not time the link to Stremio, running the roulette, or packing and putting together a subtitle. A piece has
7,920 random characters from the same alphabet as the packed text, sent after the receiver asks for it.

The relay opens a local listener even for the pipes. For 3.6 we need local sockets: we measure the HTTP overhead with
one chat in the room from `run`, then substitute each message, including the name, list brackets and digits of
`Content-Length` where needed. We do not time 3.6. Nothing leaves the computer.

## Through a real tunnel

By hand, once per release and with nobody watching a film: two programs that together play an evening through a Cloudflare
quick tunnel. They say whether the stream stayed open, what arrived, how late, and how well guests know when it was said.

```sh
cargo run -p wt-invite --example host -- DATA_DIR              # prints LOCAL PUBLIC ROOM, and closes with its input
cargo run --release -p wt-session --example evening -- LOCAL PUBLIC ROOM 120
```
