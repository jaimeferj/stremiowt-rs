# Between our own programs, a direct connection when it is possible and the tunnel when it is not

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** no: a test program is being written on the branch `direct`

## What the user asked

> if we can get direct p2p connections between group members without open ports that would be great!

> maybe we just need to do as the original does, if p2p punch hole does not work, do as the original.

> And that repo seems right! (iroh), so we might wanna create an issue to handle this "problem"?

> start a thread for the iroh test program now

Asked which meeting server to use: iroh's free ones (its makers say they are for development and testing), its paid ones, or one of our own:

> iroh's free ones seems ok

## What the agent chose

- **First a test program, then the feature, and only if the tests show that it works.** If not, the user gets the reasons and other ways.
- **Nobody chooses.** The guest tries directly and goes through [the tunnel](tunnel-per-host.md) if that fails. The host always opens the tunnel too, for friends with the original.
- **The host's server stays the centre of the room**, with the same rules. Only the way to reach it changes.
- **The long invite carries what is needed**, in a field that the original ignores. Short codes have no room for it.
- **The program says that a direct connection shows host and guest each other's IP address**, and offers "always use the tunnel".
- **It needs [the fast protocol](fast-protocol.md).** 3.6 stays on the tunnel.
- **iroh's free servers are where two computers find each other.** Behind home routers they need a server that both can reach. If those servers are down, the room still works through the tunnel.

## Not built or not tested

- The feature itself.
- Two real home networks. So far only simulated routers on one computer; the real test needs the user.

## See also

- [Issue 6](https://github.com/jaimeferj/stremiowt-rs/issues/6), [iroh](https://github.com/n0-computer/iroh)
