# Our own programs stay within a tenth of a second of each other, by playing a little faster or slower for a moment

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, tried with simulated players only; not yet with the real Stremio app

## What the user asked

Told that two of our own programs, left alone, were 0.7 seconds apart in a measurement:

> Merge them, but tell me why the 0.7 max delay, that is not good.

The day before, asked whether the original's 2.5 seconds were enough between two of our own programs:

> thats okay for now, maybe we can have an issue to improve this in a future, low prio

And on what comes first:

> Smooth film is first, yes, then the rest

## What the agent chose

The delay did not come from the network. The original corrects nobody who is less than 1 second away when somebody plays, pauses or jumps, and less than 2.5 seconds later on. So whoever ends up 0.7 seconds away stays there for the rest of the film.

**The first film of a room is where it happens.** With the real Stremio, before this change, two people were 1.0 seconds apart from the first film on, and in another room 0.8, until somebody jumped. Whoever the others wait for is not paused, so that their film can load. If it loads fast, it already plays while the host stands at the beginning, and when the host lets everybody go, it is ahead by as much. That was too little for a jump. In a test with those loading times (`first_film.rs` in `wt-stremio`), the page script as it was stays 0.8 to 1.0 seconds apart. Now they are within a tenth of a second after 15 to 19 seconds, without a jump.

- **A film that stands still is lined up exactly**, from 50 ms on (about one picture). Nobody sees a jump in a pause.
- **A film that stands and is told to play** jumps first from 0.3 seconds on, the original's limit after a wait. Below that the speed does it: a player that jumps right before it plays is late by up to half a second, so the jump would make a small gap larger.
- **A film that plays is brought closer with its speed, not with a jump.** From 40 ms on, it plays up to 5 % faster or slower until the gap is closed: 0.2 seconds take 10 seconds at 2 %, one second takes 20 at 5 %. The pitch of the sound stays. Below 40 ms (one picture) nobody does anything: a film that is corrected all the time is not smooth.
- **So two guests are at most 80 ms apart**, one on each side of the host, plus what the clocks are wrong by. For that a position has to be known better than to the picture: the page adds the time since the last one came.
- **Jumps stay for what they are for today**, a gap over 1 or 2.5 seconds. What a jump leaves is closed with the speed.
- **The host is the clock.** Only guests change their speed, so two people never chase each other. When the role moves, the new host plays at its own speed from then on, and the old one follows like any guest. What anybody else does ends a correction, until the host's next message.
- **The person's own speed wins.** The correction is a few percent of the speed that they chose, and it ends when they choose another. Stremio is not told of it, so it neither shows it nor remembers it.
- **A host at another speed is not followed.** Stremio offers steps of 0.25, and 5 % cannot make up for one. So a host whose film gained or lost more than that since its last message is let go, and only the jumps of today are left.
- **A host that is only a little slow or fast is followed for as long as that lasts.** Nobody chose that speed: its computer is slow, or its clock. Letting go would mean a jump every few minutes. Following it means a film that is a little faster or slower than it should be, with the same pitch, and a gap that stays: with a simulated player about 10 ms for each 0.1 % of difference, so 140 ms at 1.4 %. What the host says is never quite exact. If it is wrong by 29 ms, once too much and once too little in turn, 1.4 % stays below 160 ms. If it is wrong by as much to the same side every time, that comes on top, and it is 165 ms.
- **The number tells whose speed it is.** The person's is the last one that Stremio asked for. The player answers later, and may leave out a speed that did not last, so its answers don't tell. But the person's are multiples of 0.25 and ours never is, so Stremio hears only of the former.
- **It ends at once** with a pause, a jump, a film that has to load, another film, leaving the room, becoming the host, and when our program is gone. The film never goes on at a speed of ours: the page itself ends the correction, without our program, and also when the player says nothing more.
- **A guest's own action counts first.** Sending it can take up to 10 seconds, and until the host has heard of it, its regular message still speaks of the film before. So for 11.5 seconds after an action, that message does here what it did before this decision, and nothing more: no exact line-up, no early jump, no other speed. The price: whoever has just paused, played or jumped themselves is brought closer only after that. The others are not affected. If sending takes even longer, which only happens between our own programs, whose messages are sent again until they arrive, the small limits count before the host has heard.
- **Nothing new goes over the network**, in no room.
- **With an original as host, only the pause is new.** Its messages don't say when they were said, so a guest cannot tell a gap from a slow network, and playing faster to close a gap that is not there would make one. A position in a pause doesn't depend on that. An original guest decides for itself, as before.
- **The same while a guest has no stream** and asks for the messages one by one: nobody knows how long an answer was on its way.

## Set aside

- **Smaller limits for the jumps.** Each jump is a hole in the sound and lands late, by 50 to 500 ms on a busy computer: it cannot reach a tenth of a second, and would try again and again.
- **More than 5 %.** It would be over sooner, but be heard sooner too, and a film with 60 pictures per second would lose more of them on a screen that shows 60.
- **Matching the host's speed** when the host watches at another one. Today everybody chooses for themselves, and it is another question.

## Not built or not tested

- **No version of this has run with the real Stremio app.** Only its player was tried, with the same commands and no room: it plays at exactly the speed it is told between 0.95 and 1.05, loses no more pictures than at its own speed in most tries (once 10 and once 11 of 240, on a busy computer), says where it is with every picture, and is right to a few milliseconds. Before the first release, real players have to show the first film, a pause, two guests next to each other, and that the player's answers are as exact as `isOurs` in `inject.js` needs.
- **The proof still lets two paused films be 1.1 s apart** (`interop/native/proof/proof.mjs`), the limit of the time before this. Where ours follows, about 0.15 s should be enough: 50 ms that are left alone, and what the player itself is off by when it pauses and when it jumps. Only the real Stremio can show that, so the limit comes down with the first run for a release. Where the original follows, it stays.
- **The sound was only looked at in a file**, not listened to: the pitch stays, and there is no hole when the speed changes. When it goes back to exactly 1, the sound skips by one or two samples, about 0.04 thousandths of a second.

## See also

- [Issue 10](https://github.com/jaimeferj/stremiowt-rs/issues/10)
- [How it works](../FAST.md), and [the measurement](../BENCH.md)
- [Between our own programs, the same messages travel a faster way](fast-protocol.md): it brings the time at which a message was said
- [If our program dies, the film goes on without us](film-goes-on-if-we-die.md)
