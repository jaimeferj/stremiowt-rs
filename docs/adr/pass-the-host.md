# The host can pass their role to someone else in the room

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** partly: the role can be passed, tried with two real Stremio apps in a sandbox on Linux and with the Windows program in Wine; the room cannot move

The original cannot do this: whoever opens the room is the host until it ends.

## What the user asked

> i wanna make sure that in the linux-linux, linux-windows and windows-linux host-clients we can pass the host to another user in the room

And later, on 2026-12-28:

> we can pass the host to another user in the room

> Everyone is alright, i intend to use it only with one person more in the room

## What the agent chose

The host is a role. The room's server is a place: the computer of whoever opened the room. They move separately.

**Step 1, pass the role.** Nobody reconnects and the invite stays valid. The room still ends if the first host closes the program, and the program says so.

- Only the current host can pass it, and the other person has to accept.
- There is never more than one host, and the server decides who it is. If the new host disconnects, the role goes back to the computer with the server.
- Not during a roulette draw or while the room waits for someone, and not to a name that two people have.

**Step 2, move the room** to the new host's computer, so that the first one can leave. The new server has to be reachable before anybody moves; otherwise nothing changes.

**Only between our own programs.** Its messages will be version 2 of [the fast protocol](fast-protocol.md), and 3.6 does not change. Guests with the original should not notice step 1, and need a new invite in step 2.

**Our server will refuse the host's regular `sync` from anybody else.** The original lets it through, even with "Host controls" on. No original program sends it as a guest.

## Decided while building step 1

Agent, 2026-12-29. The messages are in [section 8 of FAST.md](../FAST.md#8-passing-the-host).

- **The server only refuses a guest's `sync` once the role has moved for the first time.** Until then a guest's `sync` passes, as in the original, so the comparison with it stays exact.
- **The role goes with a yes, not with a click.** The host asks, the other person answers, and the host's program passes the role when nothing is under way. A question ends after a minute.
- **The room's list of films stays with whoever opened the room**, in their file. A new host draws from it and nobody's own list is touched.
- **Everybody's program keeps track of a wait and of a draw**, so that whoever gets the role back from a host who vanished can end them.
- **Whoever opened the room cannot take the role back by force.** They get it when the host gives it back, leaves or is lost.
- **A wheel that still turns when the role moves is called off.** Only the old host knows its films. The role is not passed while it turns, so this is for a host who vanished.
- **The server always answers when the host passes the role**, also when it stays. The host's program stops nothing before it hears that.
- **An original relay gets a 2 where it got a 1**, in the one header that asks who answers, until its first answer. That header has always said the highest version we know, and the original does not read it. Everything else it gets stays the same byte for byte. Asking as version 1 first and changing in the middle of a visit would be one more way for two of our programs to disagree, for nothing anyone would notice.
- **The host who leaves gives the role back first**, and waits at most a second for that to be sent. Otherwise the room would have no host for 45 seconds.

## Not built or not tested

- Step 2, moving the room.
- On a real Windows computer. In Wine, the program with the real Stremio 5 gives the role away and gets it back, without a film.
- In the middle of a film between Windows and Linux. It ran once in Wine on an overloaded laptop: the role went both ways, but films fell behind and five checks failed. That looks like the load, but it is not proved, so it does not count.
- Through a real Cloudflare tunnel, and by two people with a film.
- After a tie in a vote, the button that opens the film anyway does not move with the role: the old host's does nothing then, and the new host has none.

## See also

- [Issue 7](https://github.com/jaimeferj/stremiowt-rs/issues/7)
- [Who controls playback](guests-control-playback.md)
