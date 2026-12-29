# Aim for a tenfold shorter wait from an edit to a test result

- **Status:** replaced by [Use stand-ins while editing and run the full check on the ready pull request](stand-ins-while-editing.md)
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** partly, the tenfold goal was met for one of three measured crates

## What the user asked

> We should aim to reduce the loop time to test 10x

The [ten rules for Rust development](quick-checks-while-you-work.md#what-the-user-asked) still apply.

## What the agent chose

Time a real change inside a function in a warm checkout, from starting `./check edit` to seeing the tests pass.
Compare with the same command on `main` for the same kind of change. Tenfold means at most one tenth of the old time.
Report each crate separately, along with which tests ran. Neither an unchanged rerun nor a compile without tests counts.
Keep the first build and time waiting for the computer separate.

The [first design](quick-checks-while-you-work.md) checked every target in the workspace, built the tests, then asked Cargo
again to run them. It even did that for one small library. Instead:

- `./check edit` runs the unit tests of the crates being edited, and the integration tests being edited. Cargo builds and
  runs a target in one go. It decides when to rebuild; we don't guess that a test would still pass from file dates.
- `./check edit NAME` runs matching tests. When only a compiler answer is needed, `./check edit --check` uses `cargo check`
  for the affected packages instead of linking a test program. A compile-only result is not a test result.
- Formatting, clippy, all the other test programs of the changed crates and their doc tests belong to `./check commit`.
  [GitHub runs `./check pr` on the ready pull request](stand-ins-while-editing.md). The quick loop alone cannot catch a broken room or an address
  picked up by the privacy tests in another crate. No test or assertion changes for this target.

Four files or sets of files also select tests outside their own crate. This is an agent decision. Check the decision index
even when Rust changed with it. For the desktop entry, the invite stand-in and the recorded roulette draw, select the
test that includes that file from another crate, not all the tests of the other crate. A named run still runs only the
requested tests.

Keep the separate turns for heavy and quick jobs, one incremental build folder per checkout, and stand-ins for hardware
and services. A cold build takes a heavy turn. A warm edit need not wait for somebody else's full check.

## What we measured

Median seconds from a warm edit to passing tests on Fedora 44, compared with `./check edit` at `b8c7ace`.
Only `wt-session` met the tenfold goal. These are **not** times for the same suite: the old command also ran
formatting, clippy and the whole package's tests. The new one ran its library unit tests for these edits.

| Crate and function edited | Before | After | Speedup | Passing tests before → after | `--check` only |
| --- | ---: | ---: | ---: | ---: | ---: |
| `wt-i18n` `rows` | 2.048 s | 0.432 s | 4.74× | 13 → 6 | 0.319 s |
| `wt-session` `apply_shortcuts` | 29.496 s | 1.248 s | 23.63× | 156 → 16 | 0.511 s |
| `wt-app` `is_link` | 18.128 s | 4.019 s | 4.51× | 133 → 51 | 0.795 s |

Both commands used the same checkout and Rust sources, Rust 1.99.1, four build jobs and four test threads,
`CARGO_INCREMENTAL=1`, `CARGO_PROFILE_DEV_DEBUG=0` and `CARGO_PROFILE_TEST_DEBUG=0`. After a warm-up of each,
the order was new, old, old, new, new, old. Each run inserted `let _ = std::hint::black_box(Nu64);` with a different
number inside the function, then removed it. All 18 timed test runs recompiled the crate and passed. The separate
compile-only timings are medians of three edits and do not count towards the goal. Waiting for the queue is excluded.

In the middle `wt-app` run by time, Cargo took 1.77 s to build, including linking, the tests took 2.03 s and the
rest took about 0.22 s. For a change to the command parser, try `./check edit reads_every_command` first. Even
without the other tests, the build and overhead alone exceed the 1.813 s target. We did not time that named run.

There was not enough space to measure `wt-call` or the extra cost of `wt-privacy`'s source scans while keeping
10 GB free. The call build also lacked ALSA headers. The old command did not test `wt-call`, so it has no baseline.
The privacy scans still run in `./check pr`: building their test crate currently pulls in the app even for a small edit.

## See also

- [How to check a change](../TESTS.md#while-you-work)
