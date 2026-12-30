# A guest who came directly reaches the relay of the call over that same connection, and through the tunnel if that fails

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes, tried on one computer, not yet between two networks

The people in a call find each other through a relay on the computer that opened the room. Until now a guest reached it only at the room's
address, which is the tunnel. When a tunnel's name never came to work (#67), a guest who had come in directly was shown in the call, and nobody heard or saw anybody (#115).

## What the user asked

> Is a feature or a necesity that we need the tunnel for the call? If we are already directly connected...

> Then fix it

On 2026-12-30, with such a room open.

## What the agent chose

- **More streams on the connection that is already there.** The first is still the room's. The others lead only to the relay of the call: nothing else can be asked for on them.
- **An address on the guest's own computer** (`call_way.rs`). `stremiowt-rs-call` gets that one instead of the tunnel's, and it stays the same for as long as they are in the
  room. So the call knows nothing of tunnels and direct connections, and a new way needs no new call.
- **Directly first, and through the tunnel if there is no answer in 0.5 s.** The first that answers is used. When it ends, the call asks again by itself, and gets what works then.
- **What is said in the room goes before what is said in the call** when both wait for the same connection.
- **A room without a tunnel now has a call.**
- **Older versions still connect.** Both sides say which of the two kinds of connection they know, and take the newer one if both do.

## Set aside

- Giving the call the direct connection's ticket, so that it connects by itself: a second connection through the same routers, and a second search for the way.
- Going back to the direct way while the tunnel still carries the call: it would cut the call for a moment to gain little, because the relay is needed only until two people
  have found their own way to each other.
- Telling the people in the call about each other's addresses through the room: they would not need the relay to find each other, but would still need it where no direct way exists.

## Not built or not tested

- Between two real networks, and on a real Windows computer. On one computer, three people with the real call program and no tunnel were all connected to each other,
  with microphones and cameras off.
- With an older version on one side, the call still needs the tunnel, and in a room without one there is no call.
- Two guests who came directly still meet at the relay on the computer that opened the room. If they can't connect to each other, their call goes through it.

## See also

- [Direct connections](direct-connections.md), [voice and camera](voice-and-camera.md), and how it works: [CALLS.md](../CALLS.md), [DIRECT.md](../DIRECT.md)
- Issues #115 and #67
