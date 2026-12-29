# How we test

[The decision](adr/real-stremio-only-for-a-release.md) says why. In short: most tests are small, whole rooms run on a made-up
clock, one smoke test runs the whole program, and the real Stremio is only tested for a release.

```
./check edit      while you work: unit tests and the test programs you edited
./check edit NAME only the tests with NAME in their name, in any crate
./check edit --check  compile only, no linking or tests
./check commit    before a commit: clippy, and every test of the crates you changed
./check           it is ready: everything that needs neither Windows nor the original
./check pr        also what the change can break there: GitHub runs this one
./check plan      what `./check pr` would add for this change, and why
./check part X    one part of `./check pr`, as GitHub runs it; `./check parts` lists those of this change
```

[GitHub runs `./check pr`](adr/checks-side-by-side.md) on the proposed merge for each pull request and again on `main` after each push,
each part on a computer of its own. Use `./check edit` while working and `./check commit` before a commit. **Run `./check pr`
before asking for review or opening a pull request.** A passing `edit` does not mean the rooms or the privacy checks pass.
If a part fails on GitHub, its step "All that the failed stage said" has the full log. When it was a room, the run also
keeps what each person in it saw and did, as `failed-rooms-…`.

On your computer it goes from cheap to dear, and what mostly waits runs side by side. It stops after the first failure. What passed is not run again
for the same commit, so `./check pr` after `./check` only runs what is new. Full checks log to `target/check/`. The two shorter commands use
`target/check-edit/` and `target/check-commit/` so they cannot erase those results.

## While you work

[The aim is a tenfold shorter wait](adr/ten-times-faster-edits.md) for a warm edit, not for the first build. Compare the time to passing
tests, not to a compiler answer. [The user's ten rules](adr/quick-checks-while-you-work.md#what-the-user-asked), and what each means here:

| Rule | Here |
|---|---|
| Incremental builds, and `target` stays | Cargo does this by itself. Each checkout builds only into its own `target`: with a shared one you can test somebody else's program without noticing |
| `cargo check` for what is affected | `./check edit --check` instead of a test build, not before it. This includes `wt-call` when you edit it. A workspace manifest or lock change affects the workspace |
| Only the tests that matter | `./check edit`: the affected unit tests. `./check edit NAME` finds matching Rust test functions, even in integration tests, and fails if none ran |
| No unrelated crates or test programs | For a library edit, Cargo builds and runs its unit tests in one invocation. Editing `tests/session/chat.rs` runs the `session` test program, not every program in the workspace |
| No `cargo clean` | An error that looks like an old build is almost always a real one. `cargo clean -p CRATE` is enough if it isn't |
| No release builds | The tests need none. To try the real program: [optimized, but not as a whole](PERFORMANCE.md#to-build-faster-while-you-try-things) |
| Several edits, then one expensive command | Finish what belongs together in all files, and then `./check edit` |
| Stand-ins for services and hardware | [Which test goes where](#where-a-new-test-goes): a local server, a page in Node, a made-up clock, generated sound and pictures |
| Everything once it is ready | `./check commit` before each commit, then `./check pr` before review or a pull request |
| No test skipped or made weaker to be faster | `./check edit` says what it left out. A test that is slow gets quicker by what it waits for, not by what it looks at |

`edit` looks at staged, unstaged and new files. On a clean checkout it looks at the branch since it split from `origin/main`, as `commit` always does.
The test command runs offline inside [the sandbox](adr/tests-in-a-sandbox.md); the dependencies must already be on disk. A new checkout or a
change of dependencies takes a heavy turn. Warm edits run beside heavy jobs, one at a time.

If your `sccache` wrapper refuses `CARGO_INCREMENTAL=1`, set `SCCACHE_ALLOW_INCREMENTAL=1` for the command.
That lets Cargo keep the incremental builds in this checkout and the wrapper cache non-incremental dependencies.

For example, after changing `wt-session/src/chat.rs`, run `./check edit` for the library tests. To exercise the whole session too, use
`./check edit what_we_say_reaches_the_room` while working. `./check commit` runs all the session tests, including the ones you did not name.
`wt-ports` has no unit tests, so an edit there gets a compiler check. `wt-protocol` keeps its tests in `tests/`, so it runs those instead.

Both `edit` and `commit` also check four inputs from outside a test's own crate. Changing `docs/adr/` runs
the index test even alongside code changes. The desktop entry in `wt-app` also runs `wt-install`'s `home` tests, the
invite stand-in runs `wt-app`'s `app` tests, and `modes-nobody.tsv` runs `wt-bench`'s tests.

## What runs when

| | What | When |
|---|---|---|
| 1 | One rule of one crate, with `tokio::time::pause` where it waits | always |
| 2 | Our page script in Node, with a stand-in player | always |
| 3 | `evening`, the smoke test: two people with the whole program spend an evening together, each with a stand-in for Stremio | always |
| 4 | `rooms`: the scenarios with only our program, on a made-up clock | always |
| 5 | `recorded`: the same rooms on real threads, recorded by `strace`: nobody reaches outside | the app is made of what changed |
| 6 | `beside`: both programs installed on one computer | `wt-install`, `installing.rs` or `interop/side-by-side` changed |
| 7 | `windows`: clippy for Windows, and the tests of the crates that changed, under Wine | any crate, `windows/` or `.cargo/` changed |
| 8 | `original`: the scenarios with the original's code, and its relay | what goes between people changed, or `interop/` |
| 9 | `call`: clippy and the tests of the voice program, which is apart from the workspace. It needs [ALSA's headers](CALLS.md#building-it) | `wt-call` or `wt-direct` changed |
| 10 | `./check windows`: the whole workspace under Wine, who our program contacts, and the original's Windows program both in a room with ours and installed beside it | for a release, or when somebody asks |
| 11 | Everything with the real Stremio, and [what we cost the computer](PERFORMANCE.md) | for a release, or when somebody asks |

For 5 to 9, `check` has the exact list of folders. What it does not know, such as `Cargo.lock`, runs 5, 7 and 8. To run one of them
anyway, name it: `./check original`. Number 9 does not wait for the pull request: `./check` runs it too, because nothing else looks at
the voice program.

## About four minutes on GitHub

All the parts start at once, so the longest one decides how long it takes. To keep it that way:

- **A test that waits is cheap, one that computes is not.** `interop/tests.sh` runs eight test programs at a time, each with up to 16 tests, on
  four processors. So all the waiting together costs as much as the longest wait. Split a test that waits twice for different things.
- **Starting a program is not free.** Some computers look at all of it each time, which takes up to a second. A test that can use what already runs
  is better than one that starts something of its own.
- **The longest scenarios start first.** `LONG` in `wt-interop/src/scenarios/mod.rs` has their names.
- **`part_of` in `check` says what goes together.** A new stage goes where there is time left. A new part also goes in
  `.github/workflows/check.yml`; the run fails if it is not there. GitHub lends us 20 computers at a time for everything, so
  many small parts make others wait.

## Where a new test goes

As far up in the table as it can fail. A fault that was found lower down leaves a test further up behind; otherwise it is only
looked for again when the dear one runs, and for the real Stremio that is the next release.

- What one crate decides by itself: a small test there.
- What people see of each other: a scenario in `wt-interop`. It then also runs with the original.
- That the parts of the program fit together, from its command line to its end: `interop/evening.sh`, seven seconds by itself. It stays one
  story; what can go wrong inside it belongs in a test above.
- What the player does by itself: `interop/native/`, and a stand-in that does the same for the tests above it.

A test waits for something to happen, never for a time that a busy computer can miss. A limit is only there for a test that fails, so make it long.

## One heavy job at a time

The computer that runs the tests is somebody's own. `interop/slot.sh <command>` waits until nothing else heavy runs, for every checkout,
and gives the command little of the processor while others want it too. `./check` does this by itself: one turn for what every commit goes
through, one for `recorded`, `beside` and `original` together, and one for each of the others, so that somebody else gets theirs in between. Start anything heavier than the tests of one crate through it: `interop/slot.sh interop/rooms.sh cs,rs`.

`interop/slot.sh --beside <command>` is for commands of seconds. They don't wait for the heavy ones, only for each other. A warm `./check edit` uses it.
`./check commit` takes a heavy turn. A heavy command can't wait for its turn inside a quick one. One that measures how fast we are takes the lock of the
quick ones too, `/tmp/stremiowt-rs-beside`, after its own turn has come and never before: `interop/performance.sh` shows how.
