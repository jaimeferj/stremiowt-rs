# For agents

- [docs/VERTICALS.md](docs/VERTICALS.md) has the rules for the code and for working in parallel.
- [docs/adr](docs/adr/README.md) has the decisions. Its index says what holds today: read it before you design something.
- Follow [the Rust development loop](docs/DEV-LOOP.md): `./check edit NAME` while working, `./check commit` before a commit or review.
- One issue, one thread, one checkout, one pull request. Never work in the main checkout: several threads share it. Something unrelated gets its own issue.
- No agent leads the others. Issues and pull requests say where things are. Write to another thread only if it has to change something.
- Before a release the user tries the build first. `./check release` comes after that, when they say the computer is free.
- A choice that is hard to undo gets a decision record before it is built, on its own branch. For the rest, the pull request says why. No new records about how we work for now.
- Always say who decided. It is the user's decision only if you can quote the user; if not, write "agent".
- A decision that changes gets a new record, and the old one is marked as replaced.
