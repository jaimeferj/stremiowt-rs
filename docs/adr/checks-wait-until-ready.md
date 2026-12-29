# GitHub's checks wait until a pull request is ready

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes

This adds to [the order of the checks](start-the-longest-checks-first.md): what runs stays the same.

## What the user decided

When they run:

> github checks should be made only when the pr is ready.

They saw checks and builds for commits that were going to change again.

## What the agent chose

- A draft gets no checks, no Windows calls and no trial of the downloads. **Ready for review** starts them, and so does
  each later push. Pushes to `main` and tags are as before.
- A pull request is ready when its tests have passed on the author's computer, its review is over and no other commit is planned.
- If one that is ready needs more work, make it a draft again before pushing. Test the repair, push once, and mark it as ready.

A push to a branch without a pull request never ran anything.

## See also

- [How we test](../TESTS.md)
