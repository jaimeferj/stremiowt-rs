# Use stand-ins while editing and run the full check on the ready pull request

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** partly: the commands and guidance are in place, not every test uses a made-up clock

## What the user asked

> Are you using the new way to develop? I think tests locally take so long and we are not using moked stremio. We should make most test moked, and only when we are very sure about the

The message cuts off there. What follows is the lead agent's reading, not the rest of the user's sentence.

## What the agent chose

- Test a rule about time, a connection, a camera or a player with a stand-in and a made-up clock. Instead of repeating a test until
  a rare failure appears, make the stand-in cause it every time. For example, have the player stop answering at the moment of a seek.
- After related edits, use `./check edit NAME`. Before a commit and before review, use `./check commit`. The same passing run covers
  both if nothing changed. Keep all existing tests and assertions.
- Once approved, push once. GitHub runs the full `./check pr` on the ready pull request. Running it first on the laptop too would
  make every other checkout wait for the same work. Use it locally only for an early answer on rooms, the original or Windows.
  To reproduce a failed part, use `./check part NAME`.
- Save extra real-time runs such as calls between two programs, repeated Wine runs or every pair of versions for one pass after
  approval, or for a release. The [real Stremio](real-stremio-only-for-a-release.md) stays out of development.

This changes when we run the checks, not the [ten rules](quick-checks-while-you-work.md#what-the-user-asked) or the
[tenfold goal and measurements](ten-times-faster-edits.md#what-we-measured). [A draft gets no checks](checks-wait-until-ready.md).

## See also

- [The short guide](../DEV-LOOP.md), [how we test](../TESTS.md#while-you-work)
- Since then, [the original's code runs only when somebody asks](original-only-when-asked.md), so `./check commit` doesn't run it either
