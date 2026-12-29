# It speaks the original's protocol 3.6, odd cases included

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes, and compared in whole rooms with the original's code built for Linux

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

- Messages leave one at a time, so they cannot overtake each other. The original's can: once, on a very busy machine, its
  "my video is ready" arrived before "my video is loading", and the host waited for that guest for good.
- One that gets stuck is given up after 10 seconds.
- When a film is opened, "open" always leaves before the "wait for everyone" it causes. The original's host sometimes sends
  them the other way round.

One differs on purpose on the person's own screen only: a speed such as "953,7 Mo/s" is written as the program's language does,
not as the system does.

One was not chosen: when the relay hangs up without an answer, .NET itself asks four times in a row, and ours once. Both do it
again every 1.5 seconds.

## Not built or not tested

- In those rooms Stremio is a stand-in, written from reading the original's script and not compared with the script itself.
- Not played in a room: giving up a stuck message, the roulette's vote that opens by itself after 30 or 60 seconds, and a
  draw too big for the relay. Invites and tunnels are tested apart, without a room.
- The comparison runs the original's code built for Linux. Its Windows and Android programs write and read their messages with other code. That code was compared with ours, from the source Microsoft and Google publish, and both sides understand each other. The real Windows program runs under Wine: two copies meet in a room, and one has entered a room on our relay. Nothing was played in those rooms.
- No room yet with the real Android or Mac app.

## See also

- [The protocol](../PROTOCOL.md), [how it is compared](../INTEROP.md)
- [What the host says while everyone waits for its own video](paused-while-the-host-loads.md), which differs too
