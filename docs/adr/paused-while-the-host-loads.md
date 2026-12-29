# While everyone waits for the host's own video, the host says that the film is paused

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, in rooms with a model of Stremio's page

When the host's video stops for lack of data, everyone else is told to wait and pauses. Nobody pauses the host's player, so the original's host goes on saying "playing" every five seconds, and to everybody who asks. The others obey: they play on without the host and are taken back again and again.

In rooms where the host's video stopped for 20 seconds, the guest played for 19.5 to 20 of them, got 5.9 to 7.2 seconds ahead, and was taken back three or four times. That was so with two programs of ours, with two originals, and with one of each.

## What the agent chose

- **While the room waits for the host's own video, every `sync` of our host says `"paused":true`**, the regular ones and the answers to `need-sync`. Everything else in it is what the player says:

  ```json
  {"hash":"#/player/…","paused":true,"time":3045,"length":7200000,"type":"sync","force":false}
  ```

- **This is one of the few things that ours says differently on purpose** ([the rule](same-protocol.md)). The message is not a new one: when the room waits for a guest, the original's host says the same, because its player is paused then. So guests with the original stay paused too.
- **When the room waits only for a guest, nothing changes.** The host says what its player does. That is "paused", unless somebody has pressed play because they no longer want to wait, and then everyone plays.
- **The `go` is as before.** It says whether the film played before the wait, so one that somebody had paused stays paused. No `sync` from before the `go` may leave after it.
- **Whoever arrives during the wait** stays paused as well, and goes on with the `go`.

With this, the guest played for 0 of the 20 seconds and was never taken back while waiting, with a guest of ours over a stream or with plain requests, and with the original. At the `go` it still goes back by 0.6 to 1.7 seconds, to where the host stopped.

## Set aside

- **"Paused" in every wait.** It was built first. When somebody pressed play while the room waited for a guest, the next `sync` stopped the other guest again: it played for 1.3 of 13 seconds, while the host played for all of them. With the original it plays for all 13.
- **A guest of ours that does not believe an original host.** It could ignore "playing" while it waits. But the same message is what starts a guest that has missed the `go`, and the guest cannot tell the two cases apart. So nothing changes in a room whose host has the original.

## Not built or not tested

- No real Stremio has been in such a room. That belongs to the checks of a release (#39).

## See also

- [Waiting for each other](../PROTOCOL.md), [the reserve after a stall](reserve-after-a-stall.md), [issue #72](https://github.com/jaimeferj/stremiowt-rs/issues/72)
