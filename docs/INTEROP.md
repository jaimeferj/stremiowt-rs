# Tests against the original

"Identical" is shown by running the original C# code, not by reading it. .NET 9 SDK needed (`dotnet` or `~/.dotnet/dotnet`).

```
interop/fetch-upstream.sh      # the original's source, at the pinned commit, in interop/upstream/
interop/golden.sh              # vectors from its JSON code, on .NET 9 and on .NET Framework (Windows) → crates/wt-protocol/tests/golden/
interop/relay.sh               # both relays side by side, 2 min; --record → crates/wt-relay/tests/golden/
interop/windows/room.sh        # its real Windows program in a room, under Wine; see "On Windows"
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
   sandbox. `StremioApp.FindPageWsUrl` finds it, so nothing is started or stopped.
4. Upstream source is fetched, never committed. Our C# programs in `interop/dotnet/` compile it from there.

The Windows program runs in containers instead, under the same rules: see "On Windows".

## What has to be shown for stage 1

- Relay: the same bytes from both relays for the same requests, refusals and races included.
- C# host with Rust guests, and Rust host with C# guests: every message type of `PROTOCOL.md`, both ways.
- Wrong version, full room, flood, oversized body, host-only types from a guest.
- Host controls, in both directions: with it off, a guest's `open`, `play`, `pause` and `seek` reach the host's page; with it
  on they do not; and again after each switch during one session. Someone who joins while it is on is told.

## On Windows

`interop/windows/room.sh` builds the original's `StremioWT.exe` (.NET Framework 4.8) from the pinned source and runs it under Wine. Needs
Docker and the .NET SDK. The first time makes an image of 5.8 GB on top of the one of `windows/cargo.sh`; then a room takes 15 s.

```
interop/windows/room.sh                    # it hosts and a second one joins; checks that they see and hear each other
interop/windows/room.sh guest COMMAND…     # it hosts and COMMAND joins, with the invite in $INVITE
interop/windows/room.sh host COMMAND…      # COMMAND hosts, says "INVITE WT-…" on a line, and the original joins
```

- **COMMAND runs in a container like the original's**, from the root of the repository. For ours on Windows: `windows/cargo.sh build …`, then
  `wine target/windows/x86_64-pc-windows-gnu/debug/….exe`. For ours on Linux, add `--target x86_64-unknown-linux-gnu` and run the file as it
  is; a program built outside may want a newer Linux than the container's. Its result is the script's.
- **What everyone said** stays in `interop/out/windows/host.log` and `guest.log`, with the original's own log at the end.
- **Each PC is a container with its own `127.0.0.1`**, so each has its own port 9333, with a stand-in for Stremio's page (`page.py`).
- **The network between them leads nowhere**, not even to this machine, where a real room may be open. Before the original starts, `pc.sh`
  checks that there is no router, that the Internet does not answer and that its author's servers have no address, and refuses otherwise.
- **The invite needs the host's own address.** Without a router, the original offers `127.0.0.1`, and as a guest it refuses that. The script
  puts the right address in, also when COMMAND is the host.

What it does not show:

- **Microsoft's .NET.** This is Wine Mono, with a JSON writer of its own. A difference in the JSON may be Wine Mono's: check it against
  `crates/wt-protocol/tests/golden/netfx.tsv` first.
- **A film.** The stand-in page answers, but nothing plays in it. No `play`, `pause` or `seek` has been tried.
- **Its window.** These are the original's test modes. The normal window stopped at start, because the container has no fonts; nobody has
  tried again with them.
- **The tunnel**, a real Stremio, and anything else that Wine cannot show ([WINDOWS.md](WINDOWS.md)).
