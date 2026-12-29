# It runs on Windows too

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes, tried under Wine only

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

- **A real Windows PC.** Everything so far ran under Wine.

## See also

- [The program](windows-program.md), [installing it](windows-install.md), [how it reaches Stremio's page](windows-debugging-port.md), [building and testing for Windows](../WINDOWS.md), [issue 2](https://github.com/jaimeferj/stremiowt-rs/issues/2)
