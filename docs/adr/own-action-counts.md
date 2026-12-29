# What a guest does is not undone by what the host said before it heard of it

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, tried with simulated players only; not yet with the real Stremio app

Every 5 seconds the host tells everyone "playing, at minute X". If a guest paused while that was on its way, their film started again, and stopped at the next message, up to 5 seconds later. A play or a jump was undone in the same way. An agent saw it once in a room with two real Stremio apps, with the original StremioWT as host.

## What the agent chose

- **For 1.5 seconds after a guest's own play, pause or jump, the host's regular message does nothing on that guest's page.** The host says it again 5 seconds later, and has heard of the action by then.
- **Between our own programs, the time at which it was said counts**, so a message that took long to come is known to be old. With an original as host nobody says that time, so it is the time at which it came.
- **Everything else counts at once:** what somebody else does, the start after a wait, and the host's answer when a page asks where everyone is.
- **"Host controls" work as before.** Under them a guest's action is not shared, so there is nothing to protect, and the host's message brings the guest back. If they come on up to 1.5 seconds after the action, it may have been refused already, so the page asks where the host is.

This is also new in a room with the original. There, our program did the same as the original until now. An original guest still goes back to what the host said, because its own script decides. There is no new message on the network.

## Set aside

- **Less than 1.5 seconds.** It has to be longer than the way to the host and back, also through a tunnel on a slow connection. Waiting too long costs little: one message of the host's is passed over, and what it would have corrected is corrected 5 seconds later.
- **More than 1.5 seconds.** On a bad network, sending an action can take up to 10 seconds, and one that takes longer than 1.5 is still undone, as in the original. Waiting that long every time would mean that for as long nothing brings back a guest who ended up somewhere else. What the host says in that time only does what it does in the original, see [the record on staying close](stay-close.md).
- **The same for what another guest does.** Only the host's own page can be late there, and it hears of the action from the relay in the same program: a few thousandths of a second in every five seconds.

## See also

- [Issue 29](https://github.com/jaimeferj/stremiowt-rs/issues/29)
- [The protocol](../PROTOCOL.md), 5.4
- [Our own programs stay within a tenth of a second of each other](stay-close.md): there, such a message already closed no gap
