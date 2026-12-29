# Observe both ends of a release call together and keep different measurements apart

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, local Linux checks with synthetic speech and pictures

## What the agent chose

Keep the two Linux helpers, the room, the real audio stack with made-up speech, the old versions, the windows and
the stand-in page. Give each independent call a fresh container with only loopback. Keep the heavy turn and take
the beside lock while measuring. Quick jobs must use that lock or stay idle. Unlike the [first split on
GitHub](checks-side-by-side.md), simultaneous rooms on this computer would compete for the same processors
during video encoding and network adaptation.

Start the two private audio systems and displays together. Wait for readiness. Read both screens and the byte
counter over the same intervals. A diagnostic rate must not hold up the next action. Use real time for motion,
frame rate, sustained congestion and stable recovery. A terminal camera stop is a failure, not a reason to spend
another minute waiting or to switch it on by hand. Keep both 190 kbit/s trials with the older receiver by
name for investigating #87. Only the 220 kbit/s call runs on a shaped line by default. These checks are for a
release or an explicit request, not the normal edit or pull request path.

Use the fast, deterministic tests for individual budget and adaptation rules and a demanding picture for encoder
rate control. Still check what crosses the program boundary. A quiet picture alone cannot prove a high bitrate.

## Not built or not tested

This changes neither [camera tuning](camera-tuning.md) nor the queue. It does not replace release tests with
Stremio, real devices, Windows or a film. Five minutes after preparation is a target, not a pass condition.

## See also

- [Issue 91](https://github.com/jaimeferj/stremiowt-rs/issues/91), [how we test](../TESTS.md),
  [case map and measurements](../../interop/calls/README.md)
