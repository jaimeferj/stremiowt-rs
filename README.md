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
- [docs/WINDOWS.md](docs/WINDOWS.md): building and testing for Windows, from Linux
- [docs/adr](docs/adr/README.md): what has been decided, why and by whom

It has no telemetry, no updater, and contacts none of the original author's servers unless you set one up.

## Build

```
cargo test --workspace
windows/cargo.sh            the same for Windows, in a container
```

## Licence

MIT. It includes code ported from StremioWT, (c) 2026 ilyasb2; see [LICENSE](LICENSE) and [NOTICE](NOTICE).
