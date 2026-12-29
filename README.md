# stremiowt-rs

Watch Stremio together on Linux, in your normal Stremio app. This is a Rust version of
[Stremio Watch Together](https://github.com/ilysay/stremio-watch-together) (StremioWT). It speaks the same protocol
(3.6), so friends on StremioWT 4.2.x for Windows, Mac, Linux or Android can share a room with you.

**Not usable yet.** The room side is being built and tested against the original; the link to the Stremio app comes next.

- [docs/PROTOCOL.md](docs/PROTOCOL.md): what goes over the wire
- [docs/VERTICALS.md](docs/VERTICALS.md): how the code is split
- [docs/INTEROP.md](docs/INTEROP.md): how it is tested against the original
- [docs/STREMIO.md](docs/STREMIO.md): how it reaches the Stremio app
- [docs/APP.md](docs/APP.md): the program itself
- [docs/SUBTITLES.md](docs/SUBTITLES.md): one person's subtitle for everyone in the room
- [docs/SIDE-BY-SIDE.md](docs/SIDE-BY-SIDE.md): what it uses on a computer that also has StremioWT
- [docs/WINDOWS.md](docs/WINDOWS.md): building and testing for Windows, from Linux
- [docs/adr](docs/adr/README.md): what has been decided, why and by whom

## What it contacts

No telemetry, no install id, no bug reports, no updater. Nothing is sent to the original author's servers: their addresses
are not in the code, and tests fail if one appears.

These are all the outside services. Each of them sees your IP address, as any server does.

| Service | When | What it gets |
|---|---|---|
| `github.com`, which redirects to `release-assets.githubusercontent.com` | the first time you host a room over the Internet, if `cloudflared` is not in the data folder | a request for Cloudflare's tunnel program |
| `*.trycloudflare.com` | while you host over the Internet, or are in such a room | everything in the room passes through Cloudflare: names, chat, ratings, what you watch and where you are in it, stream addresses, and the text of [a subtitle that someone shares](docs/SUBTITLES.md), if others do not have it |
| `*.argotunnel.com` | while you host over the Internet; `cloudflared` contacts it | the same, from the host's side |
| `sentry.io` | when `cloudflared` fails; it has no option against it | Cloudflare's own error report about `cloudflared` |
| `v3-cinemeta.strem.io` | when the roulette is used | which genres, years and films it asks for. It is Stremio's catalogue |
| `*.giphy.com`, `*.tenor.com` | when a GIF is shown in the chat; Stremio's page loads it | which GIF |
| `www.youtube.com` | when you ask for a trailer; it opens in your browser | which trailer |
| `*.stremio.com` | never by itself: a message names its download page | |
| `web.stremio.com` | when Stremio is open: it is the app's own page, and the app loads it with or without us | nothing from us |

- **Film posters** in the roulette and the room's list are loaded from the address that comes with the film. In a room, that
  address can come from someone else in it.
- **On a local network** there is no tunnel: guests talk to the host directly.
- **Short codes and GIF search are off.** Both need a server, none is built in, and without one they send nothing. If you set
  one, short codes send it the room's address and code, and GIF search what you type.
- What Stremio and its add-ons contact is up to them.

`crates/wt-privacy` checks this with `cargo test`: it reads the code we ship, and runs a host and a guest without a network
to see whom they try to reach. That part needs Linux, `bwrap` and `strace`.

## Build

```
cargo test --workspace
windows/cargo.sh            the same for Windows, in a container
```

## Licence

MIT. It includes code ported from StremioWT, (c) 2026 ilyasb2; see [LICENSE](LICENSE) and [NOTICE](NOTICE).
