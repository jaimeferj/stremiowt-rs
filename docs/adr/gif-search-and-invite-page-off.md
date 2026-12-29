# GIF search and the invite page are off, and no server is built in for them

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes

Nothing changes here for these two. The page is new because [short codes](short-codes-in-irohs-lookup.md), which shared [the old page](short-codes-and-gifs-off.md) with them, now work.

## What the user asked

Asked whether our program should use the original author's server for short codes, GIF search and the invite page:

> we shouldnt use the original authors server for anything

## What the agent chose

- **Off.** Without the author's server nobody provides these two. GIF search would also send that server what people type.
- **Three settings, empty by default**, for whoever runs a server of their own: `gifServer`, `invitePage` and `shortCodeServer`. The program never fills them in.

## Not built or not tested

- The invite page has only been tried with a server made for the tests, and GIF search only in the tests of `wt-session`,
  not in the whole program. No real server of this kind has been tried.

## See also

- [No telemetry](no-telemetry.md), [the program's settings](../APP.md)
