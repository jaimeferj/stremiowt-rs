# Every host opens their own Cloudflare tunnel

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes

The room's server runs on the host's computer. Over the Internet, friends reach it through a free Cloudflare tunnel, which needs no account and no open ports. On a home network they reach it without one.

## What the user asked

> maybe we just need to do as the original does, if p2p punch hole does not work, do as the original.

Asked whether the relay for calls could run on one Cloudflare account, their own:

> no, i want each host to host the tunnel, should be easy to get one each

## What the agent chose

- **The original's way, ported**: `cloudflared` is downloaded the first time and opens a "quick tunnel". Programs of the original accept no other kind of address over the Internet, so this way stays even when [direct connections](direct-connections.md) come.
- **The program keeps trying the new address and tells the host when friends can get in.** Since December 2026 a new address can take minutes to work.

## Worth knowing

- Everything in the room passes through Cloudflare: names, chat, what you watch.
- Cloudflare offers these tunnels for testing and promises nothing.
- When `cloudflared` fails it can send its own error report to `sentry.io`. It has no option against it.

## See also

- [What the program contacts](../../README.md)
- [The delay with new addresses](https://github.com/cloudflare/cloudflared/issues/1835)
