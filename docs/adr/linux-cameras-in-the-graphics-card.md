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

## Not built or not tested

- **A real camera, an AMD card, an NVIDIA card and the older laptop.** With Intel's driver, H.264 and H.265 worked both ways, from 144p to 480p. Without
  the driver there were no pictures, and the voice worked.
- **Somebody who built the cameras from the source did not see their own picture.** We do not know why yet.

## See also

- [Calls](../CALLS.md), [issue 51](https://github.com/jaimeferj/stremiowt-rs/issues/51)
