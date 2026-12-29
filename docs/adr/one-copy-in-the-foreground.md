# One copy of the program runs, in the foreground, and the panel, the tray and the commands all go through it

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** agent
- **Built:** yes, on Linux; tried with the real Stremio app in a sandbox, without the Internet

How it is used is in [APP.md](../APP.md).

## What the agent chose

- **One copy at a time.** The Stremio app can only have one of us in its page, and a second copy would open a second room without anybody
  noticing. A lock on a file decides who is first. The system lets go of it however a program ends, so nothing has to be cleaned up.
- **In the foreground, not in the background.** The room ends when the program does, and Ctrl+C is how people expect to end something
  they started in a terminal. Started from the menu of the desktop, it is ended from the tray or with `stremiowt-rs quit`.
- **Later commands are handed over a Unix socket** in `$XDG_RUNTIME_DIR`, one line of JSON at a time. Only the user can open that folder,
  so there is no password. A port could be opened by any program on the computer and by web pages.
- **Everything is one loop with one state.** The panel, the tray, `status` and the notifications are drawn from that state and only ask the
  loop for changes. That is why the "Host controls" switch cannot say one thing in the tray and another in the panel.
- **The room opens before friends can get in.** A new address of the tunnel can take minutes to work. The host is in the room meanwhile, and is
  told in the panel, the terminal and a notification when friends can enter. They can give up at any moment, also while the room is still
  opening: in the panel, in the tray or with `leave`. The original only offers to leave a room that is open.
- **A Stremio that is already open is left alone.** The person may be watching something. [Ours opens next to it](own-stremio-next-to-others.md), and
  we close neither.
- **Giving up a room can end the program.** If a Stremio of ours is still open from last time, `host` and `join` wait until it is closed.
  Whoever gives them up with `leave` meanwhile wants no Stremio any more either, and one would open by itself later. So the program ends.
- **The invite is never in the log.** Whoever has it can enter the room, and people send logs to each other. Terminal and `status` show it.

## Not built or not tested

- Nobody has watched a film with it yet, and the program has not opened a real tunnel: its tests use a stand-in for `cloudflared`.
- Windows has none of this yet: socket, tray and notifications are in `crates/wt-app/src/linux`, and the rest builds without them.

## See also

- [APP.md](../APP.md), [STREMIO.md](../STREMIO.md), and issues #3 and #7.
