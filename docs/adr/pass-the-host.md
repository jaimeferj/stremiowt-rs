# The host can pass their role to someone else in the room

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** no

The original cannot do this: whoever opens the room is the host until it ends.

## What the user asked

> i wanna make sure that in the linux-linux, linux-windows and windows-linux host-clients we can pass the host to another user in the room

## What the agent chose

The host is a role. The room's server is a place: the computer of whoever opened the room. They move separately.

**Step 1, pass the role.** Nobody reconnects and the invite stays valid. The room still ends if the first host closes the program, and the program says so.

- Only the current host can pass it, and the other person has to accept.
- There is never more than one host, and the server decides who it is. If the new host disconnects, the role goes back to the computer with the server.
- Not during a roulette draw or while the room waits for someone, and not to a name that two people have.

**Step 2, move the room** to the new host's computer, so that the first one can leave. The new server has to be reachable before anybody moves; otherwise nothing changes.

**Only between our own programs.** Its messages will be version 2 of [the fast protocol](fast-protocol.md), and 3.6 does not change. Guests with the original should not notice step 1, and need a new invite in step 2.

**Our server will refuse the host's regular `sync` from anybody else.** The original lets it through, even with "Host controls" on. No original program sends it as a guest.

## Not built or not tested

- All of it, and nobody is on it yet. It comes after the link to Stremio and the fast protocol.

## See also

- [Issue 7](https://github.com/jaimeferj/stremiowt-rs/issues/7)
- [Who controls playback](guests-control-playback.md)
