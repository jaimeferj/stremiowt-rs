# It speaks the original's protocol 3.6, odd cases included

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** partly: all on `main`, the comparison of whole rooms is not finished

Friends with StremioWT 4.2.x on Windows, Mac, Linux or Android can share a room with us, whoever hosts.

## What the user asked

> create a rust project to implement StreamioWT using the same protocol version and everything, just in another language

> The final version of the project should be at first identical in the protocol sense (the backend)

## What the agent chose

- **"Everything" means every kind of message**, the roulette too.
- **"Identical" is shown by running the original's code next to ours**, not by reading it. It is pinned to one commit, `c29683a`.
- **Its bugs stay when they show on the wire**, with a comment. The protocol is not improved here: that is what [the fast protocol](fast-protocol.md) is for.
- **Its limit on invites stays**: they can only lead to a Cloudflare tunnel or to a home network. It is a security check.
- **Not ported:** telemetry, bug reports and the updater ([why](no-telemetry.md)), and the film diary.

Three things differ on purpose, in how the program sends and not in what it says:

- Messages leave one at a time, so they cannot overtake each other.
- One that gets stuck is given up after 10 seconds.
- When a film is opened, "open" always leaves before the "wait for everyone" it causes.

## Not built or not tested

- Whole rooms that mix both programs are compared on the branch `interop`, not on `main` yet.
- The comparison runs the original's code built for Linux. Its Windows and Android programs write and read their messages with other code. That code was compared with ours, from the source Microsoft and Google publish, and both sides understand each other. Whole rooms with the real Windows program were not compared; it starts under Wine.
- No room yet with the real Android or Mac app.

## See also

- [The protocol](../PROTOCOL.md), [how it is compared](../INTEROP.md)
