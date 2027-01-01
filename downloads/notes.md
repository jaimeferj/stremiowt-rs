Watch Stremio together, in your normal Stremio app.

**An early version.** It was tried with the real Stremio app in automatic tests. People have only begun to use it.

| Your computer | Download | You also need |
|---|---|---|
| Linux, Ubuntu 22.04 or as new | `stremiowt-rs-linux-x86_64.tar.gz` | the [Stremio app from Flathub](https://flathub.org/apps/com.stremio.Stremio) |
| Windows | `stremiowt-rs-windows-x86_64.zip` | [Stremio 5](https://www.stremio.com/downloads) |

Unpack it and follow the `README.txt` inside. Keep the programs that are in there next to each other.

**If you have an older version:** close Stremio and `stremiowt-rs` before you replace the files. Otherwise the old version can stay in use.

- **New: a call no longer needs the tunnel.** It goes over the direct connection between your computers first, and through the tunnel if that fails. Before, somebody who had come in directly could be shown in the call without hearing or seeing anybody. Everybody needs this version for that: with somebody on 0.3.0 the call still needs the tunnel.
- **New: everybody starts the film at the same moment, and the room stays closer together.** Whoever gets ahead waits for the one who is behind, and a friend's pause is no longer undone by a message that was already on its way. This works while everybody in the room has this version.
- **New: a volume for each person in the call**, only for you. It is beside their name.
- **New: the ping to each other person**, beside their name while the panel is open. Both of you need this version.
- **New: live numbers for the call**, under **Advanced** in **Voice call**: what is sent and received, the size of your camera's picture and of the others', and whether the connection is direct.
- **Repaired: the camera stayed off after your connection had been too busy.** Now it waits, and comes back by itself. Another frame rate or 480p counts at once, without turning the camera off and on.
- **Repaired: a paused room started to play** when the host's Stremio loaded its page again.
- **The cameras are only inside Stremio now.** The separate windows are gone, and so is the setting for them.
- **Tried by people so far:** with 0.3.0, two people, one on Windows and one on Linux, saw each other. What is new here ran in automatic tests, not yet between two homes. The Windows checks use a test tone, not real microphones or a film.

Good to know:

- **Voice and cameras are in both downloads.** Join **Voice call** in the panel, then turn on your microphone. Headphones help keep the film out of the call. Choosing a microphone on Linux needs PipeWire, with `pipewire-pulse` and `pipewire-alsa`.
- **Cameras use your graphics card's video codec.** On Windows that needs a card with H.264. On Linux it needs the card's video driver, for Intel on Ubuntu and Debian the package `intel-media-va-driver`. Without it, the panel offers a codec from Cisco, about 630 KB, and downloads nothing before you press **Download**. Without a camera you can still talk.
- **A room over the Internet has a short code and a link.** Your friends type the ten characters, or open the link. The link only works once the program is installed. The long code, `WT-…`, is in the panel too.
- **It is best if everybody has this version.** With 0.2.0 and 0.3.0 you can still watch together and call each other.
- **If something goes wrong,** `stremiowt-rs logs` prints where the logs of this run and the one before are. The program sends them to nobody. If you share lines from them, look for names, addresses and invites first.
- **Windows may warn you** because the programs are unsigned.
- Friends with the original StremioWT 4.2.x can be in the same room, without the calls. Send them the long code.
