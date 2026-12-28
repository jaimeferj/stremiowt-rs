# Tests against the original

"Identical" is shown by running the original C# code, not by reading it. .NET 9 SDK needed (`dotnet` or `~/.dotnet/dotnet`).

```
interop/fetch-upstream.sh      # the original's source, at the pinned commit, in interop/upstream/
interop/golden.sh              # vectors from its JSON code, on .NET 9 and on .NET Framework (Windows) → crates/wt-protocol/tests/golden/
interop/invite.sh              # what its PC app makes and reads as an invite → crates/wt-invite/tests/golden/
interop/android.sh             # the same invites, read by its Android app's code; needs a JDK, downloads Android's classes
interop/relay.sh               # both relays side by side, 2 min; --record → crates/wt-relay/tests/golden/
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

## What has to be shown for stage 1

- Relay: the same bytes from both relays for the same requests, refusals and races included.
- C# host with Rust guests, and Rust host with C# guests: every message type of `PROTOCOL.md`, both ways.
- Wrong version, full room, flood, oversized body, host-only types from a guest.
- Host controls, in both directions: with it off, a guest's `open`, `play`, `pause` and `seek` reach the host's page; with it
  on they do not; and again after each switch during one session. Someone who joins while it is on is told.
