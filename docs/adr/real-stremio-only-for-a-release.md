# Most tests are small, whole rooms run on a made-up clock, and the real Stremio is tested only for a release

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** partly: everything but the small films of the Windows scripts

## What the user asked

First, while several rooms with a real film ran at once and the computer was hard to use:

> beware that the cpu usage in the machine is crazy as of now. do we need real movie playback? if so, use low bitrates.

Then, about how to test:

> I told you something about "smoke tests" but i want you to decide the best balance and kind of tests for this project. Use independent agents to bring the best design

And when they saw the design, which still had one short room with a real film before each pull request:

> It sounds good, only run all e2e tests on releases as of now

Later the same day, about Windows:

> No need for "real" tests as such in windows.

## What the agent chose

- **"e2e" is whatever opens the real Stremio**, with a film or without. That is the agent's reading. The original's code and Wine without Stremio are not in it.
- **Most tests stay small**: one rule of one crate, or our page script in Node.
- **Whole rooms run on a made-up clock**, on every commit: the 59 scenarios we have, with a stand-in page, in both of our protocols. Half a minute on one core, and not six minutes on six.
- **One smoke test of the built program**: two real programs and a relay, with stand-in players, for a short evening.
- **Before a pull request also:** the same rooms on real threads, recorded so that nobody reaches outside; and, only when the change can matter to them, the rooms with the original, and for Windows clippy and the tests of the crates that changed.
- **For a release:** every test for Windows, the original's Windows program in a room with ours, and everything with the real Stremio, with small films (320x180, under 200 kbit/s with their sound) unless the picture is what is measured, and what we cost.
- **One command, `./check`**, goes from cheap to dear and stops at the first failure. [Two local builds may run together](two-local-builds.md) replaces the limit of one heavy job for ordinary builds, not measurements.
- **Before a merge**, what `./check` runs for a pull request, on the merged result. `proof.sh` no longer has to pass there.
- **A fault found with the real Stremio leaves a test without it behind.** Otherwise it would only be looked for again at the next release.

## What it costs

- **A fault that only the real player shows is found at a release, and not before the merge.** That is how it does things by itself, such as an extra jump, and what a new version of Stremio changes. Until the first release, nobody looks unless somebody asks.
- **A change in one crate that breaks another only on Windows** is found at a release too, unless it no longer builds.
- **A made-up clock cannot find** races between threads, work that takes long, or lost packets. The rooms on real threads can find the first two.

## Set aside

- **Mostly smoke tests.** A failure in a room does not say where the fault is. Of three faults put in on purpose, the small tests noticed all three and the rooms two.
- **A recording of the real player that tests play back.** It would grow old without anybody noticing.
- **Repeating a failed test by itself, or a result "not judged" on a busy computer.** A person can play one room again by its name.
- **A clock of our own.** Tokio's paused one is enough: it does not jump while a message is arriving.
- **`./check` on GitHub.** It would use up more of the account's minutes.

## See also

- [Issue 33](https://github.com/jaimeferj/stremiowt-rs/issues/33), [tests in a sandbox](tests-in-a-sandbox.md),
  [`./check` on GitHub after all](check-on-github.md), [tests against the original](../INTEROP.md)
- Since then, [what runs the original's code runs only when somebody asks](original-only-when-asked.md), not before a pull request or for a release.
- [`./check release`](integration-tests-for-a-release.md) runs what is for a release. It leaves out the long measurement of what we cost.
