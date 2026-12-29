# Between our own programs, a direct connection when it is possible and the tunnel when it is not

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes, on Windows tried only under Wine

## What the user asked

> if we can get direct p2p connections between group members without open ports that would be great!

> maybe we just need to do as the original does, if p2p punch hole does not work, do as the original.

> And that repo seems right! (iroh), so we might wanna create an issue to handle this "problem"?

> start a thread for the iroh test program now

Asked which meeting server to use: iroh's free ones (its makers say they are for development and testing), its paid ones, or one of our own:

> iroh's free ones seems ok

## What the agent chose

- **First a test program, then the feature, and only if the tests show that it works.** If not, the user gets the reasons and other ways.
- **Nobody chooses.** The guest tries directly and through [the tunnel](tunnel-per-host.md) at the same time, gets in by whichever works first, and changes to the direct one when it is ready. The host always opens the tunnel too, for friends with the original. If the tunnel fails, the room opens anyway for people with our program.
- **Only really direct connections.** iroh can also pass the room's messages through its meeting server. We don't use that: without a direct path they go through the tunnel.
- **The host's server stays the centre of the room**, with the same rules. Only the way to reach it changes.
- **The long invite carries what is needed**, in a field that the original ignores. Short codes have no room for it. The key in it is new for every room, so nobody can follow a person from one room to another.
- **The program says that a direct connection shows host and guest each other's IP address**, and offers "always use the tunnel", which hides the host's from the guests. It can't hide a guest's: Cloudflare tells it to the host's computer, also with the original. The settings can also name other meeting servers instead of iroh's.
- **An invite without the tunnel's address only exists when the tunnel failed.** Friends with the original can't use it, and the program says so next to it. A guest who has one and never gets in for a minute gets a clear message, not an endless wait. Someone who was in the room and lost it is told too, but the program goes on trying: a computer that sleeps for two minutes should not end everyone's film.
- **It needs [the fast protocol](fast-protocol.md).** 3.6 stays on the tunnel.
- **iroh's free servers are where two computers find each other.** Behind home routers they need a server that both can reach. It learns both IP addresses and when they connect, but not what is said. The nearest of the four is used. If those servers are down, the room still works through the tunnel.
- **An invite can't make the guest's program contact a server it doesn't know.** Only iroh's free ones, or the ones in the guest's own settings, count.
- **The host's router is not asked to open a port**, unless somebody turns that on. The user wants it "without open ports".

## Set aside

- iroh's address lookup (`dns.iroh.link`): the invite can carry everything, so one server less learns about the room.
- A meeting server inside the host's program, behind its own tunnel. In simulated networks it only helped when both sides already knew their public address and port, and it would wait for Cloudflare.

## Not built or not tested

- More than one pair of home networks. Between the one pair tried, all three guests got a direct connection. See [DIRECT.md](../DIRECT.md#between-two-home-connections). Other routers can be worse.
- A real Windows computer. It is the same code there, and so is the tick in the icon's menu, but it was only tried under Wine. Asked before it went into `main`, the user said: "No need to test in real windows as of now, for you testing in wine is enough".
- A real router that is asked to open a port.
- Where a router uses a new port for every destination, as some companies and mobile networks do, there was no direct connection. Those guests use the tunnel.

## See also

- [Short codes and links](short-codes-in-irohs-lookup.md), which use iroh's address lookup after all, for another purpose
- [How it works, and the measurements](../DIRECT.md)
- [Issue 6](https://github.com/jaimeferj/stremiowt-rs/issues/6), [iroh](https://github.com/n0-computer/iroh)
