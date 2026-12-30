# The panel shows the ping to each other person in the room while it is open

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes, tried with stand-ins for the room and for Stremio's page, not yet between two real computers

## What the user asked

> What i want to have is the ping between me and other clients.

On 2026-12-30.

## What the agent chose

**What it is.** The time a message of the room takes to that person's program and back, in ms, next to their name under "Participants". It covers everybody in the
room, not only those in the call, and there is nothing to switch on.

- **It goes the way that play and pause go**: through the relay of whoever opened the room. The round trip in the call's ["Advanced"](live-numbers.md) is another number: a call can
  have a direct connection between two guests, and the room has none.
- **Asked, and answered by the other program.** `rs-ping` goes to the room and each program of ours answers with `rs-pong`. The one who asked measures both ways with their own clock, so
  no two clocks have to agree.
- **It costs nothing while nobody looks.** The page asks every 2 seconds, only while the panel is open and somebody else is there.
- **The relay keeps it small.** An answer goes only to whoever asked. A question doesn't go to somebody on the original's connection, nor to somebody for whom half a queue is waiting already:
  what matters must not lose its place to it.
- **No number rather than a wrong one.** There is none for the original StremioWT or an older version of ours, for two people with the same name, for an answer after more than 10 seconds, or
  when the last one is older than 7 seconds, which the page looks at every 2 seconds. A number from another room is not shown either.
- **The panel is not drawn again.** Only the text of the number changes.

## Set aside

- Adding up what each person's own connection to the relay takes: the relay would have to tell everybody everyone's number all the time, and it leaves out the programs at both ends.
- The call's number for whoever is in the call: two different things in the same place.
- An average or a graph: after somebody has used the plain number.

## Not built or not tested

- Whoever joins through an older relay of ours gets the same numbers, but there each answer goes to everybody, and the others drop it.

## See also

- [Issue 114](https://github.com/jaimeferj/stremiowt-rs/issues/114), [the messages](../PROTOCOL.md#52-messages-in-a-room)
