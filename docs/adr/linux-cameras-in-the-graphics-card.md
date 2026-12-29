# On Linux, the download uses the graphics card's own codec for cameras, and has none inside

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, tried with a made-up picture on one Intel card, not with a real camera

This replaces [the Linux download without cameras](linux-download-without-pictures.md).

## What the user asked

> Go ahead, and implement it both linux and windows.

They meant [the settings for the camera](camera-tuning.md), with H.265 from the graphics card. The rest here is the agents' choice.

## What the agent chose

- **One way for both downloads: the codec that the computer already has.** On Windows that is Media Foundation, on Linux VA-API (Intel, AMD) or
  NVIDIA. So our download still has [no H.264 codec that we built](downloads-from-github.md#set-aside).
- **The program finds out by trying**, each time somebody turns a camera on or wants to see one. It has no list of cards.
- **A card without its video driver is an ordinary case.** Then the panel says that this computer cannot send a camera or show the others', and the
  voice goes on. Installing a driver needs `sudo`, so we only name it.
- **A build from source has its own H.264 codec as well**, and uses it only after the card.
- **On Linux, 146 lines go out for 144p, 242 for 240p and 352 for 360p.** Intel's driver (iHD 26.1.2) moves the colours 32 lines up in the pictures
  that the library gives it to encode, and leaves the bottom green, unless the height rounded up to 16 is a multiple of 32. Everybody sees that, not
  only people with such a card. Every card gets these sizes, because we do not know which others do it.

## Not built or not tested

- **A real camera, an AMD card, an NVIDIA card and the older laptop.** With Intel's driver, made-up pictures moved in both
  directions. Whether their colours are right with these sizes has not been tried yet. Without
  the driver there were no pictures, and the voice worked.
- **Somebody who built the cameras from the source did not see their own picture.** We do not know why yet.

## See also

- [Calls](../CALLS.md), [issue 51](https://github.com/jaimeferj/stremiowt-rs/issues/51)
