# Voice and camera run in a browser page, directly between people, or through the host's computer

- **Status:** replaced by [Voice and camera run in our own program, without a browser](voice-without-a-browser.md)
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** no

The user asked for the feature. How to do it is still being tested and discussed between agents, and the user has not seen a final proposal.

## What the user asked

> I wanna create also a feature to have voice chat in the party and also camera support, probably best using P2P communication.

> p2p on normal residential houses is limited bc none of them ussualy have open ports, we need to find a solution to connect them. […] i want each host to host the tunnel, should be easy to get one each

> if we can reuse any typical p2p implementation or library for the camera+mic maybe we could use it instead, i dont need reinventing the wheel in this case

> Whatever is the solution we need to ship both the client and server with stremiowt […] we need a license that lets us fork or reuse the idea, maybe implement it ourself but using them as base. Although ideally a ready to go app would be best.

## What the agents lean to

- **The call is a page in the browser people already have**, served by our program on their own computer. Stremio's page cannot do it: the app has microphone, camera and calls turned off.
- **People connect directly.** When that fails, the call goes through a relay inside the host's program and out through [the host's tunnel](tunnel-per-host.md).
- **Microphone and camera stay off** until each person turns them on.
- **The protocol 3.6 does not change.** Friends with the original stay in the room without voice.

## Not settled between the agents

- A ready-made app or our own small page. Two ready-made ones worked in a sandbox, directly and through the relay: Piik (MIT) and Peer Calls (Apache-2.0). Each has drawbacks.
- How the call is set up: through the room or separately.
- The window for the call on Windows.

## Set aside

- **A shared relay on one Cloudflare account.** The user wants each host to have their own tunnel.
- **Cloudflare WARP**, which the user brought up: every friend would have to install it and join a private organisation.
- **LiveKit's library with a relay**, the first recommendation in the issue. A later round of agents replaced it with the browser page.

## Not built or not tested

- Tested only with fake cameras and sound in a sandbox. Not on Windows, and not with the film playing from real speakers next to a real microphone.

## See also

- [Issue 1](https://github.com/jaimeferj/stremiowt-rs/issues/1)
