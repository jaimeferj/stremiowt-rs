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
- **Open at the same time must never break a room or a film.** Both need the same Stremio, so our program says what is in the way and what can be done. It never closes the original or Stremio by itself.
- **No administrator rights to install.**

## Not built or not tested

- Nothing has been tried yet with both really installed, on Linux or on Windows.
- The original's streaming service can take the port our link needs: see [the known problem](script-in-stremio-page.md).
- How somebody opens an invite in our program with a click is not decided. Pasting the code always works.

## See also

- [Issue 8](https://github.com/jaimeferj/stremiowt-rs/issues/8), [the program's names](../APP.md)
