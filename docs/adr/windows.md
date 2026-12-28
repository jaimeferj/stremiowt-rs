# It runs on Windows too

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** partly: rooms and invites, under Wine; the link to Stremio and the program are missing

## What the user asked

> yes, we need to build also support for windows

> i wanna make sure that in the linux-linux, linux-windows and windows-linux host-clients we can pass the host to another user in the room

Asked whether it has to work with Stremio 4 on Windows too, or Stremio 5 is enough:

> 5 is enough

## What the agent chose

- **One code for both systems.** Only what really differs is written twice, such as making `cloudflared` end together with our program.
- **Built with MinGW**, from Linux. Microsoft's own tools need their SDK and its licence. Our code does not depend on the choice, so a release can still change it.
- **Before a release, somebody tries it on a real Windows PC**: see [how Windows is tested](windows-tests-in-wine.md).

## Not built or not tested

- **How our script reaches Stremio's page on Windows is not decided.** The original uses a debugging port. The way used [on Linux](script-in-stremio-page.md) does not carry over: from its source, the Windows app opens Stremio's site directly, with no local server in between. [The routes](../WINDOWS.md#reaching-stremio-5s-page) are compared; none has been run.

## See also

- [Building and testing for Windows](../WINDOWS.md), [issue 2](https://github.com/jaimeferj/stremiowt-rs/issues/2)
