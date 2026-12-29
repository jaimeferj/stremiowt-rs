# On Linux, cameras use Cisco's ready-made codec, which each person downloads by pressing a button

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes

## What the user asked

They want voice and camera to work on Linux and Windows. About the Linux download, which had no cameras:

> about the camera on linux. If someone downloads the binary the need something then? or what?

An agent proposed Cisco's file: the panel offers it the first time somebody turns their camera on or wants to see the others, one press, about 630 KB, no `sudo`, nothing downloaded without that press, and a small change in our own copy of the video library. The user:

> Ok, go ahead with the Cisco codec

## What the agent chose

- **It is the fallback.** The panel offers it only when the call program finds no H.264 on this computer. That program is the one place that knows: it says `no-encoder` or `no-decoder`. When it can use the graphics card, computers where that works never see the offer.
- **The file goes from Cisco to the person's computer.** It is never in our archive, our repository or a cache that people download from. Cisco pays the patent fees only for its own file, and only if it arrives that way. [Our own build of the same codec stays out](downloads-from-github.md#set-aside).
- **One version, known by its SHA-256.** A file with any other content is neither kept nor loaded.
- **It is next to our other data, and being there means it is on.** Removing it means that it is not loaded again: a camera that is on stays on until its person turns it off. Downloading it again brings it back. `uninstall` removes it too. The place where people control it shows the words that Cisco asks for, and its full terms are with the licences in the download.
- **Without it, the call is what it was: voice.** Nobody contacts Cisco because somebody else turned a camera on. And no camera turns on because a download ended: its person presses the button again.
- **"No thanks" is not for ever.** Pressing the button for a camera again brings the offer back.
- **Builds from source do the same.** So there is one call program for Linux, not two, and the one we test is the one we publish.
- **We keep our own copy of `openh264-sys2` only**, the thin layer under the video library, without its C++. The video library asks it for "the codec from source", and our copy answers with Cisco's file. The video library itself stays as it is.

## Set aside

- **A copy of the whole video library.** The one call to change is in the layer below it, which is much smaller.
- **Downloading during `install`.** Cisco's FAQ speaks of installation, but its licence only asks that the file is downloaded separately to the person's device. Most people would download something that they never use.
- **The codec of the Linux distribution.** Few have it installed, and it needs `sudo`.

## Not built or not tested

- **The codec inside the graphics card**, which needs no download, was not built with this. [It is now, and goes first](linux-cameras-in-the-graphics-card.md).
- **A real camera with the downloaded program.** The tests use a made-up picture.

## See also

- [Issue 65](https://github.com/jaimeferj/stremiowt-rs/issues/65), [Calls](../CALLS.md), [the downloads](downloads-from-github.md), [Cisco's terms](https://www.openh264.org/BINARY_LICENSE.txt)
