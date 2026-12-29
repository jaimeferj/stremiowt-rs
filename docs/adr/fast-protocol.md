# Between our own programs, the same messages travel a faster way

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes, apart from the limits in the automatic checks; a whole film through a real tunnel is not proved yet

## What the user asked

> We could also make another issue in which we tackle a very efficient new protocol so that my client is still compatible with original StremioWT protocol, but if both are running my app, they use a very efficient one. In that issue put also a way to measure the network fingerprint of my solution, performance etc, as the t3code CI checks them

> We can start working on the optimized protocol, because is a new vertical. […] we can also take ideas on the protocol and network optimizations of t3 code

Asked whether two of our own programs should stay closer together than the original's 2.5 seconds:

> thats okay for now, maybe we can have an issue to improve this in a future, low prio

## What the agent chose

- **The way changes, not the messages.** One open connection instead of a new request for each message. The rules of the room are the same code for both, so it is no way around them.
- **Nobody chooses a protocol.** Our guest adds a header to its first request, and only our relay answers it. With an original on either side it is 3.6. That header, until the first answer, is all an original relay gets beyond it, and an original guest gets nothing beyond it.
- **It falls back to 3.6** when the connection cannot open or keeps dropping. Messages are numbered, so none is lost or seen twice.
- **Guests know the relay's clock**, so they no longer run behind by the network's delay.
- **JSON, compressed as one stream.** 28 typical messages take 812 bytes that way, 7317 as they are.
- **It does not depend on how the two connect**: the tunnel, the home network or [directly](direct-connections.md).
- **Two of our programs may drift 2.5 seconds apart, as in the original.** Staying closer is [issue 10](https://github.com/jaimeferj/stremiowt-rs/issues/10), for later.
- **Network use gets hard limits in the automatic checks**: bytes, messages and round trips. Times are only shown.

## Set aside

- **A binary format** (MessagePack): 820 bytes compressed, no better than JSON.
- **Sending playback as one numbered state, or leaving out the regular messages that bring no news.** Guests with the original in the same room need those messages, and leaving them out saves about 20 bytes every 5 seconds.
- **Trying the new way before 3.6.** Every original host would get a request it doesn't know, and joining it would take longer.
- **Marking our invites** instead of adding a header. The original reads those too.

## Not built or not tested

- A whole film through a real Cloudflare tunnel. In a test of two hours, both connections opened once and stayed open for at least 110 minutes. The test was stopped just before its end, so nobody has counted whether every message arrived.
- The hard limits in the automatic checks. The numbers and the limits exist ([how to run them](../BENCH.md)), but by hand.
- Whether the program shows which protocol is in use. The agent would show it only in the details.

## See also

- [How it works](../FAST.md)
- [Issue 4](https://github.com/jaimeferj/stremiowt-rs/issues/4)
