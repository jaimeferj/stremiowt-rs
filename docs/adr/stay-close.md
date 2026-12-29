# Start together on the relay’s clock and meet at the person behind

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, tried with simulated players only; not yet with the real Stremio app

## What the user asked

> Merge them, but tell me why the 0.7 max delay, that is not good.

> Smooth film is first, yes, then the rest

> I think the solution could be a sync between them if delta is greater than limit, to the one that is behind. Before that, we should ack that their clocks are synced and then send a sync on "X" timestamp on "X" clock time, make asure that the ack is received on time and then execute. Normally packages travel on ms, so that sync should be fast. Never wait seconds for the ack

> "Never", i mean, in normal cases

## What the agent chose

On the first film, the guest can already be playing while the host waits. We saw 0.8 and 1.0 seconds of difference with real Stremio before this change. The original leaves anything below 2.5 seconds alone in regular updates. Faster messages alone cannot fix that.

- **Only when everyone can do it.** This replaces the [fast protocol’s](fast-protocol.md) “same messages” rule only for a room where the relay and everyone in it speak fast version 3 over a stream. The relay checks again when forwarding. No new fields or messages reach 3.6 or earlier fast peers, even on a change of connection. Otherwise only line up in a pause (from 50 ms) and [protect a guest’s action for a short time](own-action-counts.md).
- **A number, not a delay, protects a guest’s play, pause or jump.** The host answers at once with the position and the numbers its page has acted on, taken together. While my latest number is missing, an old update cannot undo my action. Someone else’s action still counts, and an update from before that one is ignored too. A new host, room or film ends the old agreement.
- **First agree on where.** After a wait for an opening, jump or stall, stand at X with three seconds loaded or the rest of the film, keeping the longer reserve after repeated stalls. Ready names the meeting and the position. Ignore an old number. For an error over 100 ms repeat X once, then accept it: not every film has a picture there. Somebody at another film is not waited for, nor somebody without a Stremio: at once if it is closed, after three seconds if its page only went away, as one that loads again is back by then. What that page said of loading ends with it. A play or jump meanwhile lines the room up again, and a pause keeps it paused. Somebody who loads the film again meanwhile still answers. Who is not ready is only said after a second, which saves a message for each name in an ordinary start. Loading can take time: only the host can choose to go on without somebody. One exception: a page that never answers does not keep the host’s role where it is. After three seconds the room starts without it, and the role goes. No button or countdown.
- **Then agree on when.** A start or meeting names X and a time on the relay’s clock, at least 250 ms ahead, or twice the longest current round trip if longer, up to two seconds. The shortest of the last eight trips estimates clock offset, not present delay. Measure again with a report, forget samples on reconnect and do not hold for a gap the clock cannot resolve. Acknowledge at once; allow the way to them and back plus 50 ms, at most 0.4 s, repeat once, never stop for a missing receipt, here or before the start. What the host says of its film afterwards was measured afterwards: if that does not fit the plan, somebody did something, and the plan is dropped. A late start plays at once and closes the rest by speed. Log the lead, longest trip and gap a second later in milliseconds.
- **While playing, wait for three measurements in a row in the same direction**, except above two seconds. A newcomer cannot set the pace before loading and playing. Above 300 ms, whoever is ahead, even the host, can hold privately until the line of the person behind catches up. The host collects reports for one round trip and takes the furthest behind. Somebody who already holds then holds for longer. No skipped scene. Above 2.5 seconds use the ordinary jump rather than pull the room back minutes. At most one meeting per minute for the same slow player. An action, wait, change of film or host, or losing the link cancels the correction. Never share a hold as a pause.
- **For small gaps, change speed by at most 5 %**, not by a jump that itself costs 50–500 ms. Leave one picture (40 ms) alone. Aim for 100 ms, not a guarantee: a host up to 2 % slow or fast is followed for as long as that lasts to avoid repeated jumps. At 1.4 % we measured about 140 ms left over in the speed model. A person’s own speed wins. Restore it even when the program disappears. Do not follow a deliberate change of a quarter speed.

## What others do

- [Syncplay](https://github.com/Syncplay/syncplay/blob/49e2a1bf36e5be1fc397c5bea14bed350609a9ed/syncplay/server.py#L597-L606) takes the slowest and [numbers changes](https://github.com/Syncplay/syncplay/pull/77). Keep both, but guard against [a newcomer at zero](https://github.com/Syncplay/syncplay/issues/402) and [repeated stops](https://github.com/Syncplay/syncplay/issues/289).
- [Jellyfin SyncPlay](https://github.com/jellyfin/jellyfin/blob/8d9b2e8f7a75476ef4a9830960d8a38991f7144a/MediaBrowser.Controller/SyncPlay/GroupStates/PlayingGroupState.cs#L67) allows two trips. Use a smaller minimum, not its automatic end to waiting. Check [the position](https://github.com/jellyfin/jellyfin/pull/17797), [units](https://github.com/jellyfin/jellyfin/pull/17798) and [reported trip](https://github.com/jellyfin/jellyfin-web/pull/8201).
- Like [Snapcast](https://github.com/badaix/snapcast/blob/8425cd33efe14e5d38812b0426f683663f021d13/client/stream.cpp#L386-L430), wait for a persistent gap, not its tiny audio speed steps. Not [WatchParty’s](https://github.com/howardchung/watchparty/blob/24f23f1a2b3a2fb60fd16e359339106c39c6ef9f/src/components/App/App.tsx#L811-L835) fastest player or 10 % speed change. Ideas and numbers only, no code.

## What it costs

Measured between our own programs, with 40 ms each way:

- **A start takes longer:** about 0.55 s when joining, 0.3 s for the next film or after a stall. That is one round trip to hear that everybody stands there, up to a quarter of a second until a page looks again after a jump, and the 250 ms ahead. Nobody sees the film run meanwhile.
- **5 % more bytes in a film of two hours,** within the limit, and nothing more while nobody does anything.
- **Seven [limits](../BENCH.md#the-limits) went up**, each to 15 % above the new number. Pause, play and jumps with 4, 8 and 20 people (bytes: 4 977 to 5 814, 9 067 to 10 951, 21 480 to 26 421): an action has a number, and the host answers it with all numbers it knows. The next film (6 270 to 7 277) and a stall (2 965 to 3 878): the place, everybody's “ready” and the receipts. A player that falls behind (1 826 to 2 458, bursts 69 to 82): the report, the meeting and the receipts.

## Not tested

No revision of this correction has run in the real Stremio app. For [the first release](https://github.com/jaimeferj/stremiowt-rs/issues/39), check time from play to first picture, the first film, stalls, meetings, two guests, crossings, speed changes, reload and program death. Only then try lowering the 1.1 s paused limit in `interop/native/proof/proof.mjs` towards 0.15 s where ours follows. The original guest decides for itself.

[Issue 10](https://github.com/jaimeferj/stremiowt-rs/issues/10) · [Issue 29](https://github.com/jaimeferj/stremiowt-rs/issues/29) · [How it works](../FAST.md) · [Measurements](../BENCH.md)
