# The program: `stremiowt-rs`

Crate `wt-app`. It starts Stremio through `wt-stremio`, opens or joins a room, and connects the other crates. This page says what it
has to be; how it is built inside is up to whoever builds it.

## Shape

**No window.** Everything is in the panel inside Stremio, as it already is in the original. Two small things cover what the panel cannot
do while Stremio is closed or not reachable: a tray icon with a menu, and commands in a terminal.

Why: the panel already hosts, joins, invites and holds the "Host controls" switch. A window would repeat it, and bring GTK or a drawing
library with it. Desktops without a tray (Fedora's GNOME, for one) lose nothing they need.

**Names.** The original's Linux program is called `stremiowt`, with `stremiowt.desktop`, the `stremiowt://` links and
`~/.local/share/StremioWT`. Both can be installed on one machine, so ours uses other names everywhere: `stremiowt-rs`,
`stremiowt-rs.desktop`, `~/.local/share/stremiowt-rs`. Its links are `stremiowt-rs://`: it does not register itself for `stremiowt://`, and never
reads or writes the original's folders.

## Commands

```
stremiowt-rs                          start; if it is already running, open Stremio again
stremiowt-rs host [--name N] [--lan]  open a room
stremiowt-rs join <invite> [--name N] join one: a short code alone, or a link or a long code anywhere in the text
stremiowt-rs controls on|off          "Host controls", for the host
stremiowt-rs pass [name]              ask that person to be the host; without a name, take the question back
stremiowt-rs accept | decline         answer that question
stremiowt-rs call on|off              join or leave the voice call of the room
stremiowt-rs mic on|off               your microphone in it
stremiowt-rs mic list                 list microphones in a call; * marks your choice
stremiowt-rs mic use [name]           choose by name; without a name, use the system default
stremiowt-rs volume <0-100> <name>    how loud you hear that person in it; only you, and 100 is as they come
stremiowt-rs camera on|off|show       your camera in it; `show` brings back the other pictures
stremiowt-rs camera preview on|off    whether you see your own picture
stremiowt-rs status [--json]          room, people, invite, controls, call, whether friends can get in yet
stremiowt-rs leave                    leave the room, or give up opening it
stremiowt-rs quit
stremiowt-rs logs                     print the paths of the current and previous logs
stremiowt-rs install                  put itself in the person's home and menu, also over an older version
stremiowt-rs uninstall [--yes] [--everything]   show what goes, ask, and take it away; not while the program or its Stremio is open
```

`stremiowt-rs stremiowt-rs://join/…` is what a clicked link starts. It joins nothing: it opens the panel with the question whether to. Anybody
can make a link, so nothing else may follow it, and nobody is contacted before the answer: see
[the decision](adr/short-codes-in-irohs-lookup.md). In a room, it only says that one has to leave first.

The last two are decided in [one file that installs and removes itself](adr/uninstall-keeps-films-and-settings.md). They run where they are typed.

One copy runs at a time and stays in the foreground. Later room commands are handed to it over a Unix socket in `$XDG_RUNTIME_DIR` (only
the user can open it), prints the answer and ends, with a non-zero code when it failed. `host` and `join` start the program if none is running.

On Windows a named pipe does what the socket does, `uninstall` has no `--everything`, and the entry in the Start menu adds `--no-terminal`: it lets go of
the black window, and says in a small window what it would print. More in [the program on Windows](adr/windows-program.md).

## Local logs

`logs` only prints paths, even when the program is stopped. On startup the copy that runs the app moves its last nonempty
`stremiowt-rs.log` to `stremiowt-rs.previous.log` before opening a fresh one. Commands handed to it do not rotate the logs.
Each log stops at 5 MiB. The app can run without a log. Normal uninstall removes both.

Start with the version, protocol, OS and architecture on the first line. Follow the timestamps in UTC:

- `stremio=Open` means the page attached. `connected=true` means the relay answered. Neither proves a film is playing.
- `host` is the current role, `local_relay` says whose computer runs the room. `friends=NotYet` means the tunnel is not
  ready. `Welcome` means the address works, `Lost` means the tunnel went away and `OnlyDirect` means there is no tunnel.
- `people` counts room members. `loading` counts people opening or buffering as seen here. `skipped` counts people
  the host chose not to wait for. `local pause` is a request from this page, `received pause` one from the room.
- `call_available` says whether the room has a call option here. Call entries track joining, microphone and camera
  switches and how many others are in the call, not who spoke or whether anyone heard sound.

Chat still has local notices, for example when a connection is lost. No diagnostics go to the room.
See [how to find and share an excerpt](../README.md#if-something-goes-wrong) and [the decision](adr/local-room-logs.md).

## Tray menu

Host a room / Always use the tunnel (a tick, while in no room: it counts for the next one) / Copy the invite / Host controls (a tick, for the host) /
Participants (untick someone to stop waiting for them) / Join or leave the call / Microphone (a tick, in the call) / Open Stremio again (when it is closed) / Leave the room / Quit. Only what makes sense at that moment.

## Stremio

- Start [a Stremio of our own](adr/own-stremio-next-to-others.md), whatever else is open. An open Stremio is left alone, ours opens next to it,
  and our program never closes anyone's Stremio.
- If a Stremio is already open at that moment, say once that the two share one profile and what can be lost (films added, how far a film got,
  add-ons, settings), and that closing one of the two avoids it. It is a notice, not a question.
- If a Stremio of ours is still open from last time, start no other and do not close it: somebody may be watching in it. Say so in the
  terminal, the tray and a notification, and go on without another click once it is closed. What was asked for meanwhile, `join` for
  example, is done then. `quit` works meanwhile, and so does `leave` for what was asked for: the program then ends, or a Stremio that nobody
  wants any more would open later. Only at the start of the program. If it cannot be found out, it goes to the log and Stremio starts.
- Keep the screen on while a film is playing in it, and only then, and open its outside links in the browser. That Stremio cannot do either.
- It closes while there is no room: the program ends too. In a room: the room goes on, as in the original, and a notification and the tray
  offer to open it again.
- The program ends or leaves the room: Stremio's page is reloaded, so it is a normal Stremio again. After leaving, the panel comes back.

## Rooms and events

- `wt-app` owns the only stream of `PageEvent`. It handles the `panel` messages itself and passes everything else to the session
  of the moment, on a channel made for that session. A session that starts while the page is attached gets an `Attached` first.
- Hosting: `wt_invite::host`, then a session on `local_server` with the relay as its `RelayControl`. The relay closes when its last `Arc` is dropped.
  The invite is told, shown and copied from the moment the host has joined the room, which needs Stremio's page to be there. Before that the
  relay keeps nothing for the host, who would not hear what a quick friend does.
- Over the Internet, a door for [direct connections](DIRECT.md) opens at the same time (`opened.rs`), unless the settings say "always use the tunnel". If the
  tunnel fails and there is a door, the room opens anyway, and says that its invite is only for friends with this program.
- **"Host controls" start off**, in every room, and the host can switch them in the panel, in the tray and with the command. All three always
  show the same thing. Nothing sends `adminLocked` or calls `set_admin(true)` by itself.
- Whether we are the host comes from `RoomState::is_host`, whether the room's relay runs here from holding the `HostedRoom`. Once the host was
  [passed on](FAST.md#8-passing-the-host) these are two people, so neither is worked out from the other, nor from how the room was started.
- **The short code** comes after the room, and the room never waits for it. While it is not there, or when the lookup does not answer, the
  panel has the long code and one sentence about it, and the program goes on trying (`wt_invite::lookup::Record`). Leaving empties the record.
- A room that is still opening can be given up: in the panel ("Cancel"), in the tray and with `leave`.
- `Fatal` ends the room and goes back to the start, with the reason in the panel.

## What the panel is told

`window.__wt.panel(state)`, after every change and every `Attached`. As in `src/UI/MainForm.Panel.cs`, with these differences:

| Key | |
|---|---|
| `open` | true only the first time |
| `window` | not sent: the page hides the button that opens the original's window |
| `code` | only for whoever opened the room, also while somebody else is the host: the short code if there is one, otherwise the long one |
| `longCode` | with `code`: always the long one, for a friend with the original |
| `link` | with `code`: `stremiowt-rs://join/` and the short code, or the long one until there is a short one. With an invite page, the address of that page |
| `hasPage` | with `code`: whether `link` is that page, which also helps friends without any program |
| `codeNote` | with `code`: why there is no short code yet, in one sentence |
| `asks` | at the start: whether `invite` came from a link, so that the panel asks before it joins |
| `shortCodes`, `gifs` | only sent, as `true`, when they are there: short codes unless the settings turn them off, GIFs when the settings name a server. Without them the page has no GIF button and does not speak of short codes |
| `notice` | in a room, lines under its status: "friends cannot get in yet, the address is still being set up", who can see whose IP address, and so on |
| `call` | in a room that can have one: `joined` (`no`, `joining`, `yes`), `mic`, `camera`, `preview` (show my own picture), `hiddenCameras` (somebody else has a camera on that we are not showing, and it can be shown or tried again), `people` (`name`, `lost`, `talks`, `camera`), `codec` (`offered`, `loading` or `here`: Cisco's video codec, on Linux, when there is something to say of it) and `hint`, what to know before joining. A compatible helper adds `quality` for the local `camera-quality` action (`key`, `value`). See [CALLS.md](CALLS.md) |
| `adminLocked`, `adminHint` | never sent |

`copy-link` and `copy-code`: the page copies by itself, because it has the click that browsers ask for, and says `"done": true`. The program only
copies when `done` is missing or false.

## Settings

A JSON file in the data folder: `name`, `language`, `microphone` (local `id` and `name`, absent or null for the system default),
`preview` (see your own camera, absent for yes), `cameraWindows` ([the older way to show the cameras](CALLS.md#in-windows-of-their-own)), and three addresses that are absent by default and never filled in by the program:
`shortCodeServer`, `gifServer`, `invitePage`. They are for somebody who runs a server of their own. The original's author has such a
server, and it is [never to be used](adr/no-telemetry.md). Without `gifServer` the panel has no GIF search, and without `invitePage` the link
opens the program itself.

`shortCodes` is on unless it says `false`. Then nobody asks [iroh's lookup](adr/short-codes-in-irohs-lookup.md), and a room only has its long
code. With a `shortCodeServer`, the room's code comes from there, with eight characters as in the original.

Three more are about [direct connections](DIRECT.md#design): `alwaysTunnel`, which the tray menu also changes, `meetingServers` and `openPort`.

Without a `name`, the room sees [the first name in the computer's account](adr/default-name.md), else the login, else "Guest". A name typed in
the panel or given with `--name` is written to `name`.

## Not in the first version

The film diary and its ratings window, statistics, and a language picker (the system's language is used unless the file says otherwise).
