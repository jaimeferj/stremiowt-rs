# GitHub runs the checks for each pull request and each push to main

- **Status:** replaced by [The checks for a pull request run side by side on several of GitHub's computers, and end in about four minutes](checks-side-by-side.md)
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, in the Check workflow

## What the user asked

> beware that the cpu usage in the machine is crazy as of now. do we need real movie playback? if so, use low bitrates.

> It sounds good, only run all e2e tests on releases as of now

## What the agent chose

The repository is now public. GitHub's standard Linux computers no longer cost us minutes from the account. Let them do the builds
and run the rooms. On the computer somebody is using, `./check edit` checks just the crates they are working on.

- Run the same `./check pr` on the proposed merge and on `main` after the push. On `main`, compare with the commit before the push,
  or it would look as if nothing had changed. A new push to a pull request cancels the previous run.
- Keep one list of what needs testing, in `check`. This does not move the tests with the real Stremio out of the release checks.
- Code from outside the project runs here too. Give the job read access only and no secrets. Cache downloaded crates, not built
  programs or libraries. In particular, building a video codec for a test does not mean we can distribute it.

## See also

- [How we test](../TESTS.md), [what runs only for a release](real-stremio-only-for-a-release.md), [network limits](network-limits.md)
