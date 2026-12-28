# Between our own programs, a direct connection when it is possible and the tunnel when it is not

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** no: the branch `direct` has the test program and the design

## What the user asked

> if we can get direct p2p connections between group members without open ports that would be great!

> maybe we just need to do as the original does, if p2p punch hole does not work, do as the original.

> And that repo seems right! (iroh), so we might wanna create an issue to handle this "problem"?

> start a thread for the iroh test program now

## What the agent chose

- **First a test program, then the feature, and only if the tests show that it works.** If not, the user gets the reasons and other ways.
- **Nobody chooses.** The guest tries directly and through [the tunnel](tunnel-per-host.md) at the same time, gets in by whichever works first, and changes to the direct one when it is ready. The host always opens the tunnel too, for friends with the original. If the tunnel fails, the room opens anyway for people with our program.
- **Only really direct connections.** iroh can also pass the room's messages through its meeting server. We don't use that: without a direct path they go through the tunnel.
- **The host's server stays the centre of the room**, with the same rules. Only the way to reach it changes.
- **The long invite carries what is needed**, in a field that the original ignores. Short codes have no room for it. The key in it is new for every room, so nobody can follow a person from one room to another.
- **The program says that a direct connection shows host and guest each other's IP address**, and offers "always use the tunnel".
- **It needs [the fast protocol](fast-protocol.md).** 3.6 stays on the tunnel.
- **No meeting server is on until the user chooses one.** Two computers behind home routers need a server that both can reach to find each other. It learns both IP addresses and when they connect, but not what is said. An invite can't make the guest's program contact one it doesn't know.
- **The host's router is not asked to open a port**, unless somebody turns that on. The user wants it "without open ports".

## Set aside

- iroh's address lookup (`dns.iroh.link`): the invite can carry everything, so one server less learns about the room.
- A meeting server inside the host's program, behind its own tunnel. In simulated networks it only helped when both sides already knew their public address and port, and it would wait for Cloudflare.

## Not built or not tested

- The feature itself.
- Two real home networks. So far only simulated routers on one computer, and real ones can be worse; the real test needs the user.
- Where a router uses a new port for every destination, as some companies and mobile networks do, there was no direct connection. Those guests use the tunnel.

## Open for the user

- Which meeting server may direct connections use: iroh's free ones (its makers say they are for development and testing), one of our own (somebody runs and pays it), or iroh's paid ones (from $19 a month)? The agent would take the free ones: they only introduce the two computers, and the tunnel is still there when they fail.

## See also

- [How it works, and the measurements](../DIRECT.md)
- [Issue 6](https://github.com/jaimeferj/stremiowt-rs/issues/6), [iroh](https://github.com/n0-computer/iroh)
