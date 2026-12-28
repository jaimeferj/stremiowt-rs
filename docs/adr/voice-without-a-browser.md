# Voice and camera run in our own program, without a browser

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** no

No browser is the user's decision. Which library makes the calls is not chosen yet.

## What the user asked

When the agents were testing a call page in Chrome, Edge and Firefox:

> why are you talking about browsers? One of my concerns was not relying on a browser for the app

> tell the main thread my intention on no-browser. make it an ADR

Asked whether that also rules out a web engine inside our own window, such as the WebView2 that Windows 11 includes:

> idk what are the implications, but i dont want a heavy browser engine to run a call

Before that, and still valid:

> I wanna create also a feature to have voice chat in the party and also camera support, probably best using P2P communication.

> p2p on normal residential houses is limited bc none of them ussualy have open ports, we need to find a solution to connect them. […] i want each host to host the tunnel, should be easy to get one each

> if we can reuse any typical p2p implementation or library for the camera+mic maybe we could use it instead, i dont need reinventing the wheel in this case

> Whatever is the solution we need to ship both the client and server with stremiowt […] we need a license that lets us fork or reuse the idea, maybe implement it ourself but using them as base. Although ideally a ready to go app would be best.

## What the agent chose

- **The call runs in a small program of its own** that ships with ours. If it fails, the film and the room carry on.
- **An existing library makes the calls**, with a licence that fits [MIT](private-and-mit.md). A library that only does calls is not a browser engine: it cannot open web pages. That is the agent's reading of the user's words. We write what a browser would have brought: opening the microphone and the camera, and showing the pictures.
- **People connect directly.** When that fails, the call goes through a relay inside the host's program and out through [the host's tunnel](tunnel-per-host.md).
- **Microphone and camera stay off** until each person turns them on.
- **The protocol 3.6 does not change.** Friends with the original stay in the room without voice.

## Not settled between the agents

- **The library.** To be chosen by running both against the same relay:
  - LiveKit's `libwebrtc` (Apache-2.0): the call engine of Chrome without the browser, about 10 MB. It has echo cancellation. The first recommendation in the issue.
  - `iroh-live` (Apache-2.0 or MIT): closer to a finished product, but an early preview of 75 to 85 MB. It would share iroh with [direct connections](direct-connections.md).
- How the call is set up: through the room or separately.
- Where the cameras are shown. A window for them would be an exception to [no window](no-window.md).

## Set aside

- **A page in the browser people already have**, [the agents' earlier proposal](voice-and-camera.md). It was less work, because the browser brings the microphone, the camera, the echo cancellation and a window. The user does not want to rely on one.
- **The ready-made apps Peer Calls (Apache-2.0) and Piik (MIT).** Both worked in a sandbox, but their client is a web page. No ready-made app without a browser that fits has been found.
- **A web engine inside our own window**, such as WebView2 on Windows. The user does not want a browser engine to run a call. It would have been less work on Windows, for the same reasons as the page.
- **Electron.** It brings a whole Chromium with it, 118 to 151 MB.
- **The web engine of Stremio's Linux app.** It has calls turned off.

## Not built or not tested

- Neither library has been built or run here. What is said about them was read.
- The relay worked in a sandbox and through a real tunnel, but with browsers at both ends.
- Nothing was tried on Windows, or with a film on real speakers next to a real microphone.

## See also

- [Issue 1](https://github.com/jaimeferj/stremiowt-rs/issues/1)
