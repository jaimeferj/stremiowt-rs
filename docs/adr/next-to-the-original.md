# It installs and runs next to the original StremioWT

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** no: being worked on in the branch `side-by-side`

## What the user asked

> i want the app to work without uninstalling the original one, working side-by-side, so it is easier to install, without having to uninstall the other one.

## What the agent chose

- **Names of its own everywhere**: the program is `stremiowt-rs`, and so are its menu entry and its folder. It never reads or writes the original's folders, and does not import its settings or history.
- **The original keeps the `stremiowt://` links.** Ours does not register for them.
- **Installed side by side must always work.** Installing, updating or removing one changes nothing in the other.
- **Open at the same time must never break a room or a film.** Our program never closes the original or Stremio by itself. It [opens a Stremio of its own](own-stremio-next-to-others.md) next to the open one.
- **No administrator rights to install.**

## Not built or not tested

- Nothing has been tried yet with both really installed, on Linux or on Windows. The original's streaming server and our Stremio have been tried together, in a sandbox.
- An invite cannot be opened in our program with a click: [it is pasted](install-from-one-file.md).

## See also

- [Issue 8](https://github.com/jaimeferj/stremiowt-rs/issues/8), [what each program uses, and what happens where both want the same](../SIDE-BY-SIDE.md), [the program's names](../APP.md)
