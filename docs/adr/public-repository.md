# The repository is public, the code is MIT, and GPL code stays apart

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes

This page replaces [the first one](private-and-mit.md). What changed: everybody can see the repository.

## What the user asked

> Make the repo public so its easy to share the binaries. Upload the current binary assets for linux and windows

On 2026-12-29. How the downloads are made is in [a page of its own](downloads-from-github.md).

## What the agent chose

- **Looked first, then public.** All branches with their whole history, the issues and pull requests with their comments and old versions, and the logs of the automatic runs were searched for secrets, private names, addresses and paths. There were none.
- **From now on, whatever is pushed or written in an issue can be read by everybody.** So no real names, addresses, paths of somebody's computer or room codes, in tests either.
- **MIT**, the licence of the original. Much of our code is ported from it, which its licence allows as long as its notice stays: see [NOTICE](../../NOTICE).
- **Code from Stremio's Linux app goes in a crate of its own**, and no other crate may depend on it. That app is GPL-3.0-only, and mixing it in would put the whole program under the GPL. There is no such code today.
- **The original's source is downloaded for the tests, never committed.**

## See also

- [The rules for the code](../VERTICALS.md)
