# Direct connections between our programs

Issue #6. When host and guest both run stremiowt-rs, the guest reaches the host's relay directly. When that doesn't work, it joins as the original
does: through the host's Cloudflare tunnel. The connection is made with [iroh](https://github.com/n0-computer/iroh) 1.7.0 (MIT or Apache-2.0).

**Built:** all of the design below. **Not tested:** more than one pair of home networks, a real Windows computer, and a real router that is asked to open a port.

The first half of this page is what was measured, the second is the design.

## Measured

Where a result comes from matters more than the number. Four kinds:

- **code**: the original's own code was run, or iroh's source was read. Says which.
- **simulated**: `experiments/iroh/routers.sh`, home routers made of network namespaces on one laptop. The routers are Linux's own; real ones
  can behave worse. The delays are made up: 50 ms there and back directly, 130 ms through the meeting server.
- **real servers**: the program with a stand-in for Stremio, on 2026-12-29, through iroh's own servers and a real tunnel. All of it on one laptop, so
  it says nothing about getting through two home routers.
- **two networks**: two computers on two real Internet connections, on 2026-12-29. One pair so far.

Every simulated number comes from three runs, on a laptop that was also building programs.

### Does it connect?

Simulated, with a meeting server on the simulated Internet. Same result in all three runs, and with host and guest swapped, except where both rows are
given. The times differ by less than 0.15 s from run to run.

| Host's router | Guest's router | Result | In | Direct after |
|---|---|---|---|---|
| none, public address | ordinary | direct | 0.1 s | 0.1 s |
| ordinary | none, public address | direct | 0.4 s | 0.7 s |
| ordinary | ordinary | direct | 0.4 s | 0.7 s |
| two in a row (provider and home) | ordinary, or two as well | direct | 0.4 s | 0.7 s |
| new port for every destination | none, public address | direct | 0.4 s | 0.7 s |
| new port for every destination | ordinary, or the same | **not direct** | 0.4 s | never |
| ordinary | lets no UDP out | **not direct** | 0.4 s | never |

"Ordinary" keeps one outside port for all destinations, as most home routers do. "New port for every destination" is what some companies and
many mobile networks do. There, iroh stays on the meeting server, and we use the tunnel instead.

Without any meeting server: direct if the host has a public address or an open port, and nothing at all behind an ordinary router (gave up after 30 s).

### When the direct path is lost

Simulated, two ordinary routers, a message every 100 ms. Every message came back, in order, in every run. This is the test program, which stays on
one connection whatever happens.

| What happens | iroh as it comes | giving up a path after 4 s, as we do |
|---|---|---|
| UDP between the two is blocked | 15.4 to 15.5 s of silence, then through the meeting server | 4.4 to 4.6 s |
| all the guest's UDP is blocked | 15.4 to 15.5 s, then through the meeting server | 4.4 to 4.5 s |
| the guest's public address changes | 15.4 to 15.5 s, then direct again | 4.4 s |
| nothing at all gets through for 5 s | 5.3 to 5.4 s, still direct | 9.8 to 10.0 s, then through the meeting server |
| the meeting server disappears | nothing noticed, still direct | the same |

So the silence is the limit we set plus about 0.4 s, and the shorter limit makes interruptions of 4 to 15 s worse. In the app it matters less: the stream ends
after 4 s, the session goes on through the tunnel as soon as anything gets through, and 2 s later the guest tries directly again.

### With real servers

- **It connects.** A guest was in the room through the tunnel 0.6 s after the program started, and on a direct connection 0.3 s later. Another with `alwaysTunnel` stayed on the
  tunnel. The relay saw each of them come in once.
- **The tunnel was the slow part.** Its address came after 8 s and only worked 59 s later. Direct guests don't wait for that: in another run
  one was in the room before the address worked.
- **The room outlives its tunnel.** When the host's `cloudflared` was ended, the direct guest stayed in the room, and the host was told who can still get in.
- **Opening the door takes 3.3 s**, at the same time as the tunnel. iroh compares the servers for 3 s when one doesn't answer. From this network the European and
  the Asian server answered over HTTPS in 0.05 s, but not when asked over UDP for our public address, so the door chose the one on the east coast of the United States. We don't know
  why. It costs little: the room's messages never go through it. We wait up to 6 s for the choice, then go on without a door.
- **A tunnel tells the host's computer each guest's address.** Cloudflare adds `Cf-Connecting-IP` and `X-Forwarded-For` to every request. Our relay neither reads nor keeps them, but the
  original's tunnel does the same, and whoever runs the computer could look. So "always use the tunnel" hides the host's address from the guests, not theirs from the host.

### Between two home connections

Two networks. The host was a laptop on home connection A, the guest a second Linux computer on home connection B, both on Wi-Fi and without a public IPv6 address of
their own. The program with a stand-in for Stremio, no film. The guest joined with the short code, each time as somebody new:

| The guest | In the room after | Direct after |
|---|---|---|
| as it comes, 3 times | 2.2 s | 0.9 to 1.0 s |
| `alwaysTunnel`, 3 times | 1.6 to 1.8 s | never, as it should be |

- **Direct every time.** The two met through iroh's server and were still direct 20 s later. Both computers also have Tailscale: the program did not listen on it, and
  the guest's log has no address of it.
- **The tunnel's address was slow to work**: 6 min 42 s after the room opened, and in another room it didn't exist after 8 minutes. The three direct guests got in
  while it did not work at all. Why it takes so long is an open question: #67.
- **It says little about other routers.** This is one pair, on one evening.

To do it again, with a data folder and a runtime folder of its own for each person:

```sh
REAL_INTERNET=1 XDG_DATA_HOME=… XDG_RUNTIME_DIR=… cargo run -p wt-app --example without-stremio -- host
```

and the same with `join <invite>`. `grep -i direct` in the log of each says `connected directly` for the guest and `someone came in directly` for the host.

### In one room with the original

`interop/rooms.sh` plays 59 scenarios with made-up players, and in the mix `rs,rs,cs` the third person has the original program. In a copy of it, the second
person also got a direct connection, on one computer and without a meeting server. **All 59 passed.** In 48 of them that person was connected directly, and in 16 of those the original
was in the same room. The other 11 test the relay on its own, have only a host, or have a relay that refuses everybody.

The change was only for this trial. For good it would be one more mix.

### The invite

Code. The long invite is `WT-` and base64url JSON with `s` and `r`. Nine invites with an extra field `d` went through the original's own code:
`Invite.cs` on .NET 9, and `Room.java` with the classes of Android 14, on a computer and not on a phone. Both read the seven with a usable server, up to
2,751 characters, and refuse the two without one. A realistic one has 309 characters. Neither app limits the length of the box for the
invite. Run it again with `interop/invite.sh` and `interop/android.sh`.

### What it adds to the program

The whole program at `563c77f`, and the same without `wt-direct`. Without debug information, on Linux.

| | `cargo build --release` | Optimised as a whole (`lto = "fat"`, `codegen-units = 1`) | The same, and for size (`opt-level = "s"`) |
|---|---|---|---|
| without direct connections | 17.2 MB | 13.4 MB | 10.4 MB |
| with them | 30.3 MB | 23.3 MB | 16.7 MB |
| **they add** | **13.1 MB** | **9.9 MB** | **6.3 MB** |

At `15abe10`, joined with everything that goes into `main` before it and built as it is released, the program has 23,694,152 bytes, and 13,574,120
without direct connections: they add 10.1 MB. What iroh's parts take of that, one change at a time:

| | Size | Saves |
|---|---|---|
| as it is | 23.69 MB | |
| without opening a port in the router (`portmapper`) | 22.52 MB | 1.17 MB |
| without the key exchange that also holds against quantum computers (`tls-ring` and not `tls-ring-ml-kem`) | 23.59 MB | 0.11 MB |
| without both | 22.42 MB | 1.27 MB |
| with both, and `iroh` and its own libraries built for size | 22.27 MB | 1.43 MB |

Both parts stay: the first is the setting `openPort`, off unless somebody turns it on, and every direct connection uses the second. iroh's other two usual parts,
its metrics and one for Apple's computers, were never in. What the last row costs in speed is not measured.

While nothing happens, measured with `experiments/cost` through iroh's own servers: a quiet room with its relay and the host's session, three rounds of three
minutes on a laptop that was also building programs. Lowest and highest of the three.

| | Memory | of it, its own | CPU per minute | Wakes up per second |
|---|---|---|---|---|
| host, no direct connections | 8–9 MB | 1 MB | 2 ms | 1 |
| host, nobody came directly | 24–27 MB | 8–11 MB | 27–50 ms | 4–5 |
| host, one direct guest | 25–31 MB | 9–15 MB | 77–100 ms | 18–22 |
| the direct guest, with a quiet room of its own | 25–28 MB | 9–13 MB | 69–96 ms | 16–18 |

100 ms a minute is less than 0.2 % of one core. What is not "its own" is mostly the program itself, as read from disk.

### Outside servers

Code: iroh 1.7.0's source. `wt-privacy/tests/network.rs` also ran our crate without a network and recorded whom it tried to reach: the meeting
server it was given and the computer's name server, nobody else. With real servers, once the door had chosen, the program's only TCP connection to the Internet was to that server.

| Who | When | Sees |
|---|---|---|
| Meeting server | while the endpoint is open | our IP address, a public key, who we talk to through it, how much and when. Not what is said: that is encrypted between the two apps |
| `dns.iroh.link` | only with iroh's usual settings | would see our key, and could tell anyone who has the key where we are. **Not needed** for a direct connection: the test program puts everything in the invite and never contacts it. The program uses it for something else, [short codes](adr/short-codes-in-irohs-lookup.md), with a key made from the code |
| The computer's name server | with a meeting server | the meeting server's name |
| Cloudflare's, Google's and Quad9's public name servers | when the computer's own one fails, with iroh's own lookup | the meeting server's name. **We use the system's lookup instead**, as in the rest of the program |
| The home router (UPnP, NAT-PMP, PCP) | on unless switched off | a request to open a port |

What the other person gets: iroh tells them **every address of this computer**, including those of VPNs and containers, unless it listens on one address
only. We listen on the one that leads to the Internet.

### Windows

Code. Programs we start there get our open sockets unless told otherwise (`docs/WINDOWS.md`). iroh's are all made so that they don't: UDP through
`socket2`, the connection to the meeting server through `tokio`. It accepts no TCP connections, which are the ones that need care.

Nothing in the program is different there, the tick in the menu included. Tested in Wine: `wt-direct`'s own tests, with a meeting server on the same computer, a host and a guest of
the whole program without Stremio (`wt-app/tests/app/direct.rs`), and the tick (`interop/windows/app.sh`). **Not tested** on a real Windows computer.

## Which meeting server

Two programs behind ordinary routers can't find each other alone. Something both can reach has to tell each its public address and pass the
first messages. In our design it does only that: the room's messages never go through it.

**iroh's free ones**, chosen by the user: "iroh's free ones seems ok". The others were:

| | Cost | For | Against |
|---|---|---|---|
| **iroh's free ones** | free | nothing to run; America, Europe and Asia | "suitable for development and testing", rate limited, no uptime promised. A company we have no contract with sees who connects to whom |
| Our own | a small server and a domain | under our control | someone has to look after it; whoever runs it sees the same |
| iroh's paid ones | from $19 a month (December 2026) | made for this | the price, and an account whose key would be in the program |
| None | free | nobody else involved | direct only when the home router opens a port by itself, or with a public address |

If a meeting server is slow or gone, a new guest uses the tunnel, and those already connected notice nothing. So the lack of a promise costs us little.

There are four. The door asks all of them when it opens, stays with the first that answers, and names that one in the invite. iroh would change to
another one when that is faster, and then the invite would lead nowhere.

A fifth way was tried: a meeting server inside the host's program, reached through its own Cloudflare tunnel. A tunnel carries no UDP, so it can't tell anyone their public
address and port. Simulated, it was direct only when both sides already knew theirs. It would also wait for Cloudflare, which is what we want to avoid.

## Design

Who decided what, and why: [the decision record](adr/direct-connections.md).

A new crate, `wt-direct`. It owns the connection and knows nothing about messages: it makes streams of bytes (`wt_ports::BoxStream`), and the fast protocol (#4)
speaks over them.

```
 guest                                          the computer that runs the relay
 session ◄── streams ── wt-direct ════ QUIC, direct ════ wt-direct ── serve ──► relay
    └──────────── HTTP ──────────► Cloudflare tunnel ────────────────────────────┘
```

A guest can open more streams on the same connection. They lead to the relay of the [call](CALLS.md) and nowhere else (`Relay::serve_call`).

**The relay stays the centre.** `Relay::serve(stream)` puts a direct guest in the same rooms with the same rules: 20 people, message size, flood
limit, host-only messages, host controls. `wt-direct` has no rules of its own about the room, and doesn't know who is host: a door can open
at any moment, on whatever computer has the relay (#7).

**Both ways at once.** The guest starts on the tunnel and tries directly at the same time; the direct stream takes over when there is one. Nobody
waits for one to fail, and a guest gets in by whichever works first.

**Only direct counts.** iroh can carry traffic through the meeting server. We never hand over a stream before its path is direct, and close it as soon as it stops being
direct. The session then goes on through the tunnel.

**Losing it.** A path without an answer for 4 s is given up. With another direct path iroh changes to it on the same stream, else the stream ends and the session changes to the tunnel.
Messages that were not confirmed are sent again by the fast protocol, which also makes sure that nobody is seen leaving and joining. The guest tries again after 2 s, then
less and less often up to every 5 min, and starts over once a stream has lasted a minute. Between two attempts it has nothing open.

**The invite** gets one more field, `d`, only when direct connections are on:

| Key | |
|---|---|
| `i` | the public key of the door, base64url. New for every room, so nobody can follow a person by it |
| `m` | the meeting server's address, if there is one |
| `a` | the addresses of the computer with the door, `["203.0.113.7:50000"]`, only without a meeting server |

With a meeting server the addresses are left out: they would show an IP address to anyone who sees the invite, and they go out of date. A server for
short codes like the original's keeps only `s` and `r`, so those guests use the tunnel. Our own short codes lead to the whole invite.

**An invite must not point the app at any other machine.** Today it can only name a Cloudflare tunnel or a home network. So:

- `m` counts only if it is a meeting server the guest's own program already knows.
- `a`: at most 8, ports from 1024, and no address of this computer, multicast, broadcast or the like. What reaches a stranger is a few QUIC packets, never the room.

**The tunnel can be slow.** `cloudflared` has the address after a few seconds; what can take minutes is that the address works. The invite is complete as soon as there is an
address, so there is only one invite, and friends with this program get in at once.

**The tunnel can fail.** `wt_invite::host` gives up today when `cloudflared` gets no address. With direct connections on, the room opens anyway, and only then there is an
invite without `s`. The original refuses it, so the program says next to it that it only works for friends who have this program too. It never shows two at once.

The tunnel can also end later, while the room is open. Those who are in by a direct connection notice nothing, and friends with this program can still get in. Friends with the
original can't. The message says so.

**A guest with an invite without `s`** has no second way, so for them the wait between two tries is never longer than 15 s. After a minute without a connection:

- *Never in the room:* the session ends. It can't reach the room, and a new invite may help.
- *In it before:* a line in their own chat says the same, once, and the program goes on trying until they leave. If the relay's computer slept or changed network, the film goes on
  when it is back. The relay takes someone out after 45 s of silence, so the others have seen them leave; getting back in works as after a lost relay today.

**Limits.** Four streams at a time per connection, the first one for the room, 10 s to connect and to say the first thing on each, 40 connections. Whoever has the invite can connect; the relay then asks for the room's code, as it does over HTTP.

**Where it listens.** Only on the address that leads to the Internet, one for IPv4 and one for IPv6, and again when that changes. No name servers other than the computer's own.

**Settings** in the app's file, absent by default:

| Key | |
|---|---|
| `alwaysTunnel` | `true`: `d` is neither sent nor used, and nothing listens. Also a tick in the tray's menu, while in no room |
| `meetingServers` | addresses of meeting servers, instead of iroh's free ones. An empty list: none |
| `openPort` | `true`: ask the home router to open a port |

What can't be understood never turns more on than the person wanted: a file that can't be read, or anything but `false` in `alwaysTunnel`, counts as `true`, and a `meetingServers`
without one good address turns direct connections off.

In a room, the panel and `status` say that host and guest can see each other's IP address, and that "always use the tunnel" hides the host's.

**A door that nobody could find** is not kept: when no meeting server answers, the invite has no `d`.

**Whom a direct connection contacts.** iroh's free servers are in `SERVICES` (`wt-privacy`) and in the README. `wt-privacy/tests/network.rs` checks that by default nobody
else is contacted, that `meetingServers` replaces them, and that without any there is nobody.

### Later

- The relay could tell guests who came directly the address of the tunnel once there is one. Then losing the direct connection would never end their session.
- A guest who came with a short code of eight characters could get the `d` field from the relay and change to a direct connection.
