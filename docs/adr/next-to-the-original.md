# It installs and runs next to the original StremioWT

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** partly: on Linux, both can be installed and removed next to each other, and have a room each at the same time, tried in a sandbox; on Windows, both can be installed and removed next to each other, but only one of them can have Stremio at a time, tried under Wine

## What the user asked

> i want the app to work without uninstalling the original one, working side-by-side, so it is easier to install, without having to uninstall the other one.

## What the agent chose

- **Names of its own everywhere**: the program is `stremiowt-rs`, and so are its menu entry and its folder. It never reads or writes the original's folders, and does not import its settings or history.
- **The original keeps the `stremiowt://` links.** Ours does not register for them.
- **Installed side by side must always work.** Installing, updating or removing one changes nothing in the other.
- **Open at the same time must never break a room or a film.** Our program never closes the original or Stremio by itself. It [opens a Stremio of its own](own-stremio-next-to-others.md) next to the open one.
- **No administrator rights to install.**

## Not built or not tested

- On Linux, both have been [installed on one made-up computer](../SIDE-BY-SIDE.md#tried), in both orders, and both have had a room at the same
  time. A real login, the Internet and a film in the original's own window [have not been tried](../SIDE-BY-SIDE.md#not-tried-yet).
- On Windows, both have been [installed on one made-up computer](../SIDE-BY-SIDE.md#on-windows) too, under Wine and with a stand-in for Stremio.
  There is only one Stremio per person there: ours opens no room while the original has it, and the original closes ours for its own. Our room
  goes on then, but its person has no Stremio in it. Nobody has tried it on a real Windows.
- An invite cannot be opened in our program with a click: [it is pasted](uninstall-keeps-films-and-settings.md).

## See also

- [Issue 8](https://github.com/jaimeferj/stremiowt-rs/issues/8), [what each program uses, and what happens where both want the same](../SIDE-BY-SIDE.md), [the program's names](../APP.md)
