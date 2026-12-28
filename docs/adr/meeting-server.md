# No meeting server is on until the user chooses one

- **Status:** proposed
- **Date:** 2026-12-28
- **Decided by:** agent
- **Built:** no

Two apps behind home routers can't find each other alone. A server that both can reach tells each its public address and passes the first
messages. It learns both IP addresses and when they connect. It can't read anything, and the room's messages never go through it.

## What the agent chose

- Until there is an answer, the setting for it is empty and the app contacts no such server.
- An invite can't make the guest's app contact a meeting server it doesn't already know.

## Set aside

- A meeting server inside the host's app, behind its own Cloudflare tunnel. In simulated networks it only helped when both sides already knew their public
  address and port, and it would wait for Cloudflare, which is what direct connections should avoid.

## Open for the user

- Which meeting server: iroh's public ones (free, no promises), our own (a small server to look after), iroh's paid ones (from $19 a month) or none (direct only if the host's router opens a port)? The agent would take the public ones, since the tunnel is still there when they fail.
- May the app ask the host's router to open a port? It makes direct connections possible without a meeting server, on routers that allow it. The agent would leave it off.

## See also

- [Direct connections](direct-connections.md)
- [What each server sees, and the measurements](../DIRECT.md)
