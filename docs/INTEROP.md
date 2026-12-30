# Tests against the original

"Identical" is shown by running the original C# code, not by reading it. .NET 9 SDK needed (`dotnet` or `~/.dotnet/dotnet`).
Nothing here with the original's code runs by itself: [ask for it](TESTS.md#with-the-originals-code) when you have a reason.

```
interop/fetch-upstream.sh      # the original's source, at the pinned commit, in interop/upstream/
interop/golden.sh              # vectors from its JSON code, on .NET 9 and on .NET Framework (Windows) → crates/wt-protocol/tests/golden/
interop/invite.sh              # what its PC app makes and reads as an invite → crates/wt-invite/tests/golden/
interop/android.sh             # the same invites, read by its Android app's code; needs a JDK, downloads Android's classes
interop/relay.sh               # both relays side by side, 2 min; --record → crates/wt-relay/tests/golden/
interop/rooms.sh               # both programs in the same rooms, minutes for each mix, and only ours in seconds; see "Rooms"
interop/windows/room.sh        # its real Windows program in a room, under Wine; see "On Windows"
interop/side-by-side.sh        # its real Linux program and ours installed on one computer, under a minute; see "Next to each other"
cargo test -p wt-privacy --test rooms -- --ignored   # our rooms again, and whom they try to reach: nobody, 80 s
```

`interop/performance.sh` and `interop/evening.sh` compare nothing with the original: they measure [what our program costs the computer](PERFORMANCE.md) and
see [that the whole of it works](TESTS.md).

`interop/native/run.sh` is something else: it runs the real Stremio app for Linux, sealed off from this computer, to test
[our link to it](STREMIO.md). `interop/native/proof.sh` puts both together: see "The whole program".

## Rules

1. **Someone may be watching a film on this machine.** Never use ports 9333, 11470 or 8787 of the host, never stop
   processes by name, never open a real Stremio profile. Everything that runs the original code runs without a network:

   ```
   interop/sandbox.sh <command>
   ```

   Inside, only `127.0.0.1` exists and it is empty, so any port is free, 9333 included. It is `bwrap --unshare-net` and one
   thing more: `/run` is hidden, because `systemd-resolved` listens there on a file socket, which needs no network, and would
   look up names outside. The script proves both before it starts the command; any other sandbox has to do the same.
   `interop/home-network.sh` does, for our own program where it needs an address in a home network; nothing of the original runs there.
   A test must refuse to start when it sees another interface.
   `interop/dotnet/Sealed.cs` does that for every C# program, and `wt-privacy` checks the scripts.
2. **No traffic to the original author's servers.** Set `Program.Config["telemetry"] = false` before anything else in any
   C# program, and give it its own `XDG_DATA_HOME`. The sandbox stops what is left.
3. The original's `Session` needs Stremio. It gets a **fake page**: a small DevTools server on 127.0.0.1:9333, inside the
   sandbox. `StremioApp.FindPageWsUrl` finds it, so nothing is started or stopped. With several sessions in one sandbox, each
   has its own page on its own port; see "Rooms".
4. Upstream source is fetched, never committed. Our C# programs in `interop/dotnet/` compile it from there.

The Windows program runs in containers instead, under the same rules: see "On Windows".

## What has to be shown for stage 1

- Relay: the same bytes from both relays for the same requests, refusals and races included.
- C# host with Rust guests, and Rust host with C# guests: every message type of `PROTOCOL.md`, both ways.
- Wrong version, full room, flood, oversized body, host-only types from a guest.
- Host controls, in both directions: with it off, a guest's `open`, `play`, `pause` and `seek` reach the host's page; with it
  on they do not; and again after each switch during one session. Someone who joins while it is on is told.

## The whole program

`interop/native/proof.sh` starts our release program as a person would, with the real Stremio for Linux and a film that plays,
and puts it in a room with the original, or with another of ours. It has to pass
[before a release, and not before a merge](adr/real-stremio-only-for-a-release.md). `./check release` runs the rooms with only our program.

```
interop/native/proof.sh               # all three rooms, about four minutes each
interop/native/proof.sh host          # ours hosts, the original is the guest
interop/native/proof.sh guest         # the original hosts, ours is the guest
interop/native/proof.sh both          # two of ours, each with a real Stremio
interop/native/proof.sh requests      # the same two, where no WebSocket gets through; only when asked for
interop/native/proof.sh pass          # the same two pass the role of the host on and back in the middle of a film; only when asked for
interop/native/proof.sh numbers       # what we cost, and how far apart a film is: half an hour
interop/native/proof.sh apart         # how close three of ours stay after what a person does: six minutes
interop/windows/proof.sh              # six rooms with ours on Windows: with the original, and with ours on Linux
```

- **Everybody has a computer of their own**, without a network: ours in the sandbox of `run.sh`, the original in
  `interop/sandbox.sh`. File sockets stand in for the tunnel (`proof/net.mjs`), so neither the tunnel nor TLS is shown here.
- **A Windows PC** is the container of `interop/windows/stremio.sh`, with the real Stremio 5 under Wine. The original in those rooms is the same as
  in the others, on Linux: see "On Windows" for its own Windows program.
- **The way they talk is judged too**: two of ours over one stream of the [fast protocol](FAST.md) all the time, or in its
  numbered requests where no stream gets through; and in the room of an original, our guest tries no stream and numbers nothing.
- **Our person has a mouse and a keyboard**, and nothing else: "Host a room", the invite typed letter by letter, space, the
  arrow, a click on the seek bar, `T` and a line of chat, the switch for "Host controls". Only a film that is not the next
  episode is opened by its address.
- **The original's person** (`crates/wt-interop/src/bin/original.rs`) is one from "Rooms", with orders from outside.
- **After each act both players are judged** (`proof/proof.mjs`), over six seconds and with what mpv itself says: exactly the
  changes that were meant, once; no jump; the same place in the film; and nothing told back to the room by who followed. If a
  step is wrong, everything that both said since then is printed, and `log.txt` always has all of it.
- **`numbers`** (`proof/numbers.mjs`) plays a film of four minutes in full HD, from its start to its end: Stremio alone and
  Stremio with ours, twice each and in turns, and then two of ours together, into the next episode. mpv counts the pictures, the
  kernel the time and memory of every program. Only for a computer that does nothing else. The sound is decoded, but not heard.
- **`apart`** (`proof/apart.mjs`) puts three of ours in a room, and two of them out of place on purpose. Then it looks at how far
  apart every two of them are, guests with each other too, and at mpv's own speed after a correction that something ended: leaving
  the room, the next episode, a page that loads again, our program killed ([why](adr/stay-close.md)).

## Rooms

`interop/rooms.sh` puts people in a room, each with the original or with ours, does things in their Stremio or in their
window, and checks what every other page and window is told.

```
interop/slot.sh interop/rooms.sh              # the original on every side: the reference
interop/slot.sh interop/rooms.sh cs,rs rs,cs  # host first; the last one stands for everyone after
interop/slot.sh interop/rooms.sh cs,rs/chat   # of that mix, only this scenario
interop/rooms.sh rs rp                        # only ours, half a minute for both; in rp no WebSocket gets through
interop/rooms.sh --list                       # the scenarios
interop/rooms.sh --only host_controls cs,rs
interop/slot.sh interop/rooms.sh rs,cs,rs     # an original between two of ours, for what only ours have
```

It ends with a count, and with 1 if something failed. `interop/out/rooms/<mix>/<scenario>/transcript.txt` has every message
between everyone, with times. With an original in the room, most of the time goes in waiting, and `--jobs N` runs N
scenarios at once: 4 if you don't say, 16 in `./check`. More than one such room is refused outside `interop/slot.sh`, because they keep the whole computer busy:
see [local checks](TESTS.md#local-checks).

**Where everyone runs ours, the time is made up** (`made_up.rs`): it jumps ahead as soon as nobody has anything left to
do. Such a mix takes one core and no .NET, and a busy computer changes nothing in it. It cannot show what depends on real
time: two threads that get in each other's way, work that takes long, a line that loses packets. `--real-time` plays the
same rooms on real threads.

Which way messages go is decided as in real rooms, so the mix says what is tested:

| Mix | |
|---|---|
| `cs`, `cs,rs`, `rs,cs` | everything over 3.6 |
| `rs` | everyone on a stream of the [fast protocol](FAST.md) |
| `rp` | everyone on its other way: polls with numbers |
| `rs,rs,cs` | both protocols in one room |

Each person has:

- **A page** (`script.rs`, `page.rs`): what `inject.js` does as far as a session can tell, written from reading it. It
  has the script's own rules, such as not repeating what came from the room. The original gets it over DevTools
  (`devtools.rs`), ours as a `wt_ports::Page` (`direct.rs`).
- **A program**: the original's `Session` and `Relay` in `interop/dotnet/session`, which takes orders on stdin and tells on
  stdout what its window would show, or our crates, in the runner itself.
- **A tap** (`tap.rs`) between them and the relay. It writes down both directions, over a stream too, and can break the
  line, make it longer, or break a stream after any number of bytes.

`mocks.rs` plays the film catalogue, the GIF search, short codes and Stremio's streaming server. `scenarios/` is what
people do; an expectation is JSON text in which `*` is any value and `…` any rest.

**One sandbox is enough.** Every original wants its page on 9333, but it asks for everything through `Program.Http`. The
program replaces the handler inside that with its own, which sends 9333 to its person's page, 11470, the catalogue and
the author's server to the mocks, and refuses the rest. The page's answer gives the address of its WebSocket, so that
needs nothing. A refused address fails the scenario.

`scenarios/fast.rs` has what only the fast protocol needs: an original relay answers the same with our header as
without it, a guest on a stream gets round neither the flood limit nor the host-only types, and nothing is lost, doubled
or out of order when streams break. The rules themselves are one function for both ways (`flood` and `host_only` in
`scenarios/relay.rs`). Where a scenario expects something else of two programs of ours (`Person::fast`), it says why.

`mpv_makes_a_reserve` checks both ways a Stremio 5 guest can go on after a stall. Our page, like Stremio Web, sends
progress and its position, also to an original host. The original's mpv page sends neither. The stand-in is told how much
is loaded. For the real page script with a line slower than the film, see `wt-stremio`'s `reserve` tests.

Things that look like a failure and are not:

- Two chat messages of one person within 700 ms: the second is lost. The program's own ("Mon Stremio s'est fermé…", and on
  Windows its greeting in the test modes) count.
- `need-sync` has no answer while the host's own player is loading. The `go` that follows puts everyone in place.
- The original as the host reads its page for a `sync` while a `go` is on its way there, and tells everyone `paused: true`
  right after it. The guests stop until the next `sync`. Ours does not do that.
- While the original as the host loads, its `sync` says `paused: false`, and the guests play on without it. Ours says
  `paused: true` ([why](adr/paused-while-the-host-loads.md)).
- On a very busy machine the original's own messages overtake each other, each being a request of its own. If `buffer off`
  arrives before `buffer on`, the host waits for that person for good.
- The original writes some numbers on screen as the system does, not as its language does. The rooms run in French.

## Next to each other

`interop/side-by-side.sh` installs the original and ours on a made-up computer, in both orders, removes one, and checks that the other did not
notice: no file of it changed, its room and its service went on, and its links still open it.

```
interop/side-by-side.sh                 # builds both
interop/side-by-side.sh PROGRAM         # with ours already built
```

It is `bwrap` again, but with an empty `/home` and `/run` too, so the person's own StremioWT and session are out of reach. `inside.sh` refuses to
run anywhere else. The original's `install.sh`, its program and Stremio's `server.js` are the real ones. These are stand-ins:

- `systemctl` starts and stops its service, because there is no systemd.
- `chromium` is the page of the Windows tests, in which nothing plays.
- `flatpak` says that the Stremio app is there. `sudo` refuses.
- `lan.py` is the network at home, because the original refuses an invite to `127.0.0.1`.

What everyone said stays in `interop/out/side-by-side/`.

There ours is only installed and removed. `interop/native/beside/original.sh` then runs both, each with a room and a film: see
[the link to Stremio](STREMIO.md).

## On Windows

`interop/windows/room.sh` builds the original's `StremioWT.exe` (.NET Framework 4.8) from the pinned source and runs it under Wine. Needs
Docker and the .NET SDK. The first time makes an image of 5.8 GB on top of the one of `windows/cargo.sh`; then a room takes 15 s.

```
interop/windows/room.sh                    # it hosts and a second one joins; checks that they see and hear each other
interop/windows/room.sh ours               # it and ours, built for Windows, each as the host once; checks what both see and play
interop/windows/room.sh beside             # it and our whole program on one computer: installed, opened and removed next to each other
interop/windows/room.sh guest COMMAND…     # it hosts and COMMAND joins, with the invite in $INVITE
interop/windows/room.sh host COMMAND…      # COMMAND hosts, says "INVITE WT-…" on a line, and the original joins
```

- **`ours`** is `crates/wt-interop/src/bin/windows.rs`: our session and relay, both programs in one container, and a fake page for each. Each
  of the two writes in the chat, opens two films, pauses, jumps and plays; the other has to follow and not send it back. It takes a minute.
- **`beside`** (`beside.sh`) is a person with both programs, who has the original first, and another who has ours first. It compares every file
  and registry value of one program before and after the other is installed, has a room and is removed. While the original has a room open,
  its own files change, so there it looks at its links, its Stremio and who is in the room. Stremio is a stand-in
  (`crates/wt-interop/src/bin/stremio.rs`) that is open only once, as the real one, and in which nothing plays; the tunnel and the friends'
  Stremio are stand-ins too. It takes five minutes. What it found is in [SIDE-BY-SIDE.md](SIDE-BY-SIDE.md#on-windows).
- **COMMAND runs in a container like the original's**, from the root of the repository. For ours on Windows: `windows/cargo.sh build …`, then
  `wine target/windows/x86_64-pc-windows-gnu/debug/….exe`. For ours on Linux, add `--target x86_64-unknown-linux-gnu` and run the file as it
  is; a program built outside may want a newer Linux than the container's. Its result is the script's.
- **What everyone said** stays in `interop/out/windows/`: `host.log` and `guest.log`, or `ours.log`, with the original's own log at the end.
- **Each PC is a container with its own `127.0.0.1`**, so each has its own port 9333, with a stand-in for Stremio's page (`page.py`).
- **The network between them leads nowhere**, not even to this machine, where a real room may be open. Before the original starts, `pc.sh`
  checks that there is no router, that the Internet does not answer and that its author's servers have no address, and refuses otherwise.
- **The invite needs the host's own address.** Without a router, the original offers `127.0.0.1`, and as a guest it refuses that. The script
  puts the right address in, also when COMMAND is the host.

What it does not show:

- **Microsoft's .NET.** This is Wine Mono, with a JSON writer of its own. A difference in the JSON may be Wine Mono's: check it against
  `crates/wt-protocol/tests/golden/netfx.tsv` first.
- **A film.** The pages keep the time and answer as a player does, but nothing plays in them.
- **Our whole program in one room with `StremioWT.exe`.** `ours` is our session and relay, and in `beside` each has a room of its own. In
  `interop/windows/proof.sh` our whole program is in a room with the original's session, on Linux.
- **Its window.** The rooms are the original's test modes. `beside` opens its normal window too, but without a screen: nobody has seen it.
- **The tunnel**, a real Stremio, and anything else that Wine cannot show ([WINDOWS.md](WINDOWS.md)).

`interop/windows/stremio.sh` has nothing of the original in it: it runs the real Stremio 5, see [WINDOWS.md](WINDOWS.md#stremio-5-itself).
