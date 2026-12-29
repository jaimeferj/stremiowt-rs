# Local diagnostics for early releases

[Issue #83](https://github.com/jaimeferj/stremiowt-rs/issues/83) covers the [spec](spec.md) and
[decision](../../adr/local-room-logs.md).

1. Rotate at program startup only. Include both files in normal removal and expose their paths locally.
2. Log the build, selected changes in the app's existing view and the reasons a room ends.
3. Check limits, permissions, restart, failure to log, the command and a room with stand-ins. Run the decision index
   test and `./check edit`. Document what to look for on both platforms.
