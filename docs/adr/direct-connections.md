# Our apps connect directly when they can, and through the tunnel when they can't

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** no

It saves the wait for new Cloudflare addresses, which can take minutes, and the way through Cloudflare for every message. Friends with the original
app notice nothing.

## What the user asked

> I mean, maybe we just need to do as the original does, if p2p punch hole does not work, do as the original. As you said!

> And that repo seems right! (iroh), so we might wanna create an issue to handle this "problem"?

## What the agent chose

- **iroh 1.7** for the connection. In simulated networks it was direct between ordinary home routers in under a second.
- **Both ways at once**, not one after the other: a guest gets in by whichever works first, and changes to the direct one when it is ready.
- **Only really direct connections.** iroh can also pass traffic through its meeting server. We don't use that: when there is no direct path, the
  room goes through the tunnel, as the user asked.
- **The host's relay stays the centre of the room**, with the same rules for everybody. Guests don't connect to each other.
- **An extra field in the long invite** says how to reach the host. The original's code for PC and Android ignores it.
- **A new key for every room**, so that nobody can follow a person from one room to another.
- **If the tunnel fails, the room opens anyway** for people with our app, and the host is told.
- **"Always use the tunnel"** is a setting, because a direct connection shows host and guest each other's IP address.

## Set aside

- iroh's address lookup (`dns.iroh.link`): the invite can carry everything, so one server less learns about the room.
- The extra field in short codes: their server only keeps the tunnel's address and the room.

## Not built or not tested

- Nothing has been tried between two real networks yet. Simulated routers are kinder than real ones.
- Where a router uses a new port for every destination, as some companies and mobile networks do, there is no direct connection. Those guests use the tunnel.

## See also

- [Which meeting server](meeting-server.md)
- [How it works, and the measurements](../DIRECT.md)
- [Issue #6](https://github.com/jaimeferj/stremiowt-rs/issues/6)
