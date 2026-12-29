# Everyone in the room can control playback, unless the host keeps it for themselves

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** partly: the room does it, also between ours and the original's, with the switch off, on and changed during a session; the switch is in the panel, the tray and the commands, on Linux

## What the user asked

> Tell to the rust implementation to allow also for clients to control that, as of now is not working for linux

> i mean playback i the rust implementation yes

> i wanna make sure that in the linux-linux, linux-windows and windows-linux host-clients we can pass the host to another user in the room and let anyone has host-controlls (for playblack)

Asked whether the host should also be able to let only chosen people control playback:

> Everyone is alright, i intend to use it only with one person more in the room.

## What the agent chose

- **"Host controls" is off when a room opens, on every system.** Guests can then play, pause, seek and change episode, and the host's player follows.
- **The host can switch it at any time**, in the panel, in the tray or with a command.
- **The original's Linux app forces it on, and we don't copy that.** The protocol allows both, so nothing changes in it.

## Not built or not tested

- A whole room with real Stremio apps, in none of the pairs: Linux with Linux, Linux with Windows, Windows with Linux.
- The original forces the switch because the actions of others "don't apply well here yet" on Linux. **It does not happen to us**: with the real Stremio app and a film playing, everything a guest does is followed without jumps, and nothing is sent back ([what was tried](../STREMIO.md#guests-who-play-pause-and-seek)). What went wrong in the original was only read in its code, not tried.
- When the host uses the original's Linux app, guests cannot control playback. We cannot change that from our side.

## See also

- [Section 4 of the protocol](../PROTOCOL.md), [issue 7](https://github.com/jaimeferj/stremiowt-rs/issues/7)
- [Passing the host](pass-the-host.md)
