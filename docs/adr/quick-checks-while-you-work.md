# While you work, only what you changed is compiled and tested, and everything runs once it is ready

- **Status:** replaced by [Aim for a tenfold shorter wait from an edit to a test result](ten-times-faster-edits.md)
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** partly, on the development branch

## What the user asked

> Create a new thread to optimize the dev cycle in this project:
>
> ## Fast Rust development loop
>
> - Prefer incremental builds and preserve the target directory.
> - Use cargo check scoped to affected packages for fast validation.
> - Run only relevant unit tests during development.
> - Avoid compiling unrelated packages and integration test binaries.
> - Never run cargo clean unless strictly necessary.
> - Avoid release builds during development.
> - Batch related edits before running expensive commands.
> - Use mocks for external services and hardware.
> - Run full validation once the implementation is complete.
> - Never skip or weaken tests merely to speed up execution.

## What the agent chose

These are decisions of agents: how to make the ten rules above easy to follow. Three steps, each with one command:

| When | Command | What it looks at |
| --- | --- | --- |
| after some edits | `./check edit` | does it compile, also in the crates that use yours, and the quick tests of the crates you changed |
| before a commit or review | `./check commit` | clippy and every test of the crates you changed: what `./check edit` did until now |
| it is ready | [GitHub runs `./check pr`](stand-ins-while-editing.md) | the full check on the ready pull request |

- **`./check edit` says what it left out**, and that `./check commit` runs it. A test is left out because it is slow, never because it
  sometimes fails: such a test gets repaired. `./check edit NAME` runs only the tests with that name, in whatever crate they are.
- **The quick tests of a crate** are all it has, except the few programs in `tests/` that need many seconds: `interop/edit.sh` has the list. If you
  changed one of those, it runs too.
- **What passed does not run again** while neither the test program nor a file that it could read has changed. A branch often changes several
  crates, and the last edit only one of them.
- **The voice program is compiled in the loop as well.** Until now only `./check` looked at it.
- **`./check edit` does not wait for the heavy jobs of others**: `interop/slot.sh --beside`. It has a queue and a lock of its own, so one runs at a
  time, with little of the processor. A heavy command inside it is refused, because the two could wait for each other. A job that measures how fast
  we are takes both: first its heavy turn, then the lock of the quick ones, always in that order.
- **To try something in the real program**, build it optimized but not as a whole, with
  [the two variables we already had](../PERFORMANCE.md#to-build-faster-while-you-try-things). The voice program too.

### Where the rules and our habits don't fit

- **The first build waits.** The loop should be quick, but the libraries of a new checkout, or of a new lock file, take minutes of the whole processor,
  and this is somebody's computer. So that one build waits for its turn like anything heavy, and the ones after it don't.
- **A checkout for each branch** means a `target` folder for each. We keep them, as the rules say, and that takes many gigabytes. Nobody cleans the
  folder of others. That a branch is merged doesn't prove that its folder is finished: another branch may build there. Look at the newest file in it,
  and ask.
- **What is measured or published is still a release build.** The rule is about development: `docs/PERFORMANCE.md` and the downloads need the real thing.
- **Clippy no longer runs after each edit.** It is not a test and it still runs before each commit, so nothing gets weaker.

## Set aside

- **One `target` folder for every checkout.** Two checkouts then get each other's programs, because cargo only compares the age of files, and they wait
  for each other. `./check` refuses to run with `CARGO_TARGET_DIR`. It can't see that another checkout builds into this one's folder with
  `--target-dir`: what it says is then worth nothing.
- **A faster linker.** Rust already links with LLD on Linux.
- **The same library features for every selection of crates** (`cargo hakari`, or cargo's own setting, which is not stable). Every crate would then
  need every library, and the small ones are quick because they don't.

- **A build profile of its own for trying things.** The two variables do the same, and with them the scripts and the place of the programs stay as they
  are.

## See also

- [How we test](../TESTS.md), [the released program is optimized as a whole](optimized-as-a-whole.md),
  [most tests are small](real-stremio-only-for-a-release.md), [the checks run side by side](checks-side-by-side.md)
