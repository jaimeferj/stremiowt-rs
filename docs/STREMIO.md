# The link to Stremio for Linux

How stremiowt-rs reaches the page inside the Stremio app from Flathub (`com.stremio.Stremio`, GTK + WebKitGTK), and why this way.
Checked on 2026-12-28 with version 1.3.1 and the app's source at `1b6d262`.

## How the app works

- It starts its own streaming server (`node server.js`, port 11470), then opens
  `http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/`: Stremio Web, served by that local server. The login and the settings
  belong to that address, so anything served from another port starts without them.
- `preload.js` creates `window.chrome.webview`, the channel to mpv, before the page's own scripts.
- One instance at a time. Launching it again only brings the open one to the front, and options given then are ignored.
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

- Stremio must be closed first. If it is open (port 11470 answers, or `com.stremio.Stremio` is on the session bus), say so and offer to
  restart it. Close it only when the person agrees, and through its own `quit` action, never by killing a process.
- Started from its usual icon, Stremio is untouched: nothing is installed in it or written to its profile.

## Not tested yet

A film playing, the chat over the video, a room with an original StremioWT client, hardware decoding, other distributions, and a real
profile with a login. Guests acting on a Linux host have not been tested either: see "host controls" in [PROTOCOL.md](PROTOCOL.md).
