Watch Stremio together, in your normal Stremio app.

**An early version.** It was tried with the real Stremio app in automatic tests. People have only begun to use it.

| Your computer | Download | You also need |
|---|---|---|
| Linux, Ubuntu 22.04 or as new | `stremiowt-rs-linux-x86_64.tar.gz` | the [Stremio app from Flathub](https://flathub.org/apps/com.stremio.Stremio) |
| Windows | `stremiowt-rs-windows-x86_64.zip` | [Stremio 5](https://www.stremio.com/downloads) |

Unpack it and follow the `README.txt` inside. Keep the programs that are in there next to each other.

- **Both downloads include voice chat.** Join **Voice call** in the panel, then turn on your microphone. Headphones help keep the film out of the call. You can choose which microphone to use; on Linux that needs PipeWire, with `pipewire-pulse` and `pipewire-alsa`.
- **Cameras are only in the Windows download, and untested there:** nobody has seen a picture on a real Windows computer yet. They need a graphics card with H.264. The Linux download has voice only. [Built from the source](https://github.com/jaimeferj/stremiowt-rs#from-the-source), Linux has cameras too.
- **Windows may warn you** because the programs are unsigned. The Windows checks use a test tone, not real microphones or a film. A call between two homes is still untested.
- Friends with the original StremioWT 4.2.x can be in the same room, without the calls.
