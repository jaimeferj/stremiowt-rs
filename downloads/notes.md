Watch Stremio together, in your normal Stremio app.

**An early version.** It was tried with the real Stremio app in automatic tests. People have only begun to use it.

| Your computer | Download | You also need |
|---|---|---|
| Linux, Ubuntu 22.04 or as new | `stremiowt-rs-linux-x86_64.tar.gz` | the [Stremio app from Flathub](https://flathub.org/apps/com.stremio.Stremio) |
| Windows | `stremiowt-rs-windows-x86_64.zip` | [Stremio 5](https://www.stremio.com/downloads) |

Unpack it and follow the `README.txt` inside. Keep the programs that are in there next to each other.

**If you have an older version:** close Stremio and `stremiowt-rs` before you replace the files. Otherwise the old version can stay in use.

- **Both downloads include voice chat.** Join **Voice call** in the panel, then turn on your microphone. Headphones help keep the film out of the call. You can choose which microphone to use; on Linux that needs PipeWire, with `pipewire-pulse` and `pipewire-alsa`.
- **Cameras are new and not ready.** They need a graphics card with H.264. On Linux they also need the card's video driver, for Intel on Ubuntu and Debian the package `intel-media-va-driver`. Nobody has seen a picture on a real Windows computer yet, and on Linux somebody who tried an earlier version did not see their own.
- **Windows may warn you** because the programs are unsigned. The Windows checks use a test tone, not real microphones or a film. A call between two homes is still untested.
- **Known fault, also in 0.1.0 and in the original StremioWT:** after the room has waited for somebody whose film was loading, a guest can be paused again for some seconds. It goes on by itself. If everybody stays paused, press play. We are working on the repair.
- Friends with the original StremioWT 4.2.x can be in the same room, without the calls.
