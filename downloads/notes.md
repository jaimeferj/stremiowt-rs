Watch Stremio together, in your normal Stremio app.

**An early version.** It was tried with the real Stremio app in automatic tests. People have only begun to use it.

| Your computer | Download | You also need |
|---|---|---|
| Linux, Ubuntu 22.04 or as new | `stremiowt-rs-linux-x86_64.tar.gz` | the [Stremio app from Flathub](https://flathub.org/apps/com.stremio.Stremio) |
| Windows | `stremiowt-rs-windows-x86_64.zip` | [Stremio 5](https://www.stremio.com/downloads) |

Unpack it and follow the `README.txt` inside. Keep the programs that are in there next to each other.

**If you have an older version:** close Stremio and `stremiowt-rs` before you replace the files. Otherwise the old version can stay in use.

- **New: the cameras are inside Stremio's own window**, above the film, also in full screen. Before, they were separate windows, which could stay behind the film. Drag a picture to move it, and pull a corner to resize it. You can hide your own picture: only you stop seeing it, the others still do. While Stremio is minimized, your camera is paused.
- **New: cameras in the Linux download.** They need a video codec: press **Download** in the panel to get Cisco's, about 630 KB. Nothing is downloaded before you press. This is for 64-bit Intel and AMD processors.
- **Cameras have hardly been tried on real computers.** We tested them on Linux, with made-up pictures. Nobody has seen a picture on a real Windows computer, and nobody has used a real camera with the Linux download. On Windows they need a graphics card with H.264. Without a camera you can still talk.
- **If the pictures don't show up inside Stremio**, you can go back to the separate windows. Choose **Quit** in the menu of the program's icon. Open `%LOCALAPPDATA%\stremiowt-rs\settings.json` on Windows, or `~/.local/share/stremiowt-rs/settings.json` on Linux, and add `"cameraWindows": true`. If the file is not there, make it, with only `{"cameraWindows": true}` in it. Then start the program again.
- **Repaired: friends played on while the host's own video was loading**, and were pulled back again and again. Now the room shows "paused" and everyone waits together. The host needs this version for that. If a room ever stays paused, press play.
- **Both downloads include voice chat.** Join **Voice call** in the panel, then turn on your microphone. Everybody in the call should have the same version. Headphones help keep the film out of the call. You can choose which microphone to use; on Linux that needs PipeWire, with `pipewire-pulse` and `pipewire-alsa`.
- **A room over the Internet has a short code and a link.** Your friends type the ten characters, or open the link. That needs version 0.2.0 or newer on both sides, and the link only works once the program is installed. The long code, `WT-…`, is in the panel too.
- **Windows may warn you** because the programs are unsigned. The Windows checks use a test tone, not real microphones or a film. A call between two homes is still untested.
- Friends with the original StremioWT 4.2.x can be in the same room, without the calls. Send them the long code.
