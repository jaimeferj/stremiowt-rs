# Two local builds may run together, but a measurement gets the computer to itself

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, verified with isolated queues and separate checkouts

This decision replaces only the one-job limit in [how we test](real-stremio-only-for-a-release.md). The choice of tests, including
real Stremio only for a release, and [how they run on GitHub](start-the-longest-checks-first.md) still hold.

## What the user asked

> why cant we run them in parallel?

An edit check had waited over 26 minutes. A release check held the only place for over 16 of those minutes.

## What the agent chose

- Two checkouts can build, lint or run ordinary crate tests at once. Each gets half the usual four workers and half the
  usual CPU weight. Formatting and planning still need no place in the queue.
- Keep one queue for heavy work. Once a measurement is next, let the builds finish and admit no more until it is done.
  A busy processor can look like a slow connection to a camera test. A room run that starts many programs at once also runs alone.
- Share compilation of `wt-session` and `wt-app`, but keep their full suites in the same kind of turn as the workspace
  runner. With just two test threads, a warm run of each took about three times as long. Short edits still run separately.
- Keep the separate turn for a warm edit that takes seconds. It should not wait behind a long build. A measurement that
  needs silence takes the quick lock too, after it has its heavy turn. A cold edit is a build, not a quick command.
- Sharing is explicit. Keep the same lock as older checkouts, which always take it for themselves. Holding it for a whole
  release script would still make everyone wait. Take it separately for the build and for each group of measurements.
- Only one check at a time writes a given results folder. A second check would otherwise erase the first one's logs.

## See also

- [Issue 88](https://github.com/jaimeferj/stremiowt-rs/issues/88), [running local checks](../TESTS.md#local-checks)
