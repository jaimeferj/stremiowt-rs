# Windows is tested from Linux, in a container with Wine and without a virtual machine

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes, except with the real Stremio

## What the user asked

> For the windows part, i think we should rely on local tests for the day-to-day, from a linux container or very-light vm, since i dont have access to a windows computer normally

> Probably using a whole VM is too much for me, isnt wine good-enough to test this app?

## What the agent chose

- **One command** builds the program for Windows and runs its tests under Wine, in a Docker container. Nothing else has to be installed.
- **Wine is not Windows.** What it cannot show waits for a borrowed Windows PC before a release: the firewall's question, the warning about unknown programs, antivirus, the installer, smooth playback, sound and camera.

## Set aside

- **A virtual machine with Windows 11**, the agent's first plan. The user found it too much.
- **GitHub's Windows machines** for every day. They stay possible for a release; they have no sound or camera.

## Not built or not tested

- Stremio 5 under Wine. If it does not run, the tests will use a stand-in page.
- The comparison with the original, and the checks of whom we contact, run on Linux only.

## Open for the user

- May the test container install WebView2, the browser part that Stremio 5 needs? It comes with Microsoft's licence.

## See also

- [Building and testing for Windows](../WINDOWS.md), [issue 2](https://github.com/jaimeferj/stremiowt-rs/issues/2)
