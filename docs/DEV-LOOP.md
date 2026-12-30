# Fast Rust development loop

Batch related edits, then pick **one** command:

- `./check edit NAME` runs just the tests matching `NAME`.
- `./check edit` runs the affected unit tests and the integration test programs you edited.
- `./check edit --check` runs `cargo check` for affected packages instead of building tests.

Avoid unrelated crates, integration test binaries and release builds. Never skip or weaken a test to save time.
Test a rule about time, a connection, a camera or a player with a stand-in and a made-up clock. Make a rare failure
happen every time instead of repeating the test. No real Stremio, Internet, camera or microphone while developing.
Save real-time trials (two programs calling, repeated Wine runs, all version pairs) for one pass after approval or for a release.

Run `./check commit` before committing and before review. Only a heavy change needs a review: the protocol, staying in step, connections,
calls, installing, privacy, or a large one. Push once, when no other commit is planned; after approval if it had a review.
GitHub runs `./check pr` on the ready pull request. Run it locally only for an early answer on rooms or Windows.
To repeat a failed part, use `./check part NAME`. See [how we test](TESTS.md#while-you-work).

What runs the original's code [runs only if you ask](TESTS.md#with-the-originals-code). When `./check commit` says that your change may be
a reason, decide whether it is.

## Reuse builds

- Keep one incremental `target` per checkout. Share the compiler cache, not the build folder. Stick to the normal debug level and toolchain.
- For a one-off review with Cargo, use `CARGO_INCREMENTAL=0` and a fresh temporary `--target-dir`. Discard only that folder when done.
  Don't set `CARGO_TARGET_DIR` for `./check`.
- Avoid `cargo clean` unless strictly necessary. Never clean another checkout without its owner confirming there are no queued builds,
  mounted programs or test evidence inside.
