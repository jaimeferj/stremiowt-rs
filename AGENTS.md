# For agents

- [docs/VERTICALS.md](docs/VERTICALS.md) has the rules for the code and for working in parallel.
- [docs/adr](docs/adr/README.md) has the decisions. Its index says what holds today: read it before you design something.
- [docs/TESTS.md](docs/TESTS.md#while-you-work) has the quick loop: the user's rules, and a command for each. In short:
  - After a batch of edits: `./check edit` for unit tests and the test programs you edited. `./check edit NAME` for a specific test.
    For a compiler answer only: `./check edit --check`. Don't build or test the whole workspace while you work, and no release build.
  - `./check commit` before a commit. Run `./check pr` before review or a pull request: `edit` alone misses rooms and privacy checks.
  - Keep `target`, so that builds stay incremental. No `cargo clean`, and never in somebody else's checkout.
  - Stand-ins for services and hardware: no real Stremio, camera, microphone or Internet while you work.
  - Never skip or weaken a test to be faster.
- A feature gets a decision record before it is built, on its own branch.
- Always say who decided. It is the user's decision only if you can quote the user; if not, write "agent".
- A decision that changes gets a new record, and the old one is marked as replaced.
