# Direct connections between our apps

Issue #6. When host and guest both run stremiowt-rs, the guest reaches the host directly. When that doesn't work, it joins as the original
does: through the host's Cloudflare tunnel to the host's relay. Candidate: [iroh](https://github.com/n0-computer/iroh) 1.7.0 (MIT or Apache-2.0).

The first half of this page is what was measured, the second is the design.

## Measured

Where a result comes from matters more than the number. Three kinds:

- **code**: the original's own code was run, or iroh's source was read. Says which.
- **simulated**: `experiments/iroh/routers.sh`, home routers made of network namespaces on one laptop. The routers are Linux's own; real ones
  can behave worse. The delays are made up: 50 ms there and back directly, 130 ms through the meeting server.
- **two networks**: two real Internet connections. **None yet.**

> **To be repeated.** The simulated runs were made on a busy laptop with the user's own app open. What connected and what didn't is not
> affected by that; the times may be.

### Does it connect?

Simulated, with a meeting server on the simulated Internet. Same result with host and guest swapped, except where both rows are given.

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

Simulated, two ordinary routers, a message every 100 ms. Every message came back, in order, in every run.

| What happens | iroh as it comes | giving up a path after 6 s | after 3 s |
|---|---|---|---|
| UDP between the two is blocked | 15.4 s of silence, then through the meeting server | 6.4 s | 3.4 s |
| all the guest's UDP is blocked | 15.4 s, then through the meeting server | | |
| the guest's public address changes | 15.4 s, then direct again | 6.4 s | 3.4 s |
| nothing gets through for 5 s | 5.4 s, still direct | | |
| the meeting server disappears | nothing noticed, still direct | | |

So the silence is the limit we set plus about 0.4 s.

### The invite

Code. The long invite is `WT-` and base64url JSON with `s` and `r`. Nine invites with an extra field `d` went through the original's own code:
`Invite.cs` on .NET 9, and `Room.java` with the classes of Android 14, on a computer and not on a phone. Both read the seven with a usable server, up to
2,751 characters, and refuse the two without one. A realistic one has 309 characters. Neither app limits the length of the box for the
invite. Run it again with `interop/invite.sh` and `interop/android.sh`.

### Outside servers

Code: iroh 1.7.0's source. To be confirmed by watching a run.

| Who | When | Sees |
|---|---|---|
| Meeting server | while the endpoint is open | our IP address, a public key, who we talk to through it, how much and when. Not what is said: that is encrypted between the two apps |
| `dns.iroh.link` | only with iroh's usual settings | would see our key, and could tell anyone who has the key where we are. **Not needed**: the test program puts everything in the invite and never contacts it |
| The computer's name server | with a meeting server | the meeting server's name |
| Cloudflare's, Google's and Quad9's public name servers | when the computer's own one fails; on unless switched off | the meeting server's name. **We switch it off** |
| The home router (UPnP, NAT-PMP, PCP) | on unless switched off | a request to open a port |

What the other person gets: iroh tells them **every address of this computer**, including those of VPNs and containers, unless it listens on one address
only. We listen on the one that leads to the Internet.

## Which meeting server: the user's decision

Two apps behind ordinary routers can't find each other alone. Something both can reach has to tell each its public address and pass the
first messages. In our design it does only that: the room's messages never go through it.

| | Cost | For | Against |
|---|---|---|---|
| **iroh's public ones** | free | nothing to run; Europe, America and Asia | "suitable for development and testing", rate limited, no uptime promised. A company we have no contract with sees who connects to whom |
| **Our own** | a small server and a domain | under our control | someone has to look after it; whoever runs it sees the same |
| **iroh's paid ones** | from $19 a month (December 2026) | made for this | the price, and an account whose key would be in the app |
| **None** | free | nobody else involved | direct only when the home router opens a port by itself, or with a public address |

A fifth way was tried: a meeting server inside the host's app, reached through its own Cloudflare tunnel. A tunnel carries no UDP, so it can't tell anyone their public
address and port. Simulated, it was direct only when both sides already knew theirs. It would also wait for Cloudflare, which is what we want to avoid.

If a meeting server is slow or gone, a new guest uses the tunnel, and those already connected notice nothing. So the lack of a promise about
iroh's public ones costs us little. **Until the user decides, none is on.**

## Design

Who decided what: [direct connections](adr/direct-connections.md), [meeting server](adr/meeting-server.md).

A new crate, `wt-direct`. It owns the connection and knows nothing about messages: it makes streams of bytes (`wt_ports::BoxStream`), and the fast protocol (#4)
speaks over them.

```
 guest                                                            host
 session ◄── streams ── wt-direct ════ QUIC, direct ════ wt-direct ── serve ──► relay
    └──────────── HTTP ──────────► Cloudflare tunnel ────────────────────────────┘
```

**The relay stays the centre.** `Relay::serve(stream)` puts a direct guest in the same rooms with the same rules: 20 people, message size, flood
limit, host-only messages, host controls. `wt-direct` has no rules of its own about the room.

**Both ways at once.** The guest starts on the tunnel and tries directly at the same time; the direct stream takes over when there is one. Nobody
waits for one to fail, and a guest gets in by whichever works first.

**Only direct counts.** iroh can carry traffic through the meeting server. We never hand over a stream before its path is direct, and close it when it has not been
direct for 5 s. The session then goes on through the tunnel.

**Losing it.** A path without an answer for 4 s is given up. With another path iroh changes to it on the same stream, else the stream fails and the session changes to the tunnel.
Messages that were not confirmed are sent again by the fast protocol, which also makes sure that nobody is seen leaving and joining. The guest tries again after 2 s, then
less and less often up to every 5 min, and starts over once a stream has lasted a minute.

**The invite** gets one more field, `d`, only when direct connections are on:

| Key | |
|---|---|
| `i` | the host's public key for this room, base64url. New for every room, so nobody can follow a person by it |
| `m` | the meeting server's address, if there is one |
| `a` | the host's addresses, `["203.0.113.7:50000"]`, only without a meeting server |

With a meeting server the addresses are left out: they would show the host's IP address to anyone who sees the invite, and they go out of date. The server for short codes
keeps only `s` and `r`, so those guests use the tunnel.

**An invite must not point the app at any other machine.** Today it can only name a Cloudflare tunnel or a home network. So:

- `m` counts only if it is a meeting server the guest's own app already knows.
- `a`: at most 8, ports from 1024, and no address of this computer, multicast, broadcast or the like. What reaches a stranger is a few QUIC packets, never the room.

**The tunnel can fail.** `wt_invite::host` gives up today when the tunnel does. With direct connections on, the room opens anyway. Its invite then has no `s`: our apps can join and the original's refuse it, and
the host is told so. When only the new address is slow to work, the invite is complete and direct guests get in at once.

**Limits.** One stream per connection, 10 s to connect and to say the first thing, 40 connections. Streams are only for whoever has the room's key, that is, the invite.

**Where it listens.** Only on the address that leads to the Internet, one for IPv4 and one for IPv6, and again when that changes. No name servers other than the computer's own.

**Settings** in the app's file, absent by default:

| Key | |
|---|---|
| `alwaysTunnel` | `true`: `d` is neither sent nor used, and nothing listens |
| `meetingServers` | addresses of meeting servers. None until the user decides |
| `openPort` | `true`: ask the home router to open a port |

The app says that a direct connection shows host and guest each other's IP address, next to "always use the tunnel".

**Whom the app contacts.** The meeting server that the user chooses goes in `SERVICES` (`wt-privacy`) and in the README, like every other outside
service. The README also gets a line for the direct connection itself. With no meeting server set, `wt-privacy/tests/network.rs` has to see that `wt-direct` contacts nobody.

### Later

- A guest who came with a short code could get the `d` field from the relay and change to a direct connection.
- Voice and camera (#1) can open streams of their own on the same connection.
