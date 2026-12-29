# Fast Rust development loop

Batch related edits, then pick **one** command:

- `./check edit` runs the affected unit tests and the integration test programs you edited.
- `./check edit NAME` runs just the tests matching `NAME`.
- `./check edit --check` runs `cargo check` for affected packages instead of building tests.

Avoid unrelated crates, integration test binaries and release builds. Use stand-ins for services and hardware,
never the real Stremio, Internet, camera or microphone. Never skip or weaken a test to save time.

Run `./check commit` before each commit. When the change is ready, run `./check pr` before review or a pull request:
the quick loop alone misses rooms and privacy checks. See [how we test](TESTS.md#while-you-work).

## Reuse builds

- Keep one incremental `target` per checkout. Share the compiler cache, not the build folder. Stick to the normal debug level and toolchain.
- For a one-off review with Cargo, use `CARGO_INCREMENTAL=0` and a fresh temporary `--target-dir`. Discard only that folder when done.
  Don't set `CARGO_TARGET_DIR` for `./check`.
- Avoid `cargo clean` unless strictly necessary. Never clean another checkout without its owner confirming there are no queued builds,
  mounted programs or test evidence inside.
