# Camera tuning is local to each Linux or Windows computer

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, tried with made-up pictures on Linux and one Intel card; with 0.3.0 two people, one on Windows and one on Linux, saw each other

## What the user asked

> I agree with your approach. Implement it, but allow for manual tuning in the app. Default to whatever, but allow to modify it. Go ahead, and implement it both linux and windows. max prio

## What the agent chose

Extend the [slow connection settings](call-quality.md) in the same panel and the same native helper on both systems.
Keep the measured starting point: 240p, 15 frames/s, H.264 and 75 kbit/s of video. The person can change frame rate,
the video target at the chosen resolution, whether to prefer H.265 for sending, and whether to reduce outgoing video
on congestion. Resolution-based rates are the default. The total upload and download budgets still apply, including
the allowance for speech. A setting never starts a device. Reuse an open source, even if it cannot reach a new ceiling.

Keep [Media Foundation on Windows](windows-calls.md). Enable the library's Linux hardware paths, and leave
[Cisco's H.264 codec](linux-cameras-with-ciscos-codec.md) for computers without them. A preference is not a promise of hardware. Announce decoder
availability on a versioned track inside the existing authenticated call, without a device name or new service.
Only try H.265 if every other participant advertises it. Use one codec at a time, with H.264 for unknown receivers,
older clients or failure. Keep the microphone independent. No change to room protocol 3.6.

H.265 comes only from the graphics card or the system: VA-API or NVIDIA on Linux, Media Foundation on Windows. There is
no software H.265 in the program or its downloads. On a computer without it nothing breaks and nothing has to be set.
If it cannot write H.265, it sends H.264 for the rest of that camera session. If it cannot read H.265, or reading it
fails once, it says so on that track and everybody sends H.264 to the whole call. The panel shows which one is used.

On Linux a graphics card without its video driver, or with one that leaves H.264 out, is an ordinary case and not a
fault: the program finds out by trying. Then it uses Cisco's H.264 codec, which the panel offers to download. The voice
does not depend on it.

A program from before this change sends a single picture, 640 × 360 at 500 kbit/s, more than the default download
target. Show it anyway: a call that worked before has to go on working, and the receiver has nothing smaller to choose.
It does not count against the other cameras. **Receive cameras** still turns it off.

The agent chose to use the publisher's supported track handover for infrequent changes. A size that stays on offer keeps
its name, and one that comes back gets a new one: no name is used twice in a call. The library does not allow it, and on
2026-12-29 it closed the whole connection, with the voice, when 240p was offered again. Prefer the receiver's
existing per-viewer selection in groups. On a two-person call, reduce the sending target on persistent queuing or
loss and recover more slowly. Do not equate a still picture's low send rate with congestion, change torrent settings,
or restart the camera for each network sample. This is not a continuous in-place encoder rate control API.

## Not built or not tested

Real calls and film playback on the older laptop, AMD and NVIDIA cards, H.265 between two real computers and competing BitTorrent
uploads need tests there. AV1, VP9, denoising and face tracking are not part of this change. See [Calls](../CALLS.md)
and [The camera opens again when its settings ask it for something else](camera-opens-again.md).
