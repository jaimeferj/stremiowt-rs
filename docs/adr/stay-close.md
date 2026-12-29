# Our own programs stay within a tenth of a second of each other, by playing a little faster or slower for a moment

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** no

## What the user asked

Told that two of our own programs, left alone, were 0.7 seconds apart in a measurement:

> Merge them, but tell me why the 0.7 max delay, that is not good.

The day before, asked whether the original's 2.5 seconds were enough between two of our own programs:

> thats okay for now, maybe we can have an issue to improve this in a future, low prio

And on what comes first:

> Smooth film is first, yes, then the rest

## What the agent chose

The delay did not come from the network. The original corrects nobody who is less than 1 second away when somebody plays, pauses or jumps, and less than 2.5 seconds later on. So whoever ends up 0.7 seconds away stays there for the rest of the film.

- **A film that stands still is lined up exactly**, from 50 ms on (about one picture). Nobody sees a jump in a pause.
- **A film that stands and is told to play** jumps first from 0.3 seconds on, the original's limit after a wait. Below that the speed does it: a player that jumps right before it plays is late by up to half a second, so the jump would make a small gap larger.
- **A film that plays is brought closer with its speed, not with a jump.** From 40 ms on, it plays up to 5 % faster or slower until the gap is closed: 0.2 seconds take 10 seconds at 2 %, one second takes 20 at 5 %. The pitch of the sound stays. Below 40 ms (one picture) nobody does anything: a film that is corrected all the time is not smooth.
- **So two guests are at most 80 ms apart**, one on each side of the host, plus what the clocks are wrong by. For that a position has to be known better than to the picture: the page adds the time since the last one came.
- **Jumps stay for what they are for today**, a gap over 1 or 2.5 seconds. What a jump leaves is closed with the speed.
- **The host is the clock.** Only guests change their speed, so two people never chase each other. What anybody else does ends a correction, until the host's next message.
- **The person's own speed wins.** The correction is a few percent of the speed that they chose, and it ends when they choose another. Stremio is not told of it, so it neither shows it nor remembers it.
- **A host at another speed is not followed.** Stremio offers steps of 0.25, and 5 % cannot make up for one. So a host whose film gained or lost more than that since its last message is let go, and only the jumps of today are left.
- **A host that is only a little slow or fast is followed for as long as that lasts.** Nobody chose that speed: its computer is slow, or its clock. Letting go would mean a jump every few minutes. Following it means a film that is a little faster or slower than it should be, with the same pitch, and a gap that stays: with a simulated player about 10 ms for each 0.1 % of difference, so 140 ms at 1.4 %. When what the host says is wrong by up to 29 ms each time, 1.4 % stays below 160 ms.
- **The number tells whose speed it is.** The person's is the last one that Stremio asked for. The player answers later, and may leave out a speed that did not last, so its answers don't tell. But the person's are multiples of 0.25 and ours never is, so Stremio hears only of the former.
- **It ends at once** with a pause, a jump, a film that has to load, another film, leaving the room, and when our program is gone. The film never goes on at a speed of ours: the page itself ends the correction, without our program, and also when the player says nothing more.
- **A guest's own action counts first.** What the host said before it can have heard of that action corrects nothing here.
- **Nothing new goes over the network**, in no room.
- **With an original as host, only the pause is new.** Its messages don't say when they were said, so a guest cannot tell a gap from a slow network, and playing faster to close a gap that is not there would make one. A position in a pause doesn't depend on that. An original guest decides for itself, as before.
- **The same while a guest has no stream** and asks for the messages one by one: nobody knows how long an answer was on its way.

## Set aside

- **Smaller limits for the jumps.** Each jump is a hole in the sound and lands late, by 50 to 500 ms on a busy computer: it cannot reach a tenth of a second, and would try again and again.
- **More than 5 %.** It would be over sooner, but be heard sooner too, and a film with 60 pictures per second would lose more of them on a screen that shows 60.
- **Matching the host's speed** when the host watches at another one. Today everybody chooses for themselves, and it is another question.

## See also

- [Issue 10](https://github.com/jaimeferj/stremiowt-rs/issues/10)
- [How it works](../FAST.md), and [the measurement](../BENCH.md)
- [Between our own programs, the same messages travel a faster way](fast-protocol.md): it brings the time at which a message was said
- [If our program dies, the film goes on without us](film-goes-on-if-we-die.md)
