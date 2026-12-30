# Two people in a call, on Linux

For a release or by request only, not part of the edit or pull request checks. `./check release` runs it with the rest. Run from the checkout.
Use Linux x86-64, Python 3.11+, Docker, `strip`, the [call build prerequisites](../../docs/CALLS.md#building-it)
and the locked Cargo dependencies already downloaded. Build the image once, separately from measurement:

```sh
interop/slot.sh docker build -t wt-call-checks interop/calls
python3 -B interop/calls/test_checks.py
python3 interop/calls/run.py --list
```

Set `CALL_010` and `CALL_020` to the **call helper** from each Linux release, not to the app or the archive.
Set `STREMIOWT_CODEC` to the locally downloaded Cisco `libopenh264-2.7.0-linux64.8.so`.
The runner checks these inputs against [the reference hashes](run.py). Keep them outside the checkout; never
put them in the image. `CALL_IMAGE` can name an equivalent local image. No image is pulled during a run.

Run `python3 interop/calls/run.py` for eleven calls and the two common gates. To investigate one case,
append its name, e.g. `python3 interop/calls/run.py page-new`. The gates still run. The two 190 kbit/s
trials are only by name: `python3 interop/calls/run.py full-old-190-1 full-old-190-2`.

Start outside the quick queue. The runner enters `interop/slot.sh` (`CALL_SLOT` for an equivalent local wrapper),
builds the test room and a development helper, strips debug information and makes the speech once. Unlike the
reference, only for this command Cargo optimizes the video source, conversion, resize and JPEG dependencies.
This keeps preparing a build separate from timing calls. It takes the beside lock for measurement. Only the
shaped calls need `NET_ADMIN`, and only on the container's private loopback. Each call gets fresh processes,
files, PipeWire servers and any X displays it needs. No host devices, personal directories, host networking,
Stremio or films. See [the decision](../../docs/adr/measure-calls-once.md).

**For comparable times, every checkout must cooperate.** The heavy and beside locks exclude only jobs that
take them. In older checkouts `./check edit` for one crate bypasses both. Keep those jobs idle or use a quick
wrapper taking `/tmp/stremiowt-rs-beside` (such as `interop/slot.sh --beside` where supported). During the
optimized runs both locks were held and the local quick wrapper used the beside lock. That does not prove
system-wide exclusion.

Each run prints its own `target/calls-…` directory with local logs and `summary.json`. Times in seconds:
queue, preparation, beside wait, common gates, call wall (including containers), and timers inside each call.
`PHASE` shows the elapsed time and loopback traffic over that action, **not** payload bitrate. Exit 0 means
all selected checks passed, 1 means at least one failed even if later ones passed. A missing input blocks the
run (exit 2). `SKIP` never counts towards `PASS`. `--list` needs no inputs.

## What the old names mean

`new` is this checkout. `main` in the old names is **v0.2.0**, not a moving branch. The first helper also
runs the call relay. Both must report the requested route, hear speech and exit cleanly. The room forwards
`/call/` to the call relay even when the media goes direct.

| Original cases | What must work |
| --- | --- |
| `new-v010-direct`, `new-v010-relay` | Voice with v0.1.0; turning on a local preview still allows both to speak. |
| `new-main-direct`, `new-main-relay` | v0.2.0 sends first. Check movement twice, then all four views. The new sender changes profile without stopping, falls back to H.264, disables reception and restores defaults. |
| `main-new-direct`, `main-new-relay` | Reverse the two roles. Check both cameras, but do not ask v0.2.0 for a setting it never had. |
| `new-new-direct`, `new-new-relay` | The same checks with both ends new. |
| `full-old-190-1`, `full-old-190-2` | Optional, two independent attempts with v0.2.0 receiving. Leave its fixed-rate camera off; only Ana sends video. |
| `new-new-slow` | Both new cameras stay on at 220 kbit/s. As at 190, require a reduction to 144p or 180p, speech both ways, movement and automatic recovery. |
| `page-new` | Acknowledge JPEGs at 160, 640 and 1280 pixels without changing what is sent. Check all five received heights, 10 vs 15 fps, two video rates, pause at width zero, change a setting while paused and see it on resume. |
| `page-v020` | See the old picture at its full 640 × 360. Check the old receiver's window through 144p, 360p and 240p. Both page cases switch reception off and on, keep the preview and recheck speech. |
| `full-old-160`, `full-new-160`, `full-new-130` | **SKIP**. The old launcher returned zero before starting a room. No claim about these lines. |

For fast low-bandwidth work, `crates/wt-call/src/line.rs` sends the same traffic over a simulated line with a
simulated clock, in the ordinary tests. Since #87 the camera [waits](../../docs/adr/camera-waits-for-the-connection.md)
on a full line instead of stopping. The measurements below are from before that.

## What has to take real time

- The calls with two cameras cover changes to manual settings. A shaped call starts directly in the corresponding
  default state instead of repeating those changes. The speakers alternate every five seconds there, with
  half a second of overlap. Other calls use shorter, two-second turns to exercise both directions sooner.
- Only v0.2.0 has windows. Read them from the Xvfb framebuffers directly. Each 160 × 90 grayscale sample must have
  contrast (standard deviation above 5) and change over one second (mean absolute difference above 0.2). `new` makes
  JPEGs for Stremio's page: two different ones within a second count as movement. Page checks count **different**
  pictures in the same interval on both ends, three seconds for dimensions, six for each frame rate and
  eight for each traffic comparison.
- On the new page the sender uses a moving gradient instead of a bouncing square. Give the receiver enough
  download budget but keep its return camera at 240p. Go from 144p to 480p, then work downward rather than
  pay the receiver's eight-second upgrade hold at every step. Check 240p during the fps comparison. Use
  360p for the traffic test: more detail than 240p, and neither manual setting equals its default of 225.
  The page must still get moving 320-wide images at both rate settings. Require the total traffic to rise by
  more than 150 kbit/s: the encoder test's lower gap is about 187 (80% of 300 minus 110% of 48), with room
  for speech and the return stream to vary. This is a separate check, not an estimate of encoded payload.
- Give the line 25 ms delay and 2 Mbit/s for 12 seconds, then 12 seconds at the test rate with a 60-packet queue.
  Check motion under pressure. Restore 2 Mbit/s. Require a fresh 240p report stable for eight seconds and renewed
  motion, with an 80-second deadline. A camera stop fails immediately, even if the last reported profile is stale.
- The common gates run the deterministic `quality` and `camera` rules, including synthetic timestamps for
  adaptation, and the ignored `both_cameras_start` test. The Linux software encoder must actually run with Cisco's
  file. Its moving noisy blocks use 150 frames at each of 48, 75 and 300 kbit/s, without waiting for playback.
  These gates do not substitute for the two real processes on a shaped line.

## Measurements

Same laptop, 29 and 30 December 2026. **Seconds summed inside the same 13 scenarios**, not wall time, queue,
builds, gates or GitHub Actions. The release default changed *after* this comparison. Both complete runs
below had ten passes, three failures and three skips. Neither is release acceptance. `new` still had
[windows](../../docs/adr/cameras-only-in-stremio.md) then, except in the two page cases.

| Cases | Original `ae5f074` | Optimized on `fbe9d3e` | Outcome in both |
| --- | ---: | ---: | --- |
| Eight direct and relay | 489.52 | 96.55 | All passed |
| Two pages | 336.06 | 126.57 | `page-new` failed on traffic |
| Two 190 trials | 363.72 | 61.13 | Both stopped with `full` (#87) |
| One 220 trial | 181.88 | 58.55 | Recovered |
| **Sum** | **1371.18** | **342.80** | **75% less time** |

The original **wall estimate** is 1378.12 s, from first log creation to last write (22:45:50.923 to
23:08:49.040 Madrid). No separate queue or preparation timing survives. The ignored two-camera test took
24.70 s separately. The optimized **call wall** was 349.66 s including containers, above the proposed five
minutes. Queue 0.18 s, preparation 75.96 s (first optimized rebuild), beside wait under 0.01 s and gates
18.94 s were separate. All 15 camera and quality tests ran, including `the_encoder_keeps_to_the_bitrate`
with Cisco's library, then `both_cameras_start`. Hardware encoding is deliberately excluded.

- **Setup and logging:** 134.03 s before rooms included two serial 4.5 s sound startups and a second for
  displays per call. Private device startup now totaled 3.50 s with speech prepared separately. The 42
  diagnostic waits (13 voice and nine receive-off at 5 s; nine single and eleven double cameras at 8 s)
  cost 270 s. Counter reads now overlap the actions. These phase costs are part of the totals, not extra savings.
- **Pressure:** the original 190 stops came 2.56 s after relief and 8.07 s into pressure. At 220 the picture
  first returned to 240p after 16.09 s of an 80 s wait. Optimized 190 trials failed during pressure, despite
  both voices. The 220 recovery phase took 24.88 s including stability and motion. A pilot with different
  speech buffering and the manual-settings prelude recovered at 190 once. This does not resolve #87.
- **Page:** the original 48 vs 300 targets gave **308 vs 343 kbit/s** and failed. The exact original guard
  is unknown; the later scratch check of +15 would pass those values. The reader also tried to acknowledge a
  picture after shutdown. The runner serializes close and writes. With two 480p targets a pilot failed at
  6.5 vs 7.8 fps. The first development matrix took 419.18 s wall (412.06 summed), with one 45.73 s window
  observation. Both 190s and the 240p traffic check failed (174.5 vs 276.1). Optimizing video dependencies and
  reading displays directly gave the table above. Traffic still failed at 240p (254.4 vs 398.5).
- **Follow-up, not part of the table:** with more detail at 360p, `page-new` passed in 104.91 s wall
  (248.8 vs 510.3 kbit/s; separately 7.3 vs 14.5 fps at 240p). The +150 guard and the 240p encoder checks
  stayed in place. The repeat was stopped after eight cases, not counted as a complete run. A separate 220
  check with both camera states monitored passed in 61.56 s wall (19.04 s recovery). The new eleven-call
  default has no measured total. Page observations and real congestion still take time.

The base revisions differ by the encoder test. Both runs used the same older binaries and local camera image
(`6a73d6becf39`). The new runner builds its own room and helper. Its initial offline build took 167 s with a
shared compilation cache. The [image recipe](Dockerfile) lists the required packages; a clean build of that
image, other machines and real playback have not been tested here.
