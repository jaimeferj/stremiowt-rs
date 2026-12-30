# Windows uses its own H.264 encoder and decoder for calls

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, tested with made-up sound in both directions and without a video encoder; with 0.3.0 two people, one on Windows and one on Linux, saw each other

## What the user asked

> Yes, the other person is on windows, work on that. Voice and camera should work today in windows and linux

## What the agent chose

Use the same [program for calls](voice-without-a-browser.md) on both systems. On Windows build it with Microsoft's tools on GitHub, with the C runtime
inside the program. There we can also try it on Windows itself. The main program can still be built with MinGW and [tested under Wine](windows-tests-in-wine.md).

Use Windows Media Foundation for H.264 in both directions. The library already does this. Do not include a copy of OpenH264 built from source:
[Cisco's patent coverage](https://www.openh264.org/faq.html) for the binaries it provides does not extend to one we build.

## What it costs

The version of `moq-video` we use needs hardware support for this, even for decoding. A computer without a suitable encoder can still make a voice
call. Windows N needs the Media Feature Pack. A software fallback using a verified library from Cisco is separate work.

## See also

- [Manual camera tuning and optional H.265](camera-tuning.md)
- [Calls](../CALLS.md), [Windows](../WINDOWS.md), [issue 1](https://github.com/jaimeferj/stremiowt-rs/issues/1)
