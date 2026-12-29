# Start the longest checks first and share the builds they use

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, not yet timed on GitHub

This replaces [the first split of the checks](checks-side-by-side.md). No test goes away. The sandbox and the rules
for pull requests stay the same. Changes to the check runner itself also exercise calls and both installations.

## What the user asked

> Review again and try to half the time and redue space

## What the agent chose

- Start the mixed rooms without waiting for the whole program's evening or the run without WebSocket. Keep `rs` on the same
  computer as the mixed rooms: it tells us which scenarios have a third person. Give a room a place **before**
  starting its task, so the order does not depend on which task happens to run first.
- Run the comparison of the relays apart from the two installations. Under Wine, let the changed crates' tests start
  without waiting for Clippy. This takes up to nine computers instead of seven and sets up Wine twice when both jobs run.
  Keep the local queue and the development and release builds as before.
- Prepare the tools while the built libraries arrive. Share a cache only when the producer builds the dependencies the
  reader needs with the same options. Keep the two Windows targets and Clippy's metadata separate. Only `main` saves
  builds. The checks that keep OpenH264 out of those builds still have to pass first.

## Not built or not tested

The three full trials with the libraries ready took 174, 178 and 199 seconds. Half the median is 89 seconds, a target,
not a result. One real poll and disappearance alone takes about 75 seconds. It must still take that time.

## See also

- [How we test](../TESTS.md), [testing from Linux](../WINDOWS.md)
