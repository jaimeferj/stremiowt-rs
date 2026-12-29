# Windows is tested from Linux, in a container with Wine and without a virtual machine

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes

## What the user asked

> For the windows part, i think we should rely on local tests for the day-to-day, from a linux container or very-light vm, since i dont have access to a windows computer normally

> Probably using a whole VM is too much for me, isnt wine good-enough to test this app?

Asked whether the test container may install WebView2, which comes with Microsoft's licence:

> ok, in another issue to improve testing

## What the agent chose

- **One command** builds the program for Windows and runs its tests under Wine, in a Docker container. Nothing else has to be installed.
- **Wine is not Windows.** What it cannot show waits for a borrowed Windows PC before a release: the firewall's question, the warning about unknown programs, antivirus, the installer, smooth playback, sound and camera.

## Set aside

- **A virtual machine with Windows 11**, the agent's first plan. The user found it too much.
- **GitHub's Windows machines** for every day. They stay possible for a release; they have no sound or camera.

## Not built or not tested

- The daily tests use a stand-in page. The real Stremio 5 runs in [a step of its own](windows-real-stremio.md), also in rooms.
- The original's own Windows program runs there and enters rooms ([how](../INTEROP.md#on-windows)), also with our session and relay, but
  with Wine's .NET instead of Microsoft's and with stand-in pages. It runs [next to our whole program](../SIDE-BY-SIDE.md#on-windows) too, but
  not yet in one room with it.
- The other comparisons with the original run on Linux only. Whom the program contacts [is recorded there](no-telemetry.md) too.

## See also

- [Building and testing for Windows](../WINDOWS.md), [issue 2](https://github.com/jaimeferj/stremiowt-rs/issues/2)
