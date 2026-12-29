# Start the longest checks first and share the builds they use

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, 118 seconds for the median full Check with warm caches

This replaces [the first split of the checks](checks-side-by-side.md). No test goes away. The sandbox and the rules
for pull requests stay the same. Changes to the check runner itself also exercise calls and both installations.

## What the user asked

> Review again and try to half the time and redue space

## What the agent chose

- Start the mixed rooms without waiting for the whole program's evening or the run without WebSocket. Keep `rs` on the same
  computer as the mixed rooms: it tells us which scenarios have a third person. Give a room a place **before**
  starting its task, so the order does not depend on which task happens to run first. With 32, 40 and 48 places the mixed
  rooms took 90, 82 and 79 seconds. Use 40 on GitHub and keep 16 locally.
- Run the comparison of the relays apart from the two installations. Under Wine, let the changed crates' tests start
  without waiting for Clippy. This takes up to nine computers instead of seven and sets up Wine twice when both jobs run.
  Pass the same settings for debug information and incremental builds into Wine as on the Linux runner.
- Start the three longest test programs first. In the one that starts browsers, run eight tests at a time instead of
  sixteen. Wait for the test page to answer: its port file can exist before there is anything in it.
- Prepare the tools while the built libraries arrive. Share a cache only when the producer builds the dependencies the
  reader needs with the same options. Keep the two Windows targets and Clippy's metadata separate. Only `main` saves
  builds. The checks that keep OpenH264 out of those builds still have to pass first.

## What we measured

From the start of Check to the end of its last job, with all parts selected and the libraries ready:

| Trial runs on GitHub | Seconds | Median | Median sum of job times |
|---|---|---|---|
| Earlier split: 52583368268, 52583353689, 52582546680 | 174, 178, 199 | 178 s | 875 s |
| New split: 52610255366, 52610654870, 52610930778 | 114, 122, 118 | 118 s | 766 s |

These are different revisions, not two runs of the same commit. The three new runs each passed 67 rooms with WebSocket,
67 without and 155 with the original. The relay comparison, mixed rooms and recording each finished last once.
One real poll and disappearance alone takes about 75 seconds. The target of 89 seconds leaves only 14 for everything else
on that computer, including setup and compilation. We did not reach it.

With both Wine caches empty, trial 52608780158 took 162 seconds. The two caches together took 594 MB, compared with
631 MB for the one they replace. In run 52610654677 the Linux camera tests restored the exact cache used by the Linux
call tests. The old separate camera cache (1.55 GB) is still in use until the change reaches `main`.

## See also

- [How we test](../TESTS.md), [testing from Linux](../WINDOWS.md)
- Since then, [the mixed rooms, the comparison of the relays and the two installations run only when somebody asks](original-only-when-asked.md).
