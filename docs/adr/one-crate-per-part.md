# Each part is a crate built on its own branch, on the computer that has CPU to spare

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes

## What the user asked

> make them distribute the work based on cpu, and use worktrees to implement different verticals

"Them" are the user's two computers.

## What the agent chose

- **A part is a crate**, with its own branch and worktree. Inside it, whoever builds it decides.
- **What crates share changes only through the lead**: the messages in `wt-protocol`, the traits in `wt-ports`, and public functions that another crate uses.
- **The lead reviews each branch and merges it into `main`.**
- **Before starting a part, look at the load of both computers.** So far most work has gone to the laptop, because the other one was busier and short on disk.

## See also

- [Who builds what, and the rules](../VERTICALS.md)
