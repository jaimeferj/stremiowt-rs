# What a room costs on the network

`wt-bench` measures how much our program sends and receives, how often, and how fast a room reacts. It compares the
numbers with `crates/wt-bench/limits.json` and fails when one is over its limit, so a change that makes the program
heavier is seen before it goes in. GitHub runs it for each pull request that touches the code, with the tables on the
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

The host's own session is on the same computer as the relay, so its traffic does not count.

**Apart says little about a protocol.** The page corrects nobody who is less than 1 s away when the film starts or goes
on, and nobody who is less than 2.5 s away later. So whoever starts 0.9 s away stays there, and whoever starts 1.1 s away
ends up in place. That is why it is 710 ms in one case and 120 ms in the next, and why 3.6 has its 880 ms in the room of
20. Staying closer is [issue 10](https://github.com/jaimeferj/stremiowt-rs/issues/10).

"A film of two hours" adds up the situations in a room of 4, each as many times as it happens in an evening (`times` in
`situations.rs`), and divides by the 3 guests. How often each one happens is a guess.

What it said on 29 December 2026, for each guest in a room of 4 during a film of two hours:

| | 3.6 | Fast |
|---|---:|---:|
| Bytes | 1 016 347 | 80 131 |
| Bursts | 3 204 | 2 562 |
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
- Processor and memory.
- Real Stremio, which takes its own time to open a film, seek and pause.

## Through a real tunnel

By hand, once per release and with nobody watching a film: two programs that together play an evening through a Cloudflare
quick tunnel. They say whether the stream stayed open, what arrived, how late, and how well guests know when it was said.

```sh
cargo run -p wt-invite --example host -- DATA_DIR              # prints LOCAL PUBLIC ROOM, and closes with its input
cargo run --release -p wt-session --example evening -- LOCAL PUBLIC ROOM 120
```
