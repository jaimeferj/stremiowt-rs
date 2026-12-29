# Share local checks

[Issue 88](https://github.com/jaimeferj/stremiowt-rs/issues/88) covers the [spec](spec.md) and
[decision](../../adr/two-local-builds.md).

1. Add two permits for builds behind the existing lock and queue. Keep unmarked commands exclusive.
2. Select shared turns for ordinary checks and separate compilation from the room runs. Document the split for custom scripts.
3. Use an isolated queue to prove overlap, limits, order, compatibility and cleanup. Run `./check edit` and `./check commit`.
   Include the queue test in `./check commit` when the queue or its test changes.
