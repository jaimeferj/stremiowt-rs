Watch Stremio together, in your normal Stremio app.

**An early version.** It was tried with the real Stremio app in automatic tests. People have only begun to use it.

| Your computer | Download | You also need |
|---|---|---|
| Linux, Ubuntu 22.04 or as new | `stremiowt-rs-linux-x86_64.tar.gz` | the [Stremio app from Flathub](https://flathub.org/apps/com.stremio.Stremio) |
| Windows | `stremiowt-rs-windows-x86_64.zip` | [Stremio 5](https://www.stremio.com/downloads) |

Unpack it and follow the `README.txt` inside. Keep the programs that are in there next to each other.

**If you have an older version:** close Stremio and `stremiowt-rs` before you replace the files. Otherwise the old version can stay in use.

- **New: the cameras are inside Stremio's own window**, above the film, also in full screen. Before, they were separate windows, which could stay behind the film. Drag a picture to move it, and pull a corner to resize it. You can hide your own picture: only you stop seeing it, the others still do. While Stremio is minimized, your camera is paused.
- **New: calls use much less of your connection, and you can tune them.** Your camera now starts with a small picture: at most 240p, 15 pictures a second and 75 kbit/s. Before, it was always 640 × 360 at 500 kbit/s. Under **Camera settings** in the panel you choose the size, the pictures per second, the bitrate, and how much the call should send and receive. In a call of two, your picture gets smaller while your connection is full, and the voice comes first. If even the smallest picture is too much, your camera turns off and the voice goes on. The panel tells you, and you turn the camera on again yourself.
- **New: cameras in the Linux download.** They use your graphics card's video codec, through its video driver (for Intel on Ubuntu and Debian the package `intel-media-va-driver`). Without it, the panel offers a codec from Cisco, about 630 KB, for 64-bit Intel and AMD processors. Nothing is downloaded before you press **Download**.
- **Not tried yet:** nobody has used a real camera with these settings or with the Linux download, and nobody has seen a picture on a real Windows computer. We tested on Linux, with made-up pictures. On Windows, cameras need a graphics card with H.264. Without a camera you can still talk.
- **If the pictures don't show up inside Stremio**, you can go back to the separate windows. Choose **Quit** in the menu of the program's icon. Open `%LOCALAPPDATA%\stremiowt-rs\settings.json` on Windows, or `~/.local/share/stremiowt-rs/settings.json` on Linux, and add `"cameraWindows": true`. If the file is not there, make it, with only `{"cameraWindows": true}` in it. Then start the program again.
- **Repaired: turning a camera off and on could interrupt the call**, with the voices, for a few seconds. Somebody who still has 0.2.0 can in theory still cause that with their own camera.
- **Repaired: friends played on while the host's own video was loading**, and were pulled back again and again. Now the room shows "paused" and everyone waits together. The host needs this version for that. If a room ever stays paused, press play.
- **New: if something goes wrong, the log of the time before is still there.** `stremiowt-rs logs` prints where the two files are: the latest run and the one before it. The program sends them to nobody. If you report a problem, share only the lines around it, and look for names, addresses and invites in them first.
- **Both downloads include voice chat.** Join **Voice call** in the panel, then turn on your microphone. Headphones help keep the film out of the call. You can choose which microphone to use; on Linux that needs PipeWire, with `pipewire-pulse` and `pipewire-alsa`.
- **In a call, it is best if everybody has this version.** With somebody on 0.2.0 you hear and see each other, but their picture still comes at 640 × 360 at 500 kbit/s, on top of the download target you chose. If your connection is nearly full in such a call, your camera can turn off although a small picture would fit, and you have to turn it on again yourself ([#87](https://github.com/jaimeferj/stremiowt-rs/issues/87)). In our test with this version on both sides, the picture got smaller and then came back by itself. With somebody on 0.1.0 you only hear each other: that version has no cameras.
- **A room over the Internet has a short code and a link.** Your friends type the ten characters, or open the link. That needs version 0.2.0 or newer on both sides, and the link only works once the program is installed. The long code, `WT-…`, is in the panel too.
- **Windows may warn you** because the programs are unsigned. The Windows checks use a test tone, not real microphones or a film. A call between two homes is still untested.
- Friends with the original StremioWT 4.2.x can be in the same room, without the calls. Send them the long code.
