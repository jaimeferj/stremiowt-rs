# How we test

[The decision](adr/real-stremio-only-for-a-release.md) says why. In short: most tests are small, whole rooms run on a made-up
clock, one smoke test runs the whole program, and the real Stremio is only tested for a release. Integration tests
[don't hold up a pull request](adr/integration-tests-for-a-release.md), and what runs the original's code
[runs only when somebody asks](adr/original-only-when-asked.md).

```
./check edit NAME while you work: only the tests matching NAME, in any crate
./check edit      unit tests and the test programs you edited
./check edit --check  compile only, no linking or tests
./check ui        after changing how our panel looks: Stremio's real page, and a picture of each state in target/ui/
./check ui --looks   the same in all five looks; UI_SIZE=420x640 for a small window
./check commit    before a commit or review: formatting, clippy and tests of the changed crates
./check           everything that needs neither Windows nor the original
./check pr        GitHub runs the full check when the pull request is ready
./check plan      what `./check pr` would add for this change, and why
./check part X    one part of `./check pr`, as GitHub runs it; `./check parts` lists those of this change
./check release   everything for a release, and what became of each: see "For a release"
```

[Run `./check commit` before a commit and before review](adr/stand-ins-while-editing.md). One pass covers both if nothing changed.
[A draft has no checks](adr/checks-wait-until-ready.md). Push once after approval, when no other commit is planned.
[GitHub runs `./check pr`](adr/start-the-longest-checks-first.md) on the ready pull request and again on `main` after each push,
each part on a computer of its own. A passing `edit` does not mean the rooms or the privacy checks pass.

Run `./check pr` locally only if you want an early answer on changes affecting rooms or Windows.
To repeat a failed part, run `./check part NAME`. On GitHub, its step "All that the failed stage said" has the full log. When it was a room, the run also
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
| Several edits, then one expensive command | Finish what belongs together in all files, then `./check edit NAME` for the relevant tests |
| Stand-ins for services and hardware | [Which test goes where](#where-a-new-test-goes): a local server, a page in Node, a made-up clock, generated sound and pictures |
| Everything once it is ready | `./check commit` before a commit or review, then GitHub runs `./check pr` on the ready pull request |
| No test skipped or made weaker to be faster | `./check edit` says what it left out. A test that is slow gets quicker by what it waits for, not by what it looks at |

`edit` looks at staged, unstaged and new files. On a clean checkout it looks at the branch since it split from `origin/main`, as `commit` always does.
For a change to the workspace manifest, lock file, Cargo configuration or toolchain, `commit` runs the whole workspace's tests and doc tests once.
The test command runs offline inside [the sandbox](adr/tests-in-a-sandbox.md); the dependencies must already be on disk. A new checkout or a
change of dependencies takes a heavy turn. Warm edits run beside heavy jobs, one at a time.

If your `sccache` wrapper refuses `CARGO_INCREMENTAL=1`, set `SCCACHE_ALLOW_INCREMENTAL=1` for the command.
That lets Cargo keep the incremental builds in this checkout and the wrapper cache non-incremental dependencies.

For example, after changing `wt-session/src/chat.rs`, run `./check edit` for the library tests. To exercise the whole session too, use
`./check edit what_we_say_reaches_the_room` while working. `./check commit` runs all the session tests, including the ones you did not name.
`wt-ports` has no unit tests, so an edit there gets a compiler check. `wt-protocol` keeps its tests in `tests/`, so it runs those instead.

Two test targets start examples. `edit` and `commit` build `without-stremio` for `wt-app`'s `program` tests and `fake-cloudflared` for
`wt-invite`'s library tests. A plain `cargo test --test` or `cargo test --lib` can run an old copy or find none at all.

Both `edit` and `commit` also check four inputs from outside a test's own crate. Changing `docs/adr/` runs
the index test even alongside code changes. The desktop entry in `wt-app` also runs `wt-install`'s `home` tests, the
invite stand-in runs `wt-app`'s `app` tests, and `modes-nobody.tsv` runs `wt-bench`'s tests.

## What runs when

Here, "always" means in the full check, not after each edit.

| | What | When |
|---|---|---|
| 1 | One rule of one crate, with `tokio::time::pause` where it waits | always |
| 2 | Our page script in Node, with a stand-in player | always |
| 3 | `evening`, the smoke test: two people with the whole program spend an evening together, each with a stand-in for Stremio | always |
| 4 | `rooms` and `polling`: the scenarios with only our program, with and without WebSocket, on a made-up clock | always |
| 5 | `recorded`: the same rooms on real threads, recorded by `strace`: nobody reaches outside | the app is made of what changed |
| 6 | `windows`: clippy for Windows, and the tests of the crates that changed, under Wine | any crate, `windows/` or `.cargo/` changed |
| 7 | `call`: clippy and the tests of the voice program, which is apart from the workspace. It needs [ALSA's headers](CALLS.md#building-it) | `wt-call` or `wt-direct` changed |
| 8 | `./check windows`: the whole workspace under Wine, and who our program contacts | for a release, when somebody asks, or when one of the few files in the workflow [Integration](../.github/workflows/integration.yml) changed |
| 9 | `interop/stand-in.sh`: the whole program with a stand-in for Stremio, [whose page is in a real browser](adr/stand-in-for-stremio.md): places, sizes, a real mouse, real keys, a page loaded again in the middle of a room, and a subtitle that goes from one person to the other | for a release, when somebody asks, or when our page or one of the few files in [its workflow](../.github/workflows/stand-in.yml) changed |
| 10 | `./check ui`: [our panel in Stremio's real page](adr/real-page-for-the-look.md), in Chromium and WebKitGTK, without Stremio: each control can be seen, is not cut off and answers a real mouse. Two minutes, half of that for one browser | by hand after changing how something looks, for a release, or when our page or the test changed ([its workflow](../.github/workflows/ui.yml)) |
| 11 | `python3 interop/calls/run.py`: [local two-person calls](../interop/calls/README.md) with synthetic sound and pictures, [timed separately](adr/measure-calls-once.md) | for a release, or when somebody asks |
| 12 | Everything with the real Stremio | for a release, or when somebody asks |
| 13 | `original`: the scenarios with the original's code, and its relay | only when somebody asks |
| 14 | `beside`: both programs installed on one computer | only when somebody asks |

For 5 to 7, `check` has the exact list of folders. What it does not know, such as `Cargo.lock`, runs 5 and 6. To run one of them
anyway, name it: `./check recorded`. Changes to `check`, its workflow or its setup script also select the calls.
Number 7 does not wait for the pull request: `./check` runs it too when its sources change.

[What we cost the computer](PERFORMANCE.md) is measured only when somebody asks.

### For a release

```
./check release                     # all of it, in order
./check release list                # only says what there is, what each needs, and what it leaves out
./check release calls 'real-*'      # only these
```

It runs numbers 1 to 12, on a computer of ours, whatever changed. It goes on after a failure and ends with a line for each: passed, failed or
skipped, and why. Only if all passed does it end with 0; with 1 something failed, and with 2 something was skipped. Run it again after you
installed what was missing: what passed for the same commit doesn't run again. Everything it says is in `target/check-release/`.

It doesn't open Stremio on your desktop. The real one runs in the sandbox of `interop/native/run.sh`, which is checked each time before
something starts in it, and in a container for Windows. What each script shows is in [STREMIO.md](STREMIO.md), [INTEROP.md](INTEROP.md#the-whole-program) and [WINDOWS.md](WINDOWS.md).
What is left for a person is in [issue 39](https://github.com/jaimeferj/stremiowt-rs/issues/39).

On GitHub, the tag of a release starts Integration, which has number 8, the stand-in for Stremio, number 9, and the look of the panel, number 10. To start them by hand:
`gh workflow run integration.yml --ref BRANCH`, and the same with `stand-in.yml` or `ui.yml`. No pull request waits for them, so look at them before you merge if they
run in yours.

### With the original's code

No change starts 13 and 14, and a release doesn't either. Run them when the user says so, or when you have a good reason: you changed what
goes over the wire, who sends what when, or what an installation writes. `./check commit` and `./check plan` print a line when a file that
you changed may be such a reason. Say in the pull request whether you ran them.

```
./check original                    # its relay, and the rooms where somebody has it
./check beside                      # both programs installed on one computer
./check windows original beside     # number 8 and both of the above, also with its Windows program
gh workflow run original.yml --ref BRANCH -f what=original      # on GitHub: also beside, windows-original or windows-beside
```

## What decides the time on GitHub

All the parts start at once, so the longest one decides how long it takes. To keep it that way:

- **A test that waits is cheap, one that computes is not.** `interop/tests.sh` runs eight test programs at a time. `program`, `network` and
  `wt_stremio` start first, then the biggest remaining programs. Each runs up to 16 tests, except `wt_stremio`: eight are enough when
  each needs a browser made with Node. The test waits for the page to answer, not just for its port file to appear.
- **Starting a program is not free.** Some computers look at all of it each time, which takes up to a second. A test that can use what already runs
  is better than one that starts something of its own.
- **The longest scenarios start first.** `LONG` in `wt-interop/src/scenarios/mod.rs` has their names. Give out places in that order,
  before starting the tasks. `polling` (`rp`) runs with `evening` and not with `rooms`.
- **Setup and cache restore overlap.** Once the libraries are back, Rust can start building
  while the tools are still being installed. No test starts until setup succeeds. The normal commands in `./check` still check that
  each build is up to date. `evening` builds the app and `wt-interop`, so it saves the libraries
  for `rooms` too. The Linux camera tests use the same `call-part` cache as the Linux call tests, including the same Rust environment
  for the cache key. The codec check runs after restore but before building. The two Wine jobs keep different builds: Clippy's
  metadata is not the compiled code that the tests of the changed crates need.
- **`part_of` in `check` says what goes together.** A new stage goes where there is time left. A new part also goes in
  `.github/workflows/check.yml`; the run fails if it is not there. GitHub lends us 20 computers at a time for everything, so
  many small parts make others wait.

## Where a new test goes

As far up in the table as it can fail. A fault that was found lower down leaves a test further up behind; otherwise it is only
looked for again when the dear one runs, and for the real Stremio that is the next release.

- What one crate decides by itself: a small test there.
- What people see of each other: a scenario in `wt-interop`. It can then also run with the original.
- That the parts of the program fit together, from its command line to its end: `interop/evening.sh`, seven seconds by itself. It stays one
  story; what can go wrong inside it belongs in a test above.
- Where something of ours is in Stremio's page, what it covers, what a real mouse or key does to it, or a page that is really loaded again: `interop/stand-in/`.
- How something of ours looks in Stremio's page, whose own style applies to it too: a state in `interop/ui/states.mjs`. All its controls are then tested. What the page script says and
  answers belongs in the page in Node, which runs always.
- What the player does by itself: `interop/native/`, and a stand-in that does the same for the tests above it.

Test a rule about time, a connection, a camera or a player with a stand-in on a made-up clock. If a failure is rare, make the stand-in
cause it every time. Save extra real-time trials (calls between programs, repeated Wine runs or every pair of versions) for one pass
after approval or for a release. A test waits for something to happen, never for a time that a busy computer can miss. A limit is only
there for a test that fails, so make it long.

## Local checks

`./check` [shares the computer between checkouts](adr/two-local-builds.md). Formatting, `plan` and `parts` do not queue.
Only one check can write each results folder (`target/check/`, or `target/check-edit/`, `-commit/` and `-release/`) in a checkout.
A second writer stops before it can erase the first one's logs.

- **Two at a time:** cold edits, ordinary crate tests in `./check commit`, workspace lint and compilation,
  and lint and compilation for calls. Each shared turn gets at most two Cargo workers and two Rust test threads by default.
  `interop/tests.sh` spends that test budget on up to two programs, one thread each. A limit of one stays one.
- **One heavy job at a time:** calls, rooms, performance measurements and the workspace test runner that starts eight programs at once.
  Windows checks also run alone because all checkouts use the same Docker image tag.
  In a full check, the workspace tests run beside our rooms in one exclusive turn. The recorded and original rooms and `beside`
  share another exclusive turn. Once an exclusive turn is next, new builds wait even if one build place is free.
  For `wt-session`, `wt-app` and `wt-stremio`, `./check commit` shares each build, then gives the full suite its own
  turn. Limiting `wt-session` and `wt-app` to two test threads tripled the wait. The `wt-stremio` tests run in one
  program, which gets eight threads in its own turn instead of one in a shared turn.
- **One quick command alongside heavy work:** a warm `./check edit` uses `interop/slot.sh --beside` for checks that take
  seconds. To exclude even those, a measurement takes `/tmp/stremiowt-rs-beside` after it gets its heavy turn, never before.

`./check release` queues each of its steps, so start it outside the queue. In a script of your own too, **queue the steps, not the script**. For example:

```sh
interop/slot.sh --shared cargo build --release --package wt-app
interop/slot.sh interop/rooms.sh cs,rs
interop/slot.sh flock /tmp/stremiowt-rs-beside ./measure-calls target/release/stremiowt-rs
```

Here `./measure-calls` stands for your measurement command. Omit the `flock` if it already takes the quick lock.
`interop/performance.sh target/release/stremiowt-rs` already takes both locks and reuses the built program.
Use `--shared` only for an ordinary build, lint or crate test that respects the worker limits. Leave it out for each group of
measurements, including call tests, or if unsure. All three modes run at low priority. Older checkouts still get the same heavy lock
exclusively. A nested command uses its current turn: it cannot turn a shared build into an exclusive measurement. Finish the
build first. Don't start an older queue helper inside a shared turn: it cannot recognize that turn.

`./check commit` runs `interop/test-slot.sh` when the queue or its test changes, and `interop/test-release.sh` when `check` or the release does.
Both use stand-ins in a temporary directory, without joining the laptop's queue.
