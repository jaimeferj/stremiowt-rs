# Short codes, GIF search and the invite page are off, and no server is built in

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** agent
- **Built:** partly: off on `main`; the settings come with the program, on another branch

In the original, these three work through a server of its author.

## What the agent chose

- **Off until the user decides.** A short code would send that server the room's address and code, and GIF search what people type.
- **Long invites (`WT-…`) need no server of the author**, so rooms work without these three.
- **Three settings, empty by default**, for whoever wants to name a server: `shortCodeServer`, `gifServer` and `invitePage`. The program never fills them in.

## Open for the user

- Should our program use the original author's server for short codes, GIF search and the invite page, or stay without them?

## See also

- [No telemetry](no-telemetry.md), [the program's settings](../APP.md)
