# Windows

How we build and test the main program from Linux and the program for calls on Windows. Checked on 2026-12-29.

## Calls in the download and from source

- **The [Windows download](https://github.com/jaimeferj/stremiowt-rs/releases) includes voice, not cameras.** Extract the whole ZIP. Keep
  `stremiowt-rs-call.exe` next to `stremiowt-rs.exe` and open only `stremiowt-rs.exe`. Choose **Voice call** in the panel, then turn on your microphone.
- **To try cameras**, build both programs from the same source revision. The commands below build the main program only. Build the
  [program for calls](CALLS.md#building-it) separately on Windows and put the two files together before installing. The camera needs hardware H.264
  support. See [calls on Windows](CALLS.md#on-windows) for permissions and Windows N.

## Every day

Needs Docker, and nothing else on the machine.

```
windows/cargo.sh                                                     every test, for Windows
windows/cargo.sh test -p wt-invite                                   one crate; any cargo command works
windows/cargo.sh clippy --workspace --all-targets -- -D warnings     warnings in the code that only Windows builds
windows/cargo.sh build --release                                     .exe files, in target/windows/x86_64-pc-windows-gnu/release/
```

- The first time makes the image `stremiowt-windows`: about 8 minutes and 4.3 GB. Then every test takes 20 s when nothing changed, and
  about 2 minutes from an empty cache.
- What cargo downloads stays in the volume `stremiowt-windows-cargo`, what it builds in `target/windows`.
- The source is read-only in there. When dependencies change, run any cargo command outside first, to update `Cargo.lock`.
- It uses two processors only while the original `stremiowt` is running, so as not to disturb a film.
- To remove it all: `docker image rm stremiowt-record-windows stremiowt-windows; docker volume rm stremiowt-windows-cargo; rm -r target/windows`.

## Stremio 5 itself

`interop/windows/stremio.sh` runs the real Stremio 5 (`stremio-shell-ng` 5.0.31) under Wine, in a container of its own, for when something in the link to
its page changes. The daily tests don't need it.

- The first time takes about a quarter of an hour and 4.5 GB. It downloads Stremio and Microsoft's WebView2 from their makers and checks them.
  WebView2 comes with Microsoft's licence. **Never publish the image**, neither licence allows it.
- Then two minutes, half of them for Stremio to start. A test reaches the page through the debugging port, opens a film made on the spot, and reads
  the clock, pauses, jumps to another place and plays. `interop/out/windows/stremio/film.png` shows it.
- The container has no network. One address leads outside, `web.stremio.com`, where the app gets its page. Everything else fails to connect, so
  there are no add-ons, no film posters, no login and nothing for the original author's servers. That one way runs in Node.js on the host.
- The profile is new each time, and the host's ports are not used.
- `interop/windows/stremio.sh COMMAND…` runs a command there instead, with the way to `web.stremio.com` and the film ready.
- To remove it: `docker image rm stremiowt-stremio-windows`.

`interop/windows/link.sh` tries [our link](STREMIO.md#on-windows) there, in about ten minutes: starting Stremio, a film that both sides act on, leaving a
room, closing and quitting Stremio, and our program dying in the middle of the film. The part with the film is the same test as on Linux.

`interop/windows/proof.sh` puts `stremiowt-rs.exe` and this Stremio in a room with the original's program, and then with ours on Linux, each as the host
once, in about four minutes a room. Both play, pause, jump and open episodes. With the host controls on, the guest cannot pause or jump, and the host
pauses and plays; with them off again, the guest does. In two more rooms ours on Windows and ours on Linux pass the role of the host to each other in
the middle of the film. It needs what the [same rooms on Linux](INTEROP.md#the-whole-program) need.

**Shown:** the app starts, plays through its own streaming server and mpv, and does what its page is asked to. **Not shown:** how smooth the film is, its
sound, the graphics card, a login. It is WebView2 without a graphics card: Wine 11 lacks a part of DirectComposition, so the browser's process for
drawing ends every few seconds and is started again.

## The program

`interop/windows/app.sh` builds `stremiowt-rs.exe` and uses it there as a person would, with the real Stremio 5: installing it, starting it from the Start
menu, a room with a friend who is the host for a while, the icon and its menu, ending it in every way Windows has, a newer version, and removing it from
the list of installed apps.
Pictures of each step are in `interop/out/windows/stremio/app-*.png`. The tunnel is a stand-in, and nobody watches a film in it: that is `proof.sh`.

## What passing there means

[Wine](https://www.winehq.org) runs Windows programs on Linux. It is not Windows.

- **Shown:** the code builds for Windows, and our own logic works through Windows calls: files, sockets, processes, addresses.
- **Shown with the real `cloudflared.exe`:** it gives an address, and it ends when our program is killed. Under Wine it only runs with
  `TUNNEL_TRANSPORT_PROTOCOL=http2`, because Wine 10 lacks a UDP call it makes (`wsaioctl: winapi error #10045`). Windows has that call.
- **Shown with the original's `StremioWT.exe`:** it hosts a room and another one joins it. In a room with our session and relay, each as the host
  once, both see the same people, chat, films and jumps. See "On Windows" in [INTEROP.md](INTEROP.md).
- **Shown for the program, with a stand-in for Stremio:** it tries to reach the same five hosts as on Linux, and nobody else.
  `cargo test -p wt-privacy --test program -- --ignored` records it from Linux, with `interop/windows/record.sh`. See
  [what that does not cover](adr/no-telemetry.md).
- **Shown with both whole programs on one computer:** each can be installed, opened and removed without changing the other, with a stand-in for
  Stremio. What they do to each other is in [SIDE-BY-SIDE.md](SIDE-BY-SIDE.md#on-windows).
- **Not run there:** the comparison of the relay with the original (`wt-relay/tests/conformance.rs`), which is for Linux only.
- **Cannot be shown:** how the icon near the clock, its notifications and the black window of a program for the terminal look, links between folders,
  the firewall's question, SmartScreen, an antivirus, the installer on a clean PC, smooth playback, sound and camera. Those
  wait for a borrowed Windows PC, before a release.

## MinGW or Microsoft's tools

| | MinGW (`x86_64-pc-windows-gnu`), **main program** | `cargo-xwin` (`x86_64-pc-windows-msvc`) |
|---|---|---|
| Needs | Debian packages | Microsoft's SDK, downloaded after accepting its licence |
| In Rust | tier 1, but nobody in particular looks after it, and it [may be demoted](https://github.com/rust-lang/rfcs/pull/3771) | tier 1, what most Windows programs use |
| The `.exe` | needs only DLLs that are part of Windows | the same, if built with `+crt-static` |
| Libraries made with Microsoft's tools | only through a DLL: a window with WebView2 means shipping `WebView2Loader.dll` | can go inside the `.exe` |

Nobody has to install a runtime with either. We [build the program for calls](CALLS.md#building-it) on Windows itself with Microsoft's tools and
`+crt-static`, outside the main workspace. That also lets us try it on GitHub's Windows machines. They have no hardware H.264 encoder, so there we
check what happens when the camera cannot send a picture, not whether two people see each other.

## What is different on Windows

- `cloudflared` ends with us through a job object, not `setpriv` (`wt-invite/src/tunnel/windows.rs`).
- Programs we start get our open sockets unless told otherwise. Rust says so for listeners, not for the connections they accept: any code that
  accepts connections has to do what `keep_from_programs` does in `wt-relay`. iroh (`wt-direct`) accepts none, and the sockets it opens are already kept.
- The main program starts `stremiowt-rs-call.exe` without a console. The cameras are [inside Stremio's page](adr/cameras-in-stremio.md), which nobody has seen
  on Windows yet. The windows that `"cameraWindows": true` brings back ask to stay on top. Stremio 5's `window_helper.rs` uses `HWND_NOTOPMOST` in full screen, so they should stay above the film.
- The workspace forbids `unsafe`, so Windows calls go through crates that wrap them: `win32job`, `netdev`, `socket2`.

## Reaching Stremio 5's page

From reading the app's source (`stremio-shell-ng` 5.0.31, at `350cdae`) and the original's (`StremioApp.cs`), and from trying it under Wine with
`interop/windows/stremio.sh`. Stremio 4 is not supported.

How the app works:

- It starts its streaming server (`stremio-runtime.exe server.js`, port 11470) and then opens `https://web.stremio.com/` itself, in WebView2.
  On Linux the page comes through that local server; here it does not, and the login belongs to `https://web.stremio.com`.
- One instance for each Windows user. Starting it again only hands over the link and ends, so options and variables given then are ignored:
  Stremio has to be closed first.
- The window's cross only hides it, and then its page ends the app: "Quit on close" in Stremio's settings, which is on unless the person changes
  it. If it is off, the app ends from its icon next to the clock. Until it has ended, `lockfile` is in its browser's profile. `DevToolsActivePort`
  stays behind, with the number of last time.
- mpv draws the film behind a transparent page.

| Route | |
|---|---|
| **Debugging port**: start Stremio with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333` | What the original does. While Stremio is open, every program on that PC can use the port. |
| The same with port `0`, **chosen** | Works under Wine. Chromium picks a free port and writes it to the file `DevToolsActivePort` in its profile, so nothing collides with the original, which wants 9333. [Why, and who else can use it](adr/windows-debugging-port.md). |
| **One script tag, as on Linux** | Does not work as it is: no local server is between the app and the page. `--webui-url` with the server's proxy would bring it back, but it is another address: a second login and separate settings. |
| A fork of the app (GPL-3.0) | A second Stremio to install and keep up to date. |

What the original had to learn about the port:

- Connecting a debugger turns the page's background white, which hides the film. It asks for a transparent one again every 3 s
  (`Emulation.setDefaultBackgroundColorOverride`), and reloads the page when it leaves.
- As administrator, WebView2 ignores the variable. The original writes a policy for the whole machine while Stremio starts, then removes it.
- It closes an open Stremio by force. We don't: the person is told to close it.
