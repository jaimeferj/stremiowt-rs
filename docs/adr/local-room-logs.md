# The current and previous runs have local logs, not messages in the room

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, tested on Linux with a stand-in for Stremio

## What the user asked

> Are we logging to any file useful information? Or to the chat? Since its very early releases we could make use from them. Create an issue about it, then work on it

## What the agent chose

- Keep one previous log. Restarting is often the first thing people try after a failure. Keep the size limit on each
  run, and remove both files on uninstall. Only the copy that starts the app can replace a log.
- Give the paths with `stremiowt-rs logs`, even after the program stops. Do not print a whole log by accident:
  existing entries can name people. Let the person choose what to share.
- Write changes in the room and the connection as counts and fixed labels, not copies of the panel or messages.
  That shows where things stopped without recording another copy of anyone's name, invite or film.
- No automatic reports or diagnostic messages in chat. The people watching together do not need to see each other's logs.

## See also

- [Issue #83](https://github.com/jaimeferj/stremiowt-rs/issues/83), [the program](../APP.md),
  [one copy](one-copy-in-the-foreground.md) and [no telemetry](no-telemetry.md).
