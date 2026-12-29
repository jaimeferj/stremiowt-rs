# No window: a panel inside Stremio, a tray icon and commands

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** agent
- **Built:** yes, on Linux

## What the agent chose

- **The panel inside Stremio does almost everything**, as in the original: open a room, join one, invite, and switch "Host controls".
- **A tray icon and terminal commands** do what the panel cannot while Stremio is closed.
- **When Stremio closes, a room goes on**, as in the original. Without a room, the program ends too.

Why: a window would repeat the panel, and bring GTK or a drawing library with it. Desktops without a tray, such as Fedora's GNOME, lose nothing they need.

## Not built or not tested

- The tray icon and the notifications have only been tried on a message bus made for the test, not on a real desktop.
- Not on Windows yet.
- Not in the first version: the film diary and its ratings window, statistics, and choosing the language (it uses the system's; a settings file can say another).

## See also

- [The program](../APP.md)
