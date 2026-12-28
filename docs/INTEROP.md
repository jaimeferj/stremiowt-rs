# Tests against the original

"Identical" is shown by running the original C# code, not by reading it. .NET 9 SDK needed (`dotnet` or `~/.dotnet/dotnet`).

```
interop/fetch-upstream.sh      # the original's source, at the pinned commit, in interop/upstream/
interop/golden.sh              # vectors from its JSON code, on .NET 9 and on .NET Framework (Windows) → crates/wt-protocol/tests/golden/
interop/relay.sh               # both relays side by side, 2 min; --record → crates/wt-relay/tests/golden/
interop/rooms.sh               # both programs in the same rooms, 3 min for each mix; see "Rooms"
```

## Rules

1. **Someone may be watching a film on this machine.** Never use ports 9333, 11470 or 8787 of the host, never stop
   processes by name, never open a real Stremio profile. Everything that runs the original code runs without a network:

   ```
   bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --die-with-parent <command>
   ```

   Inside, only `127.0.0.1` exists and it is empty, so any port is free, 9333 included. Prove it first: in the sandbox,
   `ip -brief addr` lists `lo` alone. A test must refuse to start when it sees another interface.
   `interop/dotnet/Sealed.cs` does that for every C# program, and `wt-privacy` checks the scripts.
2. **No traffic to the original author's servers.** Set `Program.Config["telemetry"] = false` before anything else in any
   C# program, and give it its own `XDG_DATA_HOME`. The sandbox stops what is left.
3. The original's `Session` needs Stremio. It gets a **fake page**: a small DevTools server on 127.0.0.1:9333, inside the
   sandbox. `StremioApp.FindPageWsUrl` finds it, so nothing is started or stopped. With several sessions in one sandbox, each
   has its own page on its own port; see "Rooms".
4. Upstream source is fetched, never committed. Our C# programs in `interop/dotnet/` compile it from there.

## What has to be shown for stage 1

- Relay: the same bytes from both relays for the same requests, refusals and races included.
- C# host with Rust guests, and Rust host with C# guests: every message type of `PROTOCOL.md`, both ways.
- Wrong version, full room, flood, oversized body, host-only types from a guest.
- Host controls, in both directions: with it off, a guest's `open`, `play`, `pause` and `seek` reach the host's page; with it
  on they do not; and again after each switch during one session. Someone who joins while it is on is told.

## Rooms

`interop/rooms.sh` puts people in a room, each with the original or with ours, does things in their Stremio or in their
window, and checks what every other page and window is told.

```
interop/rooms.sh                      # the original on every side: the reference
interop/rooms.sh cs,rs rs,cs rs       # host first; the last one stands for everyone after
interop/rooms.sh --list               # the scenarios
interop/rooms.sh --only host_controls cs,rs
```

It ends with a count, and with 1 if something failed. `interop/out/rooms/<mix>/<scenario>/transcript.txt` has every message
between everyone, with times. `--jobs N` runs N scenarios at once (6); most of the time goes in waiting.

Each person has:

- **A page** (`script.rs`, `page.rs`): what `inject.js` does as far as a session can tell, written from reading it. It
  has the script's own rules, such as not repeating what came from the room. The original gets it over DevTools
  (`devtools.rs`), ours as a `wt_ports::Page` (`direct.rs`).
- **A program**: the original's `Session` and `Relay` in `interop/dotnet/session`, which takes orders on stdin and tells on
  stdout what its window would show, or our crates, in the runner itself.
- **A tap** (`tap.rs`) between them and the relay. It writes down both directions and can break the line.

`mocks.rs` plays the film catalogue, the GIF search, short codes and Stremio's streaming server. `scenarios/` is what
people do; an expectation is JSON text in which `*` is any value and `…` any rest.

**One sandbox is enough.** Every original wants its page on 9333, but it asks for everything through `Program.Http`. The
program replaces the handler inside that with its own, which sends 9333 to its person's page, 11470, the catalogue and
the author's server to the mocks, and refuses the rest. The page's answer gives the address of its WebSocket, so that
needs nothing. A refused address fails the scenario.

Things that look like a failure and are not:

- Two chat messages of one person within 700 ms: the second is lost. The program's own ("Mon Stremio s'est fermé…") count.
- `need-sync` has no answer while the host's own player is loading. The `go` that follows puts everyone in place.
- The host reads its page for the 5 s `sync` while a `go` is on its way there, and tells everyone `paused: true` right
  after it. The guests stop until the next `sync`. Both programs can do it.
- On a very busy machine the original's own messages overtake each other, each being a request of its own. If `buffer off`
  arrives before `buffer on`, the host waits for that person for good.
- The original writes some numbers on screen as the system does, not as its language does. The rooms run in French.
