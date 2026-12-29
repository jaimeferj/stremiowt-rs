# On a slow connection, give speech priority over the camera

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** partly, controls and media policy; real traffic not measured

## What the user asked

> The bandwidth limit and resolution limit should be configurable in the interface too.

> Create a big issue where all those ideas reflect. And start with stage 1, yes, but track the other stages in the issue

> Btw, i wanna first optimize for low end connections, rather than other things. Make another independent subagent decide the configurations

> Prioritize visual quality at low bitrates, CPU efficiency, low latency and stable playback. Identify the optimal configuration using actual benchmarks rather than theoretical codec efficiency.

## What the agent chose

Keep the [native call](voice-without-a-browser.md) and [Windows codecs](windows-calls.md). First reduce the default
cost of a call and let a person limit what they send, without changing who can see or hear them. Preferences belong
to this computer, not the room. Applying one must never start a device. Give Opus speech rather than general sound.

For H.264, offer smaller pictures that a receiver can choose independently. Divide my camera's upload target among
the other distinct people allowed into the call. The publisher knows if a picture is wanted, not how many are watching.
Counting everybody can give a smaller picture than necessary, but avoids promising the full budget to each person.
Do not round up when even the smallest picture costs too much. Keep voice working. This is a target for compressed
pictures and speech with allowances for overhead, not a limit on the network interface. Bursts, retries and forwarding
for other people can cost extra.

The independent configuration decision is **256 kbit/s in each direction**, separately selectable from 64, 128, 192, 256,
384, 512, 768, 1024, 1536 and 2048. Reserve 64 kbit/s per other person for voice and allow 25% extra for video.
Send mono Opus at 20 kbit/s in 40 ms frames, one per group. This trades an extra 20 ms of packetization delay for
fewer packets. Do not spend silence savings on the camera. If voice alone exceeds the estimate, warn but keep it on.

Offer H.264 up to 15 fps at 144p (48 kbit/s), 180p (60), 240p (75), 360p (225) and 480p (300). The agents chose
240p as the default ceiling within the user's range for a resizable small picture. Keep 180p and 144p for weaker
connections. Stop the camera if none fits; an explicit click is needed to start it again. Split the
remaining download budget across requested cameras. Start small when capacity is unknown, back off after 500 ms or
immediately at 15% loss, and allow eight seconds for recovery. Stop receiving video on sustained overload and let the
viewer retry or choose audio only. These numbers are choices by the agent, not measured limits.

## Why 240p at 75 instead of 10 fps at 96

The independent choice changed after measuring ten seconds of the Xiph Johnny 720p60 WebM on an Intel Core Ultra 7 355.
OpenH264 0.9.10 used low complexity, rate control with frame skipping, QP 22 to 51 and a keyframe every two seconds.
Compared at 320×180 and 30 fps, the 180p/15/75 picture scored 0.966 in face-region luma SSIM versus 0.965 at
180p/10/96. Its largest frame fell from 37.7 to 20.8 kbit. At 240p/15/75 the score was 0.963 and the largest frame
28.5 kbit. At 480p/15/300 the score was 0.9840 versus 0.9836 at 360p/15/225, for much more work. Keep 480p opt-in.

At a display size of 426×240, 240p/15/75 beat 180p/15/75 on the same face (0.937 versus 0.926). At 640×360 it
also won (0.891 versus 0.878). At 75 kbit/s and 15 fps, the 240p encoder skipped 2 of 150 input frames, against
19 at 360p and 29 at 480p. At 240p and 30 fps it skipped 23 of 300. For 240p/15/75 the measured video payload
averaged 75.1 kbit/s and peaked at 94.1 over a second. The 180p/15/60 fallback averaged 60.1. These are isolated
encoder results, not whole calls, and do not establish Quick Sync performance on the older laptop.

Replaying the frame sizes through a **model** of 384, 192, then 384 kbit/s upstream for three, four and three seconds,
allowing for voice and video overhead as above and 32 kbit/s of other uploads, 30% of sent frames exceeded 400 ms at
180p/10/96 and none at either 180p/15/75 or 240p/15/75. With 160 kbit/s of other uploads even 144p/15/48 fell behind. That is a
queue calculation, not measured BitTorrent, QUIC or playback. Do not change another application's upload settings.

## Not built or not tested

Settings are design choices, not measurements. Check speech after silence, picture quality, playback and actual traffic
on slow links before claiming a saving. Hardware acceleration is secondary. Leave codec negotiation and continuous
encoder rate changes to later stages. No fork or change to room protocol 3.6 in stage one.

## See also

- [Manual camera tuning and hardware codec selection](camera-tuning.md)
- [Call quality](https://github.com/jaimeferj/stremiowt-rs/issues/50), [stage one](https://github.com/jaimeferj/stremiowt-rs/issues/51), [Calls](../CALLS.md).
