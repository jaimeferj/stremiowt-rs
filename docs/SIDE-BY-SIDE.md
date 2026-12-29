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
| Program | `StremioWT.exe`, wherever the person keeps it; `.new` and `.old` next to it while it updates | `stremiowt-rs.exe` and `stremiowt-rs-call.exe` in `%LOCALAPPDATA%\Programs\stremiowt-rs\`; each can have a `.old` copy if it was running during an update |
| Start menu | none | "Watch Together (stremiowt-rs)" |
| Windows' list of installed apps | none | `stremiowt-rs`, in `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall` |
| Data | `%LOCALAPPDATA%\StremioWT\` | `%LOCALAPPDATA%\stremiowt-rs\` |
| Exports | `StremioWT\` in the documents folder | none |
| Links | `HKCU\Software\Classes\stremiowt`, written again at each start | `HKCU\Software\Classes\stremiowt-rs`, written by `install` |
| Only one copy | the mutex `Local\StremioWatchTogether` | `stremiowt-rs.lock` and `stremiowt-rs.pipe` in its data folder, and a pipe with `stremiowt-rs-` and a random number in its name |
| Stremio | the installed Stremio 5 or 4, closed and started again with port 9333 | the installed Stremio 5, with [any free port](adr/windows-debugging-port.md). It is never closed for the person |
| For the whole computer | as administrator only, and only while Stremio starts: the value `stremio-shell-ng.exe` in `HKLM\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments` | the same value, in the same case only, and never over one that is there |

**Both can be installed, but only one of them can have Stremio at a time**: [see below](#where-both-want-the-same-thing-on-windows).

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

## Where both want the same thing, on Windows

Stremio 5 runs only once for each person on Windows: a second start brings the open one to the front, and ends. So on Windows, use one program or
the other.

| | What happens | What ours does |
|---|---|---|
| **Stremio, when the original has it** | Its Stremio, room and film go on | does not open a room, and says that Stremio has to be closed first. It never closes Stremio, nor looks for the original's port |
| **Stremio, when ours has it** | The original closes every Stremio, also one with a film, and opens its own | cannot avoid it. Our room goes on, but its person has no Stremio in it. Once the original's is closed, ours can open Stremio again, in the same room |
| **Port 9333** | The original takes over any page there that looks like Stremio's | opens no such port, so the original never has our Stremio in its hands, and no page gets both scripts |
| **Port 8787**, for the room | [As on Linux](#where-both-want-the-same-thing-on-linux) | the same |
| **Port 11470 and the streaming server's folder** | They are Stremio's, whoever opened it | while its own Stremio is open, asks that one how fast the film comes in, and to forget the film before. Once it has seen that its Stremio is gone, it asks nothing there |
| **Stremio's profile** | Both have the person's own: one login, one library. It is never open twice | nothing |
| **The policy for the browser**, as administrator | Both write the same value while Stremio starts | never writes over one that is there, and takes away only its own |
| **The invite in the clipboard**, **`stremiowt://` links** | As on Linux | the same |

## Tried

### On Linux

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

### On Windows

[`interop/windows/room.sh beside`](INTEROP.md#on-windows) does it under Wine, sealed off from the Internet, for a person who has the original
first and for one who has ours first. The original's real `StremioWT.exe` runs there, and our whole program. Stremio is a stand-in that is open
only once, as the real one, and in which nothing plays. The tunnel and the friends' Stremio are stand-ins too.

- Installing, updating and removing ours changes no file and no registry value of the original. Its links, its start and its rooms still work.
- Starting the original for the first time changes nothing of ours, and neither does deleting it. It has no installer: it is one file.
- With a room of the original open, ours can be installed, updated and removed: nobody leaves the room, and more people can join. Ours does
  not start then, says why, and never talks to the original's Stremio.
- With a room of ours open, the original closes our Stremio and opens its own, and gets its room. Nobody leaves ours, and more people can
  join. Our program sees that its Stremio is gone. Once the original's is closed, ours opens Stremio again, in the same room.

Wine opens no link that only one person's programs have asked for. So the command that the original has registered for `stremiowt://` was run
by hand.

## Not tried yet

- A film in the original's own browser window while ours plays another one.
- A real login, the Internet with its tunnels, and friends on other computers. [Only you can try that](#to-try-it-yourself).
- On a real Windows, and there with the real Stremio, a film, or somebody who is not an administrator. Under Wine no film played either, so
  ours had nothing to ask Stremio's streaming server.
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
