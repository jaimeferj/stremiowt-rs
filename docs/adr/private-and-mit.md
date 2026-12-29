# The repository is private, the code is MIT, and GPL code stays apart

- **Status:** replaced by [The repository is public, the code is MIT, and GPL code stays apart](public-repository.md)
- **Date:** 2026-12-28
- **Decided by:** agent
- **Built:** yes

## What the agent chose

- **Private repository.** The user asked for the project on GitHub without saying who may see it. The agent made it private, as most of the user's are.
- **MIT**, the licence of the original. Much of our code is ported from it, which its licence allows as long as its notice stays: see [NOTICE](../../NOTICE).
- **Code from Stremio's Linux app goes in a crate of its own**, and no other crate may depend on it. That app is GPL-3.0-only, and mixing it in would put the whole program under the GPL. There is no such code today.
- **The original's source is downloaded for the tests, never committed.**

## See also

- [The rules for the code](../VERTICALS.md)
