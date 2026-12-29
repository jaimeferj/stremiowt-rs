# The tests that run the original's code run only when somebody asks

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes, in `check` and in the workflow With the original

Until now they ran for every pull request that touched what goes from one person to another, and for each release.

## What the user asked

> Same with the interop tests, we already have that part covered, and i dont intend to change it. Make that part only run if the user says so or if an agent is really keen on it, but it should not be the default.

They had said before, about how long everything takes:

> I want fast iterations overall!

## What the agent chose

- **"Interop" is every test that runs the original's code.** That is the agent's reading. The rooms with only our program (`rooms`, `polling`), the
  evening and the recorded rooms have nothing of the original, so they still run by themselves, although their scripts are in `interop/` too.
- **No file that changes starts them**, on GitHub or on somebody's computer: not the protocol, not their own scripts, not `check`.
- **`check` says when there may be a reason.** If what speaks to the original changed, `./check commit`, `./check plan` and `./check pr` say so in one line,
  with the command. That is when an agent can be keen on it. It says in the pull request whether it ran them.
- **On GitHub they have a workflow of their own**, which starts only by hand and runs one of the four.
- **A release doesn't run them by itself either.**
- **None of them goes away or gets weaker**:

| | Here | On GitHub, With the original |
|---|---|---|
| The two relays, and the rooms where somebody has the original | `./check original` | `original` |
| Both programs installed on one computer | `./check beside` | `beside` |
| Its Windows program in a room with ours, under Wine | `interop/slot.sh interop/windows/room.sh ours`, or with everything else for Windows `./check windows original` | `windows-original` |
| Its Windows program and ours on one computer, under Wine | `interop/slot.sh interop/windows/room.sh beside`, or `./check windows beside` | `windows-beside` |

## What still looks at it every time

What the original's code wrote is kept in files: its JSON, its invites, its texts and what its relay answers. The tests of `wt-protocol`, `wt-invite`,
`wt-i18n` and `wt-relay` compare ours with them on every commit. None of that needs the original.

## What it costs

- **A change that only shows in a whole room with the original is found when somebody asks**, and perhaps after the merge: a wrong order of messages, or a
  field that the original reads in another way.
- **So is one that disturbs the original's installation** on the same computer.

## What it saves

Measured on GitHub on 2026-12-30 with the same small change in `wt-session`, before and after:

| | Before | After |
|---|---|---|
| The computer with the rooms | 110 s | 21 s |
| The computer with the original | 106 s | not needed |
| All the computers together | 762 s | 529 s |
| Until the checks were done | 118 s | 122 s |

The wait stays the same, because the longest parts are now the tests and the Windows build. What is left over is one computer of the 20, and nothing has to fetch
or build the original's code any more. On somebody's own computer that build and its rooms are what `./check commit` no longer waits for.

## See also

- [Issue 93](https://github.com/jaimeferj/stremiowt-rs/issues/93), [how we test](../TESTS.md), [tests against the original](../INTEROP.md)
- What said otherwise before: [the real Stremio only for a release](real-stremio-only-for-a-release.md) and
  [the longest checks first](start-the-longest-checks-first.md). The rest of both still holds.
