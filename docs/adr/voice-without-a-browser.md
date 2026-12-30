# Voice and camera run in our own program, without a browser

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** partly: voice and cameras on Linux and Windows; our own tests on Windows are only for voice and a missing video encoder, but with 0.3.0 two people, one on Windows and one on Linux, saw each other

The rule for the window and for closing it is [replaced by one for each picture](camera-pictures.md), and the window itself by [pictures inside Stremio's](cameras-in-stremio.md).

No browser is the user's decision. The rest is the agents'.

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

- **The crates of `iroh-live` make the calls** (MIT or Apache-2.0, which [fit ours](public-repository.md)). They open the microphone and the camera, take the echo out, and send and play sound and pictures. They only do calls and cannot open a web page: that this is not a "browser engine" is the agent's reading of the user's words. Three agents from two companies compared it with the other candidate, first on paper and then with test calls, and all three chose it.
- **The call is a program of its own, `stremiowt-rs-call`,** next to ours and never downloaded. It starts when somebody joins the call and ends with it. If it fails, the film and the room carry on.
- **People connect directly.** When that fails, the call goes through a relay on the host's computer and out through [the host's tunnel](tunnel-per-host.md). The relay is iroh's own, in the same `stremiowt-rs-call`. It runs only while there is a call, even if the host is not in it. When [the host passes the role](pass-the-host.md), it stays where it is, like the room, and the call goes on.
- **The room says who is in the call.** Our programs send each other messages that begin with `rs-call`, and only accept calls from people named there. There is no link or code for a call that somebody could pass on. The original ignores these messages, so [the protocol 3.6 does not change](same-protocol.md) and friends with the original stay in the room without voice.
- **[iroh's free servers](direct-connections.md) only tell each computer its own public address.** Before anybody is called, the program leaves them, so they never carry a call. If they do not answer, the call starts through the host.
- **Microphone and camera stay off** until each person turns them on. The program says once that people in the call can see each other's IP address. "Always use the tunnel" covers calls too.
- **Voice first, then cameras.** Cameras are shown in a small window of their own. It opens when you turn your camera on or ask for it, not because somebody else turns theirs on. Closing it turns your own camera off, so that nobody is filmed without seeing it. The fixed 640 by 360 picture is replaced by [sizes for slow connections](call-quality.md). This is an exception to [no window](no-window.md): Stremio's page cannot show them without passing every picture through the browser in it.

## Set aside

- **LiveKit's `libwebrtc`** (Apache-2.0), the call engine of Chrome without the browser. The first recommendation, and what we go back to if `iroh-live` fails. It passed the same tests with less memory (20 to 49 MB for each person, against 195 to 240 MB with cameras) and it is older and used by many. But it needs a second kind of relay and of connection next to iroh, we would write the call around it ourselves, and its Windows library is made for Microsoft's tools, not for [the ones we use](windows-tests-in-wine.md).
- **A page in the browser people already have**, [the agents' earlier proposal](voice-and-camera.md). It was less work, because the browser brings the microphone, the camera, the echo cancellation and a window. The user does not want to rely on one.
- **The ready-made apps Peer Calls (Apache-2.0) and Piik (MIT).** Both worked in a sandbox, but their client is a web page.
- **`irl`, the ready-made app of `iroh-live`.** It has no browser and it is what we tested. But it opens a window for every call, invites with links of its own, and always goes through iroh's servers. We use the crates it is made of.
- **A web engine inside our own window**, such as WebView2 on Windows. The user does not want a browser engine to run a call.
- **Electron.** It brings a whole Chromium with it, 118 to 151 MB.
- **The web engine of Stremio's Linux app.** It has calls turned off.

## What it costs

- **`iroh-live` is an early preview, written almost by one person.** We pin one exact version. Changing to the other library would stay inside `stremiowt-rs-call`.
- **Size.** Ours is 50 MB on Linux, and 37 MB with voice only. The ready-made app is 87 MB, and 95 MB on Windows with our tools.
- **The patents on H.264**, the format of the pictures, are not covered by a licence when we build the encoder ourselves. It matters if we ever publish this for others. Voice uses Opus, which is free.

## Not built or not tested

- **Our program, voice only,** with two people in one container, a made-up microphone each and speech from a file. Directly, through the relay, and with
  PipeWire and PulseAudio: each heard the other 0.16 to 0.24 s later and never themselves. About 55 MB of memory and 10% of a processor core for
  each, 11 MB for the relay. A third person who knew the room's code but was not in the call heard nothing, and
  the relay did not let them in.
- **The whole program,** each person in a container of their own, on one local network. Not real were Stremio, the microphones and the voices. Directly
  and with only the host's relay between them: connected in less than a second, and each heard the other. After a crash of the call or of the relay the
  room went on, and nothing was left running after leaving the call or quitting. `install` put both programs there first, and `uninstall` left
  nothing of them. Installed without the program for calls, the room opens and there are no calls. This was done with voice only.
- **Our program with cameras,** two people, a moving test picture each, directly and through the relay: each saw the other's picture move in the window and
  heard them. 183 to 206 MB of memory and 53 to 54% of a processor core each, without a graphics card.
- When the direct connection was cut in the middle of a sentence, nobody was silent for longer than 1.3 s. Until it came back the voices had small holes.
- If both talk without a pause from the first second, the echo canceller cuts holes into both for about ten seconds. When they take turns, it does not.
- With the ready-made app: through a real Cloudflare tunnel with two and four people, and between Linux and its Windows version under Wine, with a
  test picture and a test tone.
- **Windows.** The [download checks](downloads-from-github.md) start a local relay and two copies of the helper with test tones, before and after installation. No real microphone or Stremio is involved.
  [Our checks of calls](windows-calls.md) do the same with a camera and no H.264 encoder: the camera goes off with an error and a voice still gets through.
- **Seen since then:** [with 0.3.0](cameras-only-in-stremio.md) two people, one on Windows and one on Linux, saw each other.
- **Not tested then, because it needs people:** a real Windows 11, real microphones, speakers and cameras, two real homes, and whether the window stays above a
  film that fills the screen of a real desktop.
- The film's sound comes from another program, so the echo canceller does not know it. In a simulation some of the film stayed audible to the others,
  28 dB quieter instead of 52. Headphones are better.

## See also

- [Issue 1](https://github.com/jaimeferj/stremiowt-rs/issues/1), [iroh-live](https://github.com/n0-computer/iroh-live)
