# The checks for a pull request run side by side on several of GitHub's computers, and end in about four minutes

- **Status:** replaced by [Start the longest checks first and share the builds they use](start-the-longest-checks-first.md)
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, in `check` and the Check and Windows calls workflows

It replaces [one computer that runs everything](check-on-github.md), which took between 26 and 30 minutes.

## What the user asked

> I think CI should be way faster, seems like a lot of time

> Try to reduce the total time to 4min, it is possible. Try everything you can. Keep the same funtionality tests, but try to do them differently

> Are you using this PC for building and testing? Locally should be fast too. Maybe working on each split till you optimize each step, then
> try on GitHub would be faster

## What the agent chose

- **Every part gets a computer of its own**, so the longest part decides how long everything takes. The repository is public, so
  GitHub's standard computers cost nothing, but it lends us only 20 at a time. So there are seven parts, not one for each stage.
- **All parts start at once.** Those with nothing to do end in seconds. To ask first which are needed would mean waiting twice for a free computer.
- **`check` stays the one list of what needs testing.** It also says which parts there are, and GitHub asks it.
- **No test goes away.** They wait side by side instead of one after another: most of the time went into waiting, for example for the 45 seconds
  after which the relay takes somebody for gone. The rooms with the original's code are all in one pool, 32 at a time on GitHub, and the longest
  ones start first. Eight test programs run at a time, and each starts only once.
- **On somebody's own computer, what waits also runs side by side**, in one turn of the queue: the tests beside the rooms, and then what is recorded
  beside the rooms with the original. There are at most 16 such rooms at a time, and it still gives way to whatever else wants the processor.
- **`main` keeps the libraries that others wrote, already built**, and pull requests use them. Before, only what had been downloaded was kept, and
  every run built hundreds of libraries again. GitHub keeps 10 GB for us, and all of it takes about 8, so pull requests keep nothing of their own.
  What nobody uses for seven days goes, and the next run takes longer.
- **The check for calls on Windows works the same way**, and tests a build made for development. The build that we hand out is optimized.
  When it is made, two copies of it talk to each other, but the whole list of tests does not run on it any more, and neither do the pictures.
- **What still holds:** the same checks on the proposed merge and on `main` after the push, compared there with the commit before the push. A new
  push to a pull request cancels the previous run. Read access only and no secrets, because code from outside runs here too.
- **Never cache or upload a program that contains OpenH264, or the codec itself.** Building it for a test does not mean we can distribute it.
  Where a part builds it, `.github/without-openh264.sh` takes it out before anything is kept, and nothing is kept if some of it is left.

## What it takes now

| | Before | Now |
|---|---|---|
| Check, with every part | 26 to 30 minutes | 3 min 20 s |
| Windows calls | 13 to 18 minutes | 2 min 53 s |

That is with the libraries that `main` keeps. After a change of the lock file or a new Rust, the first run builds them again.

## What did not work

- **cargo-nextest** starts a process for each test. On GitHub that takes as long as our own `interop/tests.sh`. But some computers look at a whole
  program each time it starts, and there it took minutes.
- **All the test programs at once.** Those that compute take the processors from those that have to answer in time, and some tests failed.

## See also

- [How we test](../TESTS.md), [what runs only for a release](real-stremio-only-for-a-release.md), [network limits](network-limits.md)
