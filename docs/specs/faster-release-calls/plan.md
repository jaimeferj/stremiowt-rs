# Local release call work

For the [spec](spec.md), [ticket 01](../../../.scratch/faster-release-calls/issues/01-run.md) (local only) owns
the harness and its verification. The work does not depend on #88 or on a fix to #87.

1. Inventory the original timers, assertions, skipped inputs and first failures.
2. Prepare the room, helpers, codec test and private container inputs separately from measurement.
3. Use event-driven startup, shared observation windows and bounded recovery. Keep rate-sensitive calls exclusive.
4. Run negative checks, the ADR test and the prepared matrix. [Compare like timers and document any gaps](../../../interop/calls/README.md#measurements).
