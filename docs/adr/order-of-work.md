# First the original's protocol, then the Stremio app, then everything new

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** partly: the first stage passes its comparison with the original; of the second, the link to Stremio and the program are there on Linux, and nobody has watched a film with friends in it yet

## What the user asked

> The final version of the project should be at first identical in the protocol sense (the backend), and then allow for an easy connection with the Linux app, instead of relying on Chromium

About voice and camera:

> Probably dont wanna interfere with the current implementation and put it as a new feature in the github repo as an issue?

About the fast protocol:

> We can start working on the optimized protocol, because is a new vertical. […] go ahead using a new worktree and such

## What the agent chose

New features can be built early, on their own branches. What waits is their way into `main`:

| | Goes into `main` |
|---|---|
| [Fast protocol](fast-protocol.md) and [direct connections](direct-connections.md) | after 3.6 has passed its comparison with the original, because 3.6 is what they fall back to. Direct connections also need the fast protocol |
| [Passing the host](pass-the-host.md) | after the link to Stremio and the fast protocol |
| Stremio on [Windows](windows.md) | after Stremio on Linux |
| [Voice and camera](voice-without-a-browser.md) | after both stages |
| The program that measures network use | whenever it is ready |

## Not built or not tested

- The comparison is with the original's code built for Linux. [What it leaves out](same-protocol.md#not-built-or-not-tested).

## See also

- [Who builds what](../VERTICALS.md)
