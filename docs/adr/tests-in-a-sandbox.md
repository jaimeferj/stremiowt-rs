# Tests run sealed off from the Stremio and the room somebody may be using

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes

## What the user asked

About the patch for the original:

> I want you to build an isolated env so that you can test it without interfering with me

About voice and camera:

> you can use a sandbox to test them and not interfere with mine

## What the agent chose

The same for this whole project:

- **Whatever runs the original's code or the real Stremio app runs in a sandbox without a network**, and refuses to start if it finds one. That also keeps the original from reaching its author's servers.
- **Tests never use ports 8787, 9333 and 11470 of this computer**, never open a real Stremio profile, and never stop a program by its name.
- **What needs the Internet is tried by hand**, such as a real Cloudflare tunnel.

## See also

- [Tests against the original](../INTEROP.md)
