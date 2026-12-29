# With no acknowledgements, protect a guest’s action for 1.5 seconds

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, tried with simulated players only; not yet with the real Stremio app

Every 5 seconds the host says where the film is. If a guest paused while “playing” was on its way, their film started again until the next message. A play or jump could be undone too. An agent saw this with the original as host. In a simulated room before the change, every crossing pause was undone: 8 of 8 with 40 ms of delay and 20 of 20 with 100 ms.

## What the agent chose

Where the room cannot [acknowledge actions by number](stay-close.md), our guest ignores a regular update for 1.5 seconds after their own play, pause or jump. Use the time it was sent if known, otherwise the time it arrived. No change on the wire. Someone else’s action, the start after a wait or the answer to an explicit request still counts. With host controls on, guest actions are not shared. If controls come on just after an action, ask again: the host may already have refused it.

## Set aside

A shorter time may not cover the trip through a tunnel. A longer one would leave a guest in the wrong place for longer. On a particularly bad connection 1.5 seconds can still be too little. An original guest still decides for itself.

[Issue 29](https://github.com/jaimeferj/stremiowt-rs/issues/29) · [The protocol](../PROTOCOL.md), 5.4
