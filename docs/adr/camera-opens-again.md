# The camera opens again when its settings ask it for something else

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** agent
- **Built:** yes, tried with made-up pictures, not with a real camera

This changes one sentence of [Camera tuning](camera-tuning.md): there an open camera stayed as it was, even if it could not give what the person
chose. The rest of that page holds.

## Why

The camera opened once, with 360p or 480p and the frame rate chosen then. Whoever chose 480p or 30 frames per second in a call saw the new choice in the
panel, but nothing changed until they turned the camera off and on. The panel did not say so.

## What the agent chose

**The camera closes and opens again when it is asked for something else**: another frame rate, or 480p instead of a smaller picture, and back. Also for less, so that
what it does never depends on what was chosen before. Another bitrate, or a size up to 360p, leaves it open as before.

**Nobody sees it go off.** Until the new pictures are there, you and the others see the last one. The sizes that stay on offer keep their names, so
whoever watches one goes on with it. A program with v0.2.0 stops looking for a camera that ended, so the old picture ends only after the new one took over.
If settings change quickly one after the other, each waits until the one before has taken over. Without that, the library ends the picture for the others.

**If it does not open again, it is off**, and the panel says why, as when you turn it on.

**No size has more lines than the camera gives.** If it gives 360, 480p is not offered: it costs upload and looks no better. A camera with 640 × 480 keeps 480p, because
360p would leave out lines that it has. The smallest size always stays.

**The panel's line about what you send does not blink.** While an encoder starts again nobody watches for a moment. The line changes only when that lasts for two seconds.

**While Stremio is minimized, the others' pictures are not received either.** Your own camera [closes then](cameras-in-stremio.md) already. After three seconds without
being shown, a picture is not asked for any more. It comes back when Stremio shows it again.

## Set aside

- **Opening the camera with the most it can give, always.** Then nothing would have to open again. But it costs an older laptop work for frames and lines that
  nobody gets.

## Not built or not tested

- How long a real camera takes to open again. The library waits for up to three seconds until the old one is closed.

## See also

- [The issue](https://github.com/jaimeferj/stremiowt-rs/issues/92), [Calls](../CALLS.md).
