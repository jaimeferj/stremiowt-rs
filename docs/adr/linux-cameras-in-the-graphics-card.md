# On Linux, cameras use the graphics card's own codec first, and Cisco's only without it

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, tried with a made-up picture on one Intel card, not with a real camera

This builds on [Cisco's codec at the press of a button](linux-cameras-with-ciscos-codec.md), which stays as it is.

## What the user asked

> Go ahead, and implement it both linux and windows.

They meant [the settings for the camera](camera-tuning.md), with H.265 from the graphics card. The rest here is the agents' choice.

## What the agent chose

- **The codec that the computer already has goes first**, as on Windows. On Linux that is VA-API (Intel, AMD) or NVIDIA. It needs no download, and it
  is the only one that can have H.265.
- **The program finds out by trying**, each time somebody turns a camera on or wants to see one. It has no list of cards.
- **A card without its video driver is an ordinary case.** Then the panel offers Cisco's codec. Installing a driver needs `sudo`, so we only name it.
- **On Linux, 146 lines go out for 144p, 242 for 240p and 352 for 360p.** Intel's driver (iHD 26.1.2) moves the colours 32 lines up in the pictures
  that the library gives it to encode, and leaves the bottom green, unless the height rounded up to 16 is a multiple of 32. Everybody sees that, not
  only people with such a card. Every card gets these sizes, because we do not know which others do it.

## Not built or not tested

- **A real camera, an AMD card, an NVIDIA card and the older laptop.** With Intel's driver (iHD 26.1.2, on a Core Ultra 7 355), made-up pictures
  arrived with the right colours at 144p, 180p, 240p, 360p and 480p, with H.264 and H.265. Without the driver there were no pictures, and the voice
  worked.
- **Somebody who built the cameras from the source did not see their own picture.** We do not know why yet.

## See also

- [Calls](../CALLS.md), [issue 51](https://github.com/jaimeferj/stremiowt-rs/issues/51)
