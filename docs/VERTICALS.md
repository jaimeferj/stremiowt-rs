# Who builds what

Each part is one crate, built on its own branch. The traits in `wt-ports` and the messages in `wt-protocol` are
shared: **before changing either**, or any public signature another crate uses, look whether another open branch changes it too.
Inside a crate, everything is up to whoever builds it.

| Crate | Does | From the original |
|---|---|---|
| `wt-protocol` | values, JSON as .NET writes it, message shapes | `Json.cs` |
| `wt-ports` | traits and events between crates | |
| `wt-relay` | the room server | `src/Network/Relay.cs` |
| `wt-fast` | what our own programs speak to each other: header, frames, clock, WebSocket; see `FAST.md` | |
| `wt-session` | polling, posting, waiting, chat, shells, slow torrents, Stremio closing | `src/Session/` minus roulette, `src/Chat/Chat.cs` |
| `wt-roulette` | draw, votes, vetoes, list, tastes, catalogue, history | `Session.Roulette*.cs`, `src/Roulette/`, history in `src/Journal/Journal.cs` |
| `wt-invite` | invites, short codes, LAN address, tunnel, opening a room | `src/Invite.cs`, `src/Rooms.cs`, `src/Network/Tunnel.cs` |
| `wt-direct` | direct connections to the computer that runs the relay, without the tunnel; see `DIRECT.md` | |
| `wt-i18n` | the texts, 15 languages | `src/Localization/L.cs` |
| `wt-interop` | fake page, scenarios, C# programs in `interop/dotnet/` | |
| `wt-bench` | tests only: what a room costs on the network, and what each message costs; see `BENCH.md` | |
| `wt-privacy` | tests only: whom the app may contact, and that it contacts nobody else | |
| `wt-stremio` | starts the Stremio app, puts the script in its page | `src/Stremio/`; see `STREMIO.md` |
| `wt-call` | calls: the program `stremiowt-rs-call`, apart from the others and with a lock file of its own; see `CALLS.md` | |
| `wt-install` | puts the program in its place, and takes it away again | |
| `wt-app` | the program, `stremiowt-rs` | `src/UI/MainForm*.cs`, `src/Program.cs`; see `APP.md` |

Code taken from Stremio's own Linux app is GPL-3.0-only and
goes in a crate of its own; nothing in the table above may depend on it.

## Rules

- Read `PROTOCOL.md`, then the original source of your part (`interop/fetch-upstream.sh`). Port behaviour, odd cases
  included; do not improve the protocol. Where the original has a bug that shows on the wire, keep it and say so in a comment.
- Tests that run the original follow `INTEROP.md`, and run only when somebody asks. Unit tests use a local server or `tokio::time::pause`, never the real
  Internet, Stremio, or ports 8787, 9333 and 11470.
- Build messages with `wt_protocol::room` and `::page`. Look fields up with `Msg`, never with serde.
- An outside address goes in `SERVICES` (`wt-privacy`) and in the README, with its reason. Never one of the original author's.
  A new crate gets a role in `wt-privacy/tests/sources.rs`; one that can reach a network also a part in `network.rs`.
- Files, folders, ports, links and locks get names of our own, never one of the original's: people have both programs. `SIDE-BY-SIDE.md`
  has the list, and a test in `wt-privacy` checks it.
- Versions go in the root `Cargo.toml`. Prefer what is there to a new dependency.
- `./check edit NAME` while you work and `./check commit` before a commit or review. GitHub runs `./check pr` on the ready pull request; see `TESTS.md`.
- Comments and commits in English, short; a comment says why, not what. User-facing texts go through `wt-i18n`, keyed by the
  original French.
- Host controls are off by default. See section 4 of `PROTOCOL.md`.
- **The host is a role; the relay is a place.** Today they are always on the same computer, but the role can be passed to
  someone else during a session ([how](adr/pass-the-host.md)). Read it where it is kept (`RoomPort::is_host`, `RoomState::is_host`) each time it matters. What depends on
  the relay running here (the tunnel, the invite, closing the room) must not ask who the host is.
