# How we test

[The decision](adr/real-stremio-only-for-a-release.md) says why. In short: most tests are small, whole rooms run on a made-up
clock, one smoke test runs the whole program, and the real Stremio is only tested for a release.

```
./check edit      while you work: the crates you changed
./check           everything that needs neither Windows nor the original
./check pr        also what the change can break there: GitHub runs this one
./check plan      what `./check pr` would add for this change, and why
./check part X    one part of `./check pr`, as GitHub runs it; `./check parts` lists those of this change
```

[GitHub runs `./check pr`](adr/start-the-longest-checks-first.md) on the proposed merge for each pull request and again on `main` after each push,
each part on a computer of its own. [A draft has no checks](adr/checks-wait-until-ready.md): mark it as ready, or push to one that is, only when
no other commit is planned. Run `./check edit` locally while you work, and the other checks before you push. If a part fails on GitHub, its step
"All that the failed stage said" has the full log. When it was a room, the run also keeps what each person in it saw and did, as `failed-rooms-…`.

On your computer it goes from cheap to dear, and what mostly waits runs side by side. It stops after the first failure. What passed is not run again
for the same commit, so `./check pr` after `./check` only runs what is new. Everything the tests said is in `target/check/`.

## What runs when

| | What | When |
|---|---|---|
| 1 | One rule of one crate, with `tokio::time::pause` where it waits | always |
| 2 | Our page script in Node, with a stand-in player | always |
| 3 | `evening`, the smoke test: two people with the whole program spend an evening together, each with a stand-in for Stremio | always |
| 4 | `rooms` and `polling`: the scenarios with only our program, with and without WebSocket, on a made-up clock | always |
| 5 | `recorded`: the same rooms on real threads, recorded by `strace`: nobody reaches outside | the app is made of what changed |
| 6 | `beside`: both programs installed on one computer | `wt-install`, `installing.rs` or `interop/side-by-side` changed |
| 7 | `windows`: clippy for Windows, and the tests of the crates that changed, under Wine | any crate, `windows/` or `.cargo/` changed |
| 8 | `original`: the scenarios with the original's code, and its relay | what goes between people changed, or `interop/` |
| 9 | `call`: clippy and the tests of the voice program, which is apart from the workspace. It needs [ALSA's headers](CALLS.md#building-it) | `wt-call` or `wt-direct` changed |
| 10 | `./check windows`: the whole workspace under Wine, who our program contacts, and the original's Windows program both in a room with ours and installed beside it | for a release, or when somebody asks |
| 11 | Everything with the real Stremio, and [what we cost the computer](PERFORMANCE.md) | for a release, or when somebody asks |
| 12 | `python3 interop/calls/run.py`: [local two-person calls](../interop/calls/README.md) with synthetic sound and pictures, [timed separately](adr/measure-calls-once.md) | for a release, or when somebody asks |

For 5 to 9, `check` has the exact list of folders. What it does not know, such as `Cargo.lock`, runs 5, 7 and 8. To run one of them
anyway, name it: `./check original`. Changes to `check`, its workflow or its setup script also select the calls and the two installations.
Number 9 does not wait for the pull request: `./check` runs it too when its sources change.

## What decides the time on GitHub

All the parts start at once, so the longest one decides how long it takes. To keep it that way:

- **A test that waits is cheap, one that computes is not.** `interop/tests.sh` runs eight test programs at a time. `program`, `network` and
  `wt_stremio` start first, then the biggest remaining programs. Each runs up to 16 tests, except `wt_stremio`: eight are enough when
  each needs a browser made with Node. The test waits for the page to answer, not just for its port file to appear.
- **Starting a program is not free.** Some computers look at all of it each time, which takes up to a second. A test that can use what already runs
  is better than one that starts something of its own.
- **The longest scenarios start first.** `LONG` in `wt-interop/src/scenarios/mod.rs` has their names. Give out places in that order,
  before starting the tasks. The `rooms` job plays `rs` first: its log says which scenarios need a third person in `original-rooms`.
  GitHub plays up to 40 mixed rooms at once, a local run 16. `polling` (`rp`) runs with `evening` instead. When needed, `beside` runs
  alongside them and the relay comparison runs on its own.
- **Setup and cache restore overlap.** The original can build while the libraries arrive. Once they are back, Rust can start building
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
- What people see of each other: a scenario in `wt-interop`. It then also runs with the original.
- That the parts of the program fit together, from its command line to its end: `interop/evening.sh`, seven seconds by itself. It stays one
  story; what can go wrong inside it belongs in a test above.
- What the player does by itself: `interop/native/`, and a stand-in that does the same for the tests above it.

A test waits for something to happen, never for a time that a busy computer can miss. A limit is only there for a test that fails, so make it long.

## One heavy job at a time

The computer that runs the tests is somebody's own. `interop/slot.sh <command>` waits until nothing else heavy runs, for every checkout,
and gives the command little of the processor while others want it too. `./check` does this by itself: one turn for what every commit goes
through, one for `recorded`, `beside` and `original` together, and one for each of the others, so that somebody else gets theirs in between. Start anything heavier than the tests of one crate through it: `interop/slot.sh interop/rooms.sh cs,rs`.
