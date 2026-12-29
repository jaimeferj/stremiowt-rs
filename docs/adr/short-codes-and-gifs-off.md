# Short codes, GIF search and the invite page are off, and no server is built in

- **Status:** replaced by [A room has a short code and a link, and iroh's public lookup keeps what they lead to](short-codes-in-irohs-lookup.md)
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes

In the original, these three work through a server of its author.

## What the user asked

Asked whether our program should use that server for short codes, GIF search and the invite page:

> we shouldnt use the original authors server for anything

## What the agent chose

- **Off.** Without the author's server nobody provides these three. A short code would send that server the room's address and code, and GIF search what people type.
- **Long invites (`WT-…`) need no server of the author**, so rooms work without these three.
- **Three settings, empty by default**, for whoever runs a server of their own: `shortCodeServer`, `gifServer` and `invitePage`. The program never fills them in.

## Not built or not tested

- Short codes and the invite page have only been tried with a server made for the tests, and GIF search only in the tests of `wt-session`,
  not in the whole program. No real server of this kind has been tried.

## See also

- [GIF search and the invite page are off](gif-search-and-invite-page-off.md): that part still holds
- [No telemetry](no-telemetry.md), [the program's settings](../APP.md)
