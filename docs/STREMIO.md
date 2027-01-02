# The link to Stremio

How stremiowt-rs reaches the page inside the Stremio app from Flathub (`com.stremio.Stremio`, GTK + WebKitGTK), and why this way.
The crate is `wt-stremio`. Checked on 2026-12-29 with version 1.3.1 and the app's source at `1b6d262`. Windows has [a part of its own](#on-windows);
the page script and what the program says to it are the same there.

## How the app works

- It starts its own streaming server (`node server.js`, port 11470), then opens
  `http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/`: Stremio Web, served by that local server. The login and the settings
  belong to that address, so anything served from another port starts without them.
- `preload.js` creates `window.chrome.webview`, the channel to mpv, before the page's own scripts.
- One instance at a time, through the session bus. Launching it again only brings the open one to the front, and options given then are
  ignored. Without the bus it is always a separate one.
- The page always comes from port 11470, but the server takes the next free port when that one is taken. So a second app shows the page of
  whoever was first: another Stremio, or the server that the original StremioWT runs.
- The server serves a page as a page only when it comes from Stremio's own sites. Everything else is sandboxed. That guard stays as it is.

## The route: one script tag in Stremio's own page

`stremiowt-rs` starts the stock app with two additions (and with those of the next section):

- `--url http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/?wt=<mark>`, the usual address with a mark, a new random one each time;
- `NODE_OPTIONS=--import=data:text/javascript,…`, a few lines that run inside the app's server (`page/hook.mjs`). For the marked address
  only, and only when it is asked for through our proxy (next section), they add `<script src="http://127.0.0.1:<our port>/<secret>/page.js">` as the first element of the page's `<head>`. They remove the
  mark before the server handles the request, so Stremio's site never sees it.

The script then talks to stremiowt-rs over a WebSocket on `127.0.0.1`. The secret in the address is another one than the mark, which every
program can read on the command line.

- **Without our program the page is Stremio's own.** The hook first asks our program for the script. No answer within two seconds, no tag.
- **The tag is for this app only.** Whoever has the page has the secret, and everybody who uses the computer can read the mark on the
  command line. So our proxy only takes connections of the same user, and nobody gets the tag without the proxy.
- **Our server gives nothing to anybody else.** It wants the secret, this computer's name for itself in `Host`, the page's `Origin`, and a
  connection of the same user. For anything else it closes the connection without a word.

Why the mark: Stremio Web has a service worker that can answer for the plain address from its cache, without our tag. A query it does not
know goes to the server. (None was registered in the sandbox, so this case has not been seen for real.)

## The route next to another Stremio

[The decision](adr/own-stremio-next-to-others.md): ours always opens, whatever has port 11470, and never takes that port. It is the same
app and the same profile, with four more additions:

- **No session bus**, so it does not hand over to a Stremio that is open: `flatpak run --no-session-bus`, and
  `DBUS_SESSION_BUS_ADDRESS=disabled:` in case the app looks for a bus by itself.
- **A proxy for this app only**: `GIO_USE_PROXY_RESOLVER=libproxy`, `http_proxy=http://127.0.0.1:<port>` and `https_proxy=direct://`.
  WebKit, mpv and the server's ffmpeg use it. The names must be in lower case.
- **More lines in the server** (`NODE_OPTIONS`). It listens on any free port instead of 11470. The proxy, on 127.0.0.1 inside that same
  process, answers for `127.0.0.1:11470` by giving the request to the server. What the server itself asks 11470 goes to itself too. Its
  second port, 12470, stays closed: only televisions and phones use it, and they mean the other Stremio.
- **A folder for that server.** The same lines set `APP_PATH` to `$XDG_DATA_HOME/stremiowt-rs` before the server reads it. That is
  `~/.var/app/com.stremio.Stremio/data/stremiowt-rs` outside Flatpak, and the server puts `server-settings.json` and `stremio-cache` there.
  The first time, they copy the person's `~/.stremio-server/server-settings.json` (outside Flatpak
  `~/.var/app/com.stremio.Stremio/.stremio-server`) without `appPath` and the `cacheRoot…` keys, which say where that server keeps its
  films. If the folder cannot be made, Stremio starts anyway and shares the other one's, and our log says "no folder for the server of our
  Stremio".

So the page keeps its address, and with it the login.

What the proxy does:

- It closes the connection of another user of the computer, before it has read anything there: `/proc/net/tcp` says whose it is.
- It accepts whole `http://` and `ws://` addresses, and `CONNECT`. WebKit does not use `CONNECT` for WebSockets; mpv does for `https`.
- It closes the connection for a path, and for `127.0.0.1:11470` when `Host` says something else. A website can only ask for paths, so it gets
  nothing. `Origin` passes unchanged, so Stremio's own guard against other sites sees what it always saw.
- It never throws, and once it listens it never waits for a file. It runs in Stremio's server: an error that nobody catches ends it, and a film stands still
  while it waits.
- It passes the rest on to the proxy that the person already had in `http_proxy` and the like, if it is an `http://` one, and gives the server
  and its programs those settings back. **GNOME's own proxy settings are not seen**: without the bus the app cannot read them.

### The streaming server, for the session

`wt-session` asks Stremio's streaming server to forget a torrent, and how fast one comes in. With another Stremio open, `127.0.0.1:11470` is
not ours. `Link::streaming_server()` gives an address on our own small server, with a secret that the page does not know. It passes on
`GET /{hash}/remove` and `GET /{hash}/{file}/stats.json` through the proxy above, and nothing else. It closes the connection for a request with
`Origin` or `Sec-Fetch-Site`, which comes from a browser, and at once while our Stremio is not there.

### What the app cannot do without the bus

- **The screen stays on while a film plays**, because our program asks the desktop (`org.freedesktop.ScreenSaver`, which GNOME and KDE have). The
  page says when a film plays. [One minute after it stops](adr/screen-on-while-a-film-plays.md) our program lets go, and at once when
  Stremio closes. If our program dies, the desktop forgets the wish by itself.
- **Links to other sites** open in the person's browser with `xdg-open`: `http` and `https` only.
- **Missing**: media keys, the tray icon, going on in the background, and `stremio://` links, which open the other Stremio.

### Which Stremio is open

- `Stremio::presence()` looks for a normal Stremio, by its name on the session bus, for the notice about the shared profile.
- `ours_is_open()` looks for one of ours, also from an earlier run of the program: a process of the same user with our marked address on its
  command line. Two of ours would share one folder for films, so the program asks this before it starts one.

## The page

`page/inject.js` is the original's script. Each change has a comment that starts with `stremiowt-rs:`, and `page/bridge.js` is what the original
does through Chromium's debugging port. Six files are ours: `page/host.js`, the part of the panel that
[passes the host](FAST.md#8-passing-the-host) and lets the host choose whom to wait for, `page/subtitles.js`, for [a subtitle shared with the room](SUBTITLES.md),
`page/cameras.js`, which shows [the cameras of a call](CALLS.md) above the film, `page/volume.js`, the slider of each person in it,
`page/stats.js`, what the call [sends and receives](adr/live-numbers.md), and `page/ping.js`, [the ping](adr/ping-in-the-room.md) of each person in the room. What had to change:

| | Why |
|---|---|
| Stremio 5 is recognised by the proxied address too | the original looks for the host name `stremio.com`, which is `127.0.0.1` here |
| A film is ready once mpv gives a duration and a position | this app never sends `mpv-event-video-ready`, so a film that played counted as loading and the room waited for it |
| After a stall mpv [loads a reserve](adr/reserve-after-a-stall.md) like the browser while the room waits | One second ahead can mean another stop almost at once |
| "Next episode": what the player asked mpv a moment before the old film ended is asked again | Stremio's own fault, with or without us. The app forgets it when a film ends, and the next one showed nothing about every second time: 4 of 9 and 5 of 12 tries, and 0 of 20 with the change |
| Stremio is told when somebody in the room goes back | its own note of where the film is follows the clock only forwards. After a friend's step back, leaving the room or coming back another day took the person to the furthest point again. Its core only takes whole milliseconds, for the place and the length, and drops any other note without a word |
| No button for the original's window, no forced "host controls", a line for the program's notices | [the program has no window](APP.md) |
| The page copies the code and the link by itself | it has the click that WebKit wants. `navigator.clipboard` works in the app, and so does the other way if that is refused |
| The film the page was loaded with is not told as chosen | Stremio opens it again by itself after `reload`, below |
| An address from the room (`v5`) is only opened if it is the player's, for the episode it came with | else anybody in the room could open any page of Stremio, such as the one that installs an addon |
| The panel has [its own sizes](adr/panel-fits-and-grows.md), an edge to drag, and `A−` and `A+` | Stremio's `* { font-size: 1rem; overflow: hidden; … }` reached every text in it, and its interface scale put the panel outside the window |
| `quiet()` | for when our program is gone, below |

Also good to know:

- The app reports its errors as `mpv-event-ended` with a `reason` and an `error`.
- `mpv-command` arguments must all be strings, and one message is one JSON text.
- `eval` waits for a promise and gives what it becomes. The original gets an empty object for one.

**Leaving a room** (`reload`) and **ending the program** (`release`) load the page again, so nothing of the room stays in it. A page that comes
back after a lost connection says that it does (`?again`, or `hello again` on Windows), and if it has missed the order it gets it once more. A
film that is open is stopped first, or Stremio would show the new page without a picture, and then Stremio opens it again by itself. Nobody
chose that film, so the page sends no `open` for it, only `need-sync`: else a room joined a moment later would be taken to the film of the one
before.

**If the page does not come**, because the server cannot reach Stremio's site, the server answers with an error, and nobody can load a page again
in the app: Stremio stayed empty until it was started again. So the hook adds `Refresh` to that error, and the app asks again: after 1 second,
then 2, 4, 8, 16, and then every 30, twelve times in about four minutes. Our log says "Stremio's page did not come". It is the same for the
first page. The one without us that `release` asks for is asked for again too, but our program is leaving by then and logs nothing.

On Windows the browser in the app asks for the page itself, without the hook. Stremio's site has a service worker, so a browser that has been
there before keeps the page and shows it without a network. If it has nothing to show, `devtools.rs` sees once a second that the page is not
Stremio's, or came with a status of 500 or above, and asks for it again, with the same pauses and the same line in the log. A page that is on its
way has a minute to come: a second order would end the first.

It does so only after Stremio's page has told its app once that it is up (`app-ready`). Until then the app asks by itself, after 2 and 5 seconds,
and then shows a message with a button, and would put one more on top for every time that we ask as well. A page that was there before our script
counts as up if it shows anything. If Stremio's own server ends and starts again, the app waits for `app-ready` once more, and we don't notice:
then both ask.

Nobody asks again for the page without us, because our program is gone by then. All this was read in the app's source and tried with a stand-in and
with Chromium, not yet with the real Stremio.

**If the program dies**, [the film goes on](adr/film-goes-on-if-we-die.md). Within a few seconds the script hides, frees the controls and stops
acting. The page loads itself again, without us, once no film is open.

## On Windows

Stremio 5 (`stremio-shell-ng`) opens `https://web.stremio.com/` itself, so there is no server to add our tag. The script comes in through the
debugging port of the browser in the app: [why, and who else can use it](adr/windows-debugging-port.md). How the app works is in
[WINDOWS.md](WINDOWS.md#reaching-stremio-5s-page).

`launch.rs` finds and starts Stremio:

- It asks for port 0 in `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`. The browser picks a free one and writes it to `DevToolsActivePort` in its profile. A
  file left from last time is deleted first.
- `start` returns when the browser answers there, after a minute at most. It is `AlreadyOpen` if Stremio says goodbye at once, as a second one
  does, and there is no port. If there is one, most likely left open by an earlier run of ours, we go on with it.
- Closing the window ends Stremio, or only hides it if the person has set it so. It has ended when its process, the browser's `lockfile` and the
  port are all gone.

`devtools.rs` keeps the script in the page. It uses one connection to the browser, with these calls:

- `Page.addScriptToEvaluateOnNewDocument` puts the script before the page's own ones. If the page was there first, it is loaded again, once.
- `Runtime.addBinding` gives the page a function to call us with, and `Runtime.evaluate` calls one in the page. Both names are random and new in
  every run, and the script takes the first one away before the page's own scripts can see it. When a debugger connects again it is there for a
  moment. That is against accidents, not against Stremio's own scripts: those can do all that ours can.
- `Emulation.setDefaultBackgroundColorOverride` keeps the page transparent, at once and every three seconds. The film is behind the page.

`page/windows.js` makes a WebSocket out of that for `page/bridge.js`. A page is not told when a debugger leaves, so the program sends a beat every
second. After five without one the page asks once more, and two seconds later it takes the program for gone. So if the debugger's connection breaks
while the program lives, what the person does in those seconds is not told to the room.

Not needed here: the proxy, the folder for a second server, keeping the screen on and opening links, because the app does those itself or there is
only one of it.

## Guests who play, pause and seek

The original's Linux version forces "host controls" on, because the actions of guests "don't apply well here yet". **In the native app they do.**
Tried with a film playing in mpv and the calls that `wt-session` makes when a guest acts (before the reserve after a stall):

- **Play, pause, seek forwards, backwards and while paused, waiting for somebody, starting together, opening another episode**: mpv follows once,
  without jumping, and the page sends nothing back to the room. Opening an episode makes the page ask where the room is (`need-sync`), as it
  should.
- **The person at the player**: opening an episode, space, the arrows, and "next episode" each send exactly one message.
- **With "host controls" on**, a guest's space only makes the page ask where the room is, and the answer puts the player right.

Nothing had to be repaired for this. Why it goes wrong in the original was not tried, only read. Its Linux version runs Stremio Web in
Chromium, where the film is a `<video>` of the page. What is applied to it comes back as an event a moment later, and the script tells it from
the person's own by the time that has passed. In the native app the script tells mpv directly, beside the function it watches the person
through, so nothing comes back.

## The tests

`cargo test -p wt-stremio` needs `node`, and neither Stremio nor a network: a page over a real WebSocket, a `flatpak` that is a small script, a
desktop bus made for the test, and the hook in a small server.

With a stand-in for the app, whose page is in Chromium without a window: `interop/stand-in.sh`. It has the cameras of a call, the volume of each person,
a page that is loaded again in the middle of a room, a subtitle that goes from one person to the other, and the chat, the role of the host
and leaving, all in less than two minutes. [The decision](adr/stand-in-for-stremio.md) says what it can't tell. It takes the Chrome or Chromium that is installed, but not a snap, or the one that `WT_BROWSER` names.

How our panel looks, in the page that Stremio's app shows, but without the app: `./check ui`. [The decision](adr/real-page-for-the-look.md) says why the
stand-in can't tell. Stremio's style applies to every element, ours too, so look at the pictures in `target/ui/` after changing how something looks.

With the real app, sealed off from the computer's own Stremio, its profile and its ports, as `check.sh` shows. `./check release 'real-linux-*'` runs
them all, except `profile.mjs` and what has the original:

```
# Nothing of the computer is reachable. First, every time.
interop/native/run.sh bash $PWD/interop/native/check.sh
# A film: what both sides do, copying, links, the screen, reloading, closing Stremio, and our program dying.
LIMIT=580 interop/native/film.sh
# Two apps in one room, and a subtitle that goes from one to the other: SUBTITLES.md. With Ana or Bruno, one has the whole program.
interop/native/subtitles.sh
# Next to others: the ports, the proxy, the streaming server.
LIMIT=580 WT_NATIVE_DIR=/tmp/x interop/native/beside/run.sh ports.mjs
# Two streaming servers and their folders.
WT_NATIVE_DIR=/tmp/x interop/native/beside/run.sh folder.mjs
# Two Stremios and one profile.
LIMIT=900 WT_NATIVE_DIR=/tmp/x interop/native/beside/run.sh profile.mjs
# The original and ours, each with a room and people in it, whichever is there first. `interop/side-by-side.sh` builds the original.
WT_NATIVE_DIR=/tmp/x interop/native/beside/original.sh
# The whole program: a room from the panel, the switch, the invite, leaving, closing Stremio, `quit`. The tunnel is a stand-in.
interop/native/app.sh
# The whole program in rooms with others: see "The whole program" in INTEROP.md.
interop/native/proof.sh
```

On Windows' side, `interop/windows/link.sh` does with the real Stremio 5 what `film.sh` does with this app: [WINDOWS.md](WINDOWS.md#stremio-5-itself).

For the four in `beside` the folder needs a film, `film.mp4`, of at least four minutes (H.264), and `server.js`, the streaming server the original
installs: `https://dl.strem.io/server/v4.20.12/desktop/server.js`. Neither goes in the repository. All of them end with an error if something
is wrong, except `profile.mjs`, which only shows what is lost.

`ports.mjs` passed on 2026-12-29: ours alone, with the original's streaming server or another Stremio there first, with either of them opened
later, with a film from an `https` address, and with bad requests to the proxy. Each time ours played, and whoever used 11470 did not lose
one answer when ours came and went.

`original.sh` passed on 2026-12-29. The original finds a stand-in for Stremio's page at port 9333, so it opens no Stremio of its own, and its
service is one more real streaming server. The tunnel and the network at home are stand-ins too: `cloudflared` only says an address, and
`lan.py` is there because the original refuses an invite to `127.0.0.1`.

`profile.mjs` shows what gets lost when two Stremios are open. Stremio keeps two blocks in memory, `library_recent`/`library` (with how far
each film got) and `profile` (login, add-ons and settings), and each save writes the whole block from memory. How far a film got is saved
every three minutes and on leaving the player. With an account, the app asks for library and add-ons at start and whenever its window gets
the focus, and merges the library by date (read in its source, not tested).

`folder.mjs` runs two real streaming servers, with a torrent made for the test and a limit of 10 MB. First with one folder, to show what
happens: opening a film in ours deletes the one the other server is playing, and each server writes its settings over the other's. Then
with a folder of our own, and there it ends with an error if anything of the other server changes. A server cleans its folder when it
opens a torrent: beyond the limit it deletes the files read longest ago, whole, except those of torrents that are open in it.

## What was set aside

| Route | Why not |
|---|---|
| WebKit's inspector (`--dev` + `WEBKIT_INSPECTOR_SERVER`), used by the .NET version's Linux work | Works, but opens an inspector window that has to be closed, leaves a debugging port open to every local program, and `--dev` turns off the streaming server's protection against websites unless that is undone too. Keep as the fallback if the route above ever breaks. |
| A fork of the app (GPL-3.0) | A second Stremio to install, build with the GNOME SDK and keep up to date. |
| `--url` with a page of ours on another port | Clean, but another address: a second login and separate settings. |

## Rules for the launcher

- Never close a Stremio, never wait for one to close, and never take port 11470. If a Stremio app is open at the start, say once that the
  two share one profile.
- Started from its usual icon, Stremio is untouched. The one thing of ours in its data is the folder for our server, and `stremiowt-rs uninstall
  --everything` removes it.
- Whatever goes wrong in our lines, Stremio starts and works.

## Not tested yet

- **Stremio through the real `flatpak run`.** One sandbox does not start inside another, so in the tests a small script stands in for it and
  starts the real app with the same options and variables. The options were tried with a plain runtime in place of Stremio (Flatpak 1.16.6):
  the variables arrive, there is no session bus inside, and the secret is on no command line.
- A real profile with a login, a film from a real torrent, a room with an original StremioWT client, the chat over the video, hardware decoding,
  and other distributions.
- The screen lock of a real desktop. GNOME's own service for it runs in the sandbox, and was asked and let go as it should.
- Accents typed in the chat, the dark theme and the mouse pointer. They may depend on the session bus.
- **On Windows: a person without administrator rights**, which is the usual case. For Wine every program is one of an administrator,
  so there our link goes through the policy. The variable for everybody else is only covered by tests with a stand-in for Stremio. It is what the
  original uses too.
- **On Windows: a real PC**: see [what passing under Wine means](WINDOWS.md#what-passing-there-means). One thing to look at there: nobody keeps the
  page transparent after our program has died. Under Wine the film stays to be seen, but the page is in no picture there, with or without us.
