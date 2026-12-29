# The link to Stremio for Linux

How stremiowt-rs reaches the page inside the Stremio app from Flathub (`com.stremio.Stremio`, GTK + WebKitGTK), and why this way.
Checked on 2026-12-28 with version 1.3.1 and the app's source at `1b6d262`.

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

`stremiowt-rs` starts the stock app with two additions:

- `--url http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/?wt=1`, the usual address with a mark;
- `NODE_OPTIONS=--import=data:text/javascript,…`, a few lines that run inside the app's server. For the marked address only, they add
  `<script src="http://127.0.0.1:<our port>/<secret>/page.js">` as the first element of the page's `<head>`. They remove the mark before the
  server handles the request, so Stremio's site never sees it.

The script then talks to stremiowt-rs over a WebSocket on `127.0.0.1`, with the secret in the address and the origin checked.

Seen working in the sealed sandbox (`interop/native/probe.mjs`): the script runs before Stremio's, with `chrome.webview` already there; the
address, and so the login, is the usual one; it comes back after a reload; a 3 MB answer passes; no other window opens.

Why the mark: Stremio Web has a service worker that can answer for the plain address from its cache, without our tag. A query it does not
know goes to the server. (None was registered in the sandbox, so this case has not been seen for real.)

## The route next to another Stremio

[The decision](adr/own-stremio-next-to-others.md): ours always opens, whatever has port 11470, and never takes that port. It is the same
app and the same profile, with three more additions:

- **No session bus**, so it does not hand over to a Stremio that is open. `DBUS_SESSION_BUS_ADDRESS=disabled:` in the sandbox;
  `flatpak run --no-session-bus` should do the same and has not been run.
- **A proxy for this app only**: `GIO_USE_PROXY_RESOLVER=libproxy`, `http_proxy=http://127.0.0.1:<port>` and `https_proxy=direct://`.
  WebKit, mpv and the server's ffmpeg use it. The names must be in lower case.
- **More lines in the server** (`NODE_OPTIONS`). It listens on any free port instead of 11470. The proxy, on 127.0.0.1 inside that same
  process, answers for `127.0.0.1:11470` by giving the request to the server. What the server itself asks 11470 goes to itself too.
- **A folder for that server.** The same lines set `APP_PATH` to `$XDG_DATA_HOME/stremiowt-rs` before the server reads it. That is
  `~/.var/app/com.stremio.Stremio/data/stremiowt-rs` outside Flatpak, and the server puts `server-settings.json` and `stremio-cache` there.
  The first time, they copy the person's `~/.stremio-server/server-settings.json` without `appPath` and the `cacheRoot…` keys, which say
  where that server keeps its films.

So the page keeps its address, and with it the login. `interop/native/beside/proxy.mjs` is the version that the tests use.

What the proxy has to do:

- Accept whole `http://` and `ws://` addresses, and `CONNECT`. WebKit does not use `CONNECT` for WebSockets; mpv does for `https`.
- Answer 400 to a path, and to `127.0.0.1:11470` when `Host` says something else. A website can only ask for paths, so it gets nothing.
  `Origin` passes unchanged, so Stremio's own guard against other sites sees what it always saw.
- Never throw. It runs in Stremio's server, and an error that nobody catches ends it.
- Pass other requests on to the proxy the computer already had. Not written yet.

### The tests

With the real app, sealed as always. The folder needs a film, `film.mp4`, of at least 30 seconds (H.264), and `server.js`, the streaming
server the original installs: `https://dl.strem.io/server/v4.20.12/desktop/server.js`. Neither goes in the repository.

```
LIMIT=580 WT_NATIVE_DIR=/tmp/x interop/native/run.sh node $PWD/interop/native/beside/ports.mjs
LIMIT=580 WT_NATIVE_DIR=/tmp/x interop/native/run.sh node $PWD/interop/native/beside/profile.mjs
LIMIT=580 WT_NATIVE_DIR=/tmp/x interop/native/run.sh node $PWD/interop/native/beside/folder.mjs
```

`WT_NATIVE_DIR=/tmp/x interop/native/app.sh` runs the whole program with the real app: a room from the panel, the switch, the invite,
leaving, closing Stremio, and `quit`. It needs neither of those two files. The tunnel is a stand-in.

`ports.mjs` ends with an error if something is wrong. On 2026-12-29 all of it passed: ours alone, with the original's streaming server or
another Stremio there first, with either of them opened later, with a film from an `https` address, and with bad requests to the proxy.
Each time ours played, and whoever used 11470 did not lose one answer when ours came and went.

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

## What the page script has to know

- `inject.js` recognises Stremio 5 by its host name, which is `127.0.0.1` here. It must also accept the proxied address.
- The app never sends `mpv-event-video-ready`. The video is ready once mpv gives a duration and a position.
- The app reports its errors as `mpv-event-ended` with a `reason` and an `error`.
- `mpv-command` arguments must all be strings, and one message is one JSON text.

## Rules for the launcher

- Never close a Stremio, never wait for one to close, and never take port 11470. If a Stremio app is open at the start, say once that the
  two share one profile.
- Without the session bus the app cannot keep the screen on or open links in the browser. The launcher does both, and keeps the screen on
  only while a film plays.
- Started from its usual icon, Stremio is untouched: nothing is installed in it or written to its profile.

## Not tested yet

The chat over the video, a film from a real torrent, a room with an original StremioWT client, hardware decoding, other distributions, and a real
profile with a login. Guests acting on a Linux host have not been tested either: see "host controls" in [PROTOCOL.md](PROTOCOL.md).
