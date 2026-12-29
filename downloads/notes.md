Watch Stremio together, in your normal Stremio app.

**An early version.** It was tried with the real Stremio app in automatic tests. People have only begun to use it.

| Your computer | Download | You also need |
|---|---|---|
| Linux, Ubuntu 22.04 or as new | `stremiowt-rs-linux-x86_64.tar.gz` | the [Stremio app from Flathub](https://flathub.org/apps/com.stremio.Stremio) |
| Windows | `stremiowt-rs-windows-x86_64.zip` | [Stremio 5](https://www.stremio.com/downloads) |

Unpack it and follow the `README.txt` inside. Keep the programs that are in there next to each other.

**If you have an older version:** close Stremio and `stremiowt-rs` before you replace the files. Otherwise the old version can stay in use.

- **New: a short code and a link for each room over the Internet.** Your friends type the ten characters, or open the link. That needs version 0.2.0 or newer on both sides, and the link only works once the program is installed. The long code, `WT-…`, is still in the panel.
- **New: each camera has its own small window above the film.** Drag it to move it, and pull a corner to resize it. You can hide your own picture: only you stop seeing it, the others still do.
- **Repaired: guests sometimes paused again right after everyone had loaded.** The fault was on the host's side, so it can still happen when the host has 0.1.0 or the original StremioWT. If a room ever stays paused, press play.
- **Both downloads include voice chat.** Join **Voice call** in the panel, then turn on your microphone. Headphones help keep the film out of the call. You can choose which microphone to use; on Linux that needs PipeWire, with `pipewire-pulse` and `pipewire-alsa`.
- **Cameras are new.** They use your graphics card's video codec, on Linux through its video driver (for Intel on Ubuntu and Debian the package `intel-media-va-driver`). Without it, on Linux the panel offers a codec from Cisco. On Windows they need a graphics card with H.264. Nobody has tried a real camera with the downloaded Linux program yet, or seen a picture on a real Windows computer.
- **Windows may warn you** because the programs are unsigned. The Windows checks use a test tone, not real microphones or a film. A call between two homes is still untested.
- Friends with the original StremioWT 4.2.x can be in the same room, without the calls. Send them the long code.
