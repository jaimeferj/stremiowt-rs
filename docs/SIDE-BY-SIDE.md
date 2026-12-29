# Next to the original StremioWT

What each program uses on the computer, and what happens where both want the same thing. The decisions are in
[next to the original](adr/next-to-the-original.md), [a Stremio of our own](adr/own-stremio-next-to-others.md) and
[installing and removing](adr/uninstall-keeps-films-and-settings.md).

The original's names were read in its source, version 4.2.1 at `c29683a`. The names in these tables are also in
`crates/wt-privacy/tests/names.rs`, which fails if our code uses one of the original's.

## Linux

`~/.local/share` is `$XDG_DATA_HOME` when that is set, for ours. The original's installer always writes to `~/.local/share`.

| | The original | Ours |
|---|---|---|
| Program | `~/.local/bin/stremiowt`, `~/.local/bin/stremiowt-launch` | `~/.local/bin/stremiowt-rs`, and `~/.local/bin/stremiowt-rs-call` for calls |
| Menu entry | `~/.local/share/applications/stremiowt.desktop`, "Stremio Watch Together" | `~/.local/share/applications/stremiowt-rs.desktop`, "Watch Together (stremiowt-rs)" |
| Icon | in its data folder | `~/.local/share/icons/hicolor/scalable/apps/stremiowt-rs.svg` |
| Data: settings, log, `cloudflared`, roulette | `~/.local/share/StremioWT/` | `~/.local/share/stremiowt-rs/` |
| Exports | `StremioWT/` in the documents folder | none |
| Libraries it unpacks | `~/.net/stremiowt/` | none |
| Links | `stremiowt://` | `stremiowt-rs://`, in the menu entry. `install` and `uninstall` have the desktop make its own list of links again, `mimeinfo.cache` |
| Service | `stremiowt-server.service` of the user, unless Stremio 4 is installed | none |
| Only one copy | `instance.lock` in its data folder | `stremiowt-rs.lock` and `stremiowt-rs.sock` in `$XDG_RUNTIME_DIR` |
| Stremio | Stremio Web in a Chromium browser with a profile of its own: `browser/` in its data folder, or `~/snap/<browser>/common/stremiowt-profile`. If Stremio 4 is installed, that one | [a second copy of the Flathub app](STREMIO.md#the-route-next-to-another-stremio), with the person's own profile |
| Streaming server's folder | `~/.stremio-server` | `~/.var/app/com.stremio.Stremio/data/stremiowt-rs/` |
| Ports on this computer | 8787 for a room, 9333 to drive the browser, 11470 and 12470 for the streaming server | 8787 for a room, any free ones for the rest |

## Windows

| | The original | Ours |
|---|---|---|
| Program | `StremioWT.exe`, wherever the person keeps it; `.new` and `.old` next to it while it updates | `%LOCALAPPDATA%\Programs\stremiowt-rs\stremiowt-rs.exe`; `.old` next to it if it was running when a newer one was installed |
| Start menu | none | "Watch Together (stremiowt-rs)" |
| Windows' list of installed apps | none | `stremiowt-rs`, in `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall` |
| Data | `%LOCALAPPDATA%\StremioWT\` | `%LOCALAPPDATA%\stremiowt-rs\` |
| Exports | `StremioWT\` in the documents folder | none |
| Links | `HKCU\Software\Classes\stremiowt`, written again at each start | `HKCU\Software\Classes\stremiowt-rs`, written by `install` |
| Only one copy | the mutex `Local\StremioWatchTogether` | `stremiowt-rs.lock` and `stremiowt-rs.pipe` in its data folder, and a pipe with `stremiowt-rs-` and a random number in its name |
| Stremio | the installed Stremio 5 or 4, closed and started again with port 9333 | the installed Stremio 5, with [any free port](adr/windows-debugging-port.md). It is never closed for the person |
| For the whole computer | as administrator only, and only while Stremio starts: the value `stremio-shell-ng.exe` in `HKLM\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments` | the same value, in the same case only, and never over one that is there |

There is only one Stremio 5 per person on Windows, and the original closes it to start it in its own way. So both programs can be installed,
but it is not known yet whether both can have a room open at the same time.

## Where both want the same thing, on Linux

| | What happens | What ours does |
|---|---|---|
| **Port 11470**, where Stremio's page and its streaming server are | Whoever is first gets it: the original's service, or a Stremio | never takes it, and asks nobody there for anything. Tested |
| **Port 12470**, the same server for other devices | The same | does not open it |
| **Port 8787**, for the room | Whoever is second takes a free one. The invite carries the port, so friends notice nothing | the same as the original, because people may have opened that port in a firewall. If they have, and both programs have a room without a tunnel, only friends of the first one get in |
| **Port 9333** | The original takes over any page there that looks like Stremio's | opens no such port |
| **Stremio's profile**: login, library, add-ons, settings | The original has a profile of its own. A normal Stremio shares ours, and [the last one to save wins](adr/own-stremio-next-to-others.md) | says so once |
| **The streaming server's folder** | Two servers with one folder delete each other's films | has its own. The first time, it copies the settings from the folder of the person's own Stremio, once, and never writes there. That app calls it `~/.stremio-server` too, but outside Flatpak it is `~/.var/app/com.stremio.Stremio/.stremio-server`, so the original's is not even read |
| **The invite in the clipboard** | At its start, the original reads the clipboard and joins the invite it finds there, unless it made that invite. So an invite copied in ours, and then opening the original, takes the person into the same room twice | nothing: it is how the original works. Ours never reads the clipboard by itself |
| **`stremiowt://` links** | They open the original | leaves them alone: its own are `stremiowt-rs://`. The whole link can be pasted in our panel, or after `stremiowt-rs join` |
| **Processes called `stremio`** | With Stremio 4, the original closes every process with that name before it starts its own. That should include ours | cannot avoid it. Our room goes on and offers to open Stremio again. Stremio 4 is not supported in ours |
| **Names that begin the same** | The original's installer looks for running programs with `stremiowt` in the path, finds ours too, and says that StremioWT is open. It does nothing else about it | nothing |

Ours must never install anything called `stremio` either: the original takes `~/.local/bin/stremio` for Stremio 4.

## Tried

[`interop/side-by-side.sh`](INTEROP.md#next-to-each-other) installs both on a made-up computer, in both orders, and removes one of them. The
original's installer, program, service and room are the real ones. Ours is the real program too, but there it is only installed and removed.

- Installing and removing ours changes no file of the original, not even its date. Its links, service and rooms still work.
- Installing and removing the original changes no file of ours.
- With a room of the original open, ours can be installed and removed: nobody leaves the room, the service answers all the time, and more
  people can join.
- Removing the original in the way its README says leaves `~/.net/stremiowt/`, `~/.stremio-server/` and its line in `~/.config/mimeapps.list`.
  Ours leaves them alone too.

[`interop/native/beside/original.sh`](STREMIO.md) runs both at the same time, sealed off from the Internet except for `web.stremio.com`, where
Stremio's own page comes from: ours with the real Stremio app and a film, the original's real program with its streaming server, and people
who join each room. Whichever is there first:

- Both have a room, with a port of its own, and people can join either one all the time.
- Ours comes and goes: nobody leaves the original's room, and who watches through port 11470 misses nothing.
- The original comes and goes: the film in ours plays on, and nobody leaves our room.
- Ours asks nobody at port 11470 for anything.

There the original's page is a stand-in in which nothing plays, and the film through port 11470 is a program that keeps asking for it.

## Not tried yet

- A film in the original's own browser window while ours plays another one.
- A real login, the Internet with its tunnels, and friends on other computers. [Only you can try that](#to-try-it-yourself).
- On Windows, the two programs at the same time. Installing and removing ours there leaves the original's folder and links as they were, but
  the original itself was not running ([how it is tried](WINDOWS.md#the-program)).
- Stremio 4 on Linux.

## To try it yourself

After [installing ours](../README.md#install), and with a friend who has the original. Nothing of the original has to be closed or removed.

1. Open the original as always, host a room, and play a film.
2. In a terminal, `stremiowt-rs host`. A second Stremio opens. Wait until the terminal says "Your friends can get in", and leave it open.
3. Look at the second Stremio: if you are logged in in the Stremio app, you should be here too, with your library. Play a film there too.
4. Your friend pastes our invite into their StremioWT. Pause, skip, and write something in the chat, from both sides.
5. Look at the original: its film should have gone on, and its room should still be there.
6. Close the second Stremio, and press Ctrl+C in that terminal. The original should still be going.

If something goes wrong, `stremiowt-rs quit` ends ours and `stremiowt-rs uninstall` removes the program; [settings and films
stay](adr/uninstall-keeps-films-and-settings.md#removing) unless you add `--everything`. While both are open, what you change in the library of one can be
[lost in the other](adr/own-stremio-next-to-others.md#two-stremio-open-at-once-share-one-profile). This is about a normal Stremio, or Stremio
4: the original's browser window has a library of its own.
