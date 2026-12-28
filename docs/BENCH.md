# What a room costs on the network

`wt-bench` measures how much our program sends and receives, how often, and how fast a room reacts. It compares the
numbers with `crates/wt-bench/limits.json` and fails when one is over its limit, so a change that makes the program
slower or heavier is seen before it goes in.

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
from `wt-interop`. Nothing leaves the computer.

For protocol 3.6 the proxy takes our `X-WT-Fast` header out of every request. Then both ends see an original program in
the other, as in a room with one ([FAST.md](FAST.md)).

Time is made up: two hours pass in seconds, and 40 ms are 40 ms however slow or busy the computer is. So the counts and
the times should be the same in CI and on a laptop, and a limit can be close to the number.

## The numbers

| Number | Meaning |
|---|---|
| Bytes | What the guests sent and received, all of them together, HTTP headers included. |
| Bursts | How often something was sent or arrived. Bytes at the same instant count once. Every burst wakes up the program and the network. |
| Requests | How many times a guest connected to the relay. A stream is one. |
| Reaction | From someone's action until everyone sees it: the mean. |
| Apart | How far the guests' players were from the host's, looked at once per second: the mean. |

The host's own session is on the same computer as the relay, so its traffic does not count.

"A film of two hours" adds up the situations in a room of 4, each as many times as it happens in an evening (`times` in
`situations.rs`), and divides by the 3 guests. How often each one happens is a guess.

## The limits

`limits` writes 15 % above the measured number, and 5 % for the film of two hours. The second one catches a change that
makes everything a little worse and nothing much worse.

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
