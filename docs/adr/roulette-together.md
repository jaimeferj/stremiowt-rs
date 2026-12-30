# Everybody in the room can start the roulette, and add series as well as films

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes

## What the user asked

> I don't know if the roulette can be played by multiple people, like multiple people in the group or in the room can select movies, series, or whatever, or if it's
> just the host. I would like it to be like everyone can add films and whatever to the roulette, and we can play together.

On 2026-12-30. That everybody can also start it, and not only the host, is the agent's reading of "we can play together".

## What the agent chose

**Who can start it.** Everybody, with the same choices as the host. The guest's program asks and the host's program turns the wheel, so there is still only one place that draws, and
votes, vetoes and passing the host stay as they are. Everybody sees who started it.

- **Two at once:** the first one counts. While a wheel turns or the room votes, nobody else's start does anything, and both see the first one's wheel. Only the host can turn again in the
  middle, as before.
- **Opening what comes out:** as before, the room's vote opens it, or the host at once. A guest can start again once the room has said no or somebody used a veto.
- **With "Host controls" on**, only the host starts it. Everybody still adds, votes and uses their veto. The relay refuses the start, and the panel doesn't offer it.

**Series.** They go into the room's list, next to the films, with the name of whoever added them. The wheel draws them from there. The draws by taste and by genre stay with films.

- **What a series opens:** its page, for everybody. The episode is for the room to choose there, and playing one takes everybody along as always.
- **At most 50** films and series together. A series doesn't count in the wheel's statistics, which ask if a film was a good choice.

**Friends with the original or an older version of ours.** Their programs know only films, and only the host starts. So each program of ours says in the room that it can do this, and:

- A guest can start when **the host's** program can do it.
- Series are offered, shown and drawn only while **everybody's** program can. When somebody else comes in, they disappear from the list and the wheel, and are back when that person
  leaves. They stay saved with whoever opened the room, in a file of their own that the original doesn't read.
- A draw with a series in it goes as a message of its own, never as the original's. What nobody can do is not offered, without a warning.
- Two people with the same name count as somebody who can't, because the room only tells them apart by name.

## Set aside

- The guest's program draws: it would need everybody's tastes and the right to speak for the host, which the relay refuses, also in the original.
- An episode chosen by the wheel: nobody knows how far each person is, and the first one is rarely what a room wants.
- Series in the draws by taste: they need lists and rules of their own. Later, if somebody misses them.
- Series as films in the original's list: its program would look for a film with that number, and open a page that doesn't exist.
- Only the relay says who can: it would need a new version of our faster connection, and would say nothing when an older program of ours has the relay.

## Not built or not tested

Not tried between two real computers, nor in the real Stremio. The rooms with the original and with an older version of ours are tested with stand-ins.

## See also

- [Issue 122](https://github.com/jaimeferj/stremiowt-rs/issues/122), [the messages](../PROTOCOL.md#6-roulette), [passing the host](pass-the-host.md),
  [the original's protocol](same-protocol.md)
