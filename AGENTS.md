# For agents

- [docs/VERTICALS.md](docs/VERTICALS.md) has the rules for the code and for working in parallel.
- [docs/adr](docs/adr/README.md) has the decisions. Its index says what holds today: read it before you design something.
- Follow [the Rust development loop](docs/DEV-LOOP.md): `./check edit NAME` while working, `./check commit` before a commit or review.
- A feature gets a decision record before it is built, on its own branch.
- Always say who decided. It is the user's decision only if you can quote the user; if not, write "agent".
- A decision that changes gets a new record, and the old one is marked as replaced.
