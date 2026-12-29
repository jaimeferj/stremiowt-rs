# Share the laptop between two checkouts

[Issue 88](https://github.com/jaimeferj/stremiowt-rs/issues/88) changes [local scheduling](../../adr/two-local-builds.md), not which tests run.

- Two ordinary builds or crate checks can overlap. A third waits. Together they get at most the usual four Cargo workers
  and four Rust test threads by default. Keep the low priority and respect smaller limits.
- Formatting and planning do not queue. Keep a separate turn for short warm edits. Measurements can block those too by
  taking the quick lock after the heavy one. Keep call measurements, room groups and unknown commands exclusive of builds,
  including those started by an older checkout. A waiting exclusive command must get its turn before later ordinary builds.
- A failed or cancelled command must not strand the queue. Nested commands may reuse their turn but cannot upgrade
  a shared turn to an exclusive one.
- Allow only one writer per results folder in a checkout. Leave GitHub's choice of checks and release criteria unchanged.
