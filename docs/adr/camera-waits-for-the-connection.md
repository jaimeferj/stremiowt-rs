# While the connection is full the camera waits, and comes back by itself

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** agent
- **Built:** yes, tried on a made-up line and in one call with v0.2.0 in a container, not on a real slow connection

This changes one sentence of [On a slow connection, give speech priority over the camera](call-quality.md): there the camera
stopped if not even the smallest picture fitted, and a person had to turn it on again. The rest of that page holds.

## Why

In two calls with v0.2.0 on a line of 190 kbit/s the camera went off, and both times for good:

- In one the line was free again after 13 seconds. The packets lost before that still counted, and the camera went off 2.5 seconds later.
- In the other it went off 6 seconds after the smallest picture began.

A made-up line shows both, and a third case: the smallest picture fits, but what the larger one left in the line needs longer than
6 seconds to drain. The camera went off while the delay was falling.

## What the agent chose

**The smallest picture gets more time while the delay falls.** We look at the shortest delay of every 3 seconds. That is what always waits in
the line, without the peak that each whole picture makes. If it is shorter than in the 3 seconds before, we go on. If it stays or grows, the picture doesn't fit.
That is still 6 seconds at the earliest. If the delay was short already and packets get lost all the same, there is nothing to drain, and the camera waits after those 6 seconds.

**Then the camera waits instead of going off.** It sends nothing, and stays on offer. A program with v0.2.0 stops looking for a camera that
ended, so an end would be for good there. The panel says that the camera waits for the connection.

**It comes back by itself** with the smallest picture, once the voice alone has gone well for 8 seconds. If that fails, it waits twice as long before the
next try, up to about 2 minutes. That is the rule we already have for going back to a larger picture.

**Such a try is short if it fails.** Nothing waited in the line before it, so a long delay is the picture's own doing. After one second with a delay of
250 ms or more, or with 15 % of the packets lost, the camera waits again. The voice is late only for that moment. After 30 seconds it is no longer a try.

**If the person turned the camera off, it stays off.** Only our own pause ends by itself.

This is only for a call of two, as before. In a larger group each viewer chooses a size.

## How others do it

libwebrtc (BSD licence, only the ideas) also doesn't count a connection as full while its delay is falling, and also pauses a picture below its
smallest rate and takes it up again, with some room to spare. It sends extra data to find out if there is room. We don't: on a line this slow
that would take from the voice.

## What stays open

- While the camera waits, the others see its last picture. Their panel doesn't say why it stands still.
- In a pause of the talk so few packets go out that the library can't tell the loss, and says that there is none. On a line that loses many packets the camera
  can wait later than after 6 seconds then, or try too early.
- The delay is compared with the shortest of the last 15 seconds. A line that is full for longer than that looks free, and we try too early.

## See also

- [The issue](https://github.com/jaimeferj/stremiowt-rs/issues/87), [Camera tuning](camera-tuning.md), [Calls](../CALLS.md).
