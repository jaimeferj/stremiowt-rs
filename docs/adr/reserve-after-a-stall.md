# After a stall, mpv too loads a reserve while the others wait

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, with a model of mpv

## What the user asked

> The problem is ussualy buffering, so we could also take that into account for syncing, like waiting the others to have X seconds of buffer, let them start the play and us also synchronously, but that may be overkill. idk

## What the agent chose

Do it when the room has stopped anyway. No stop to fill a reserve while the film plays, or after an ordinary pause. Both shells of Stremio 5 tell the page `demuxer-cache-time`; subtract `time-pos` and do what Stremio Web already does:

- When the host waits for us after a stall, pause until we have 3 s of film ahead. With more stalls in five minutes: 8, 15, then 30 s. A jump that takes long enough to make everybody wait gets 3 s, but does not count against the line.
- Show the percentage, then send `buffer` off with our position. Even an original host can then start everybody from there. Keep the existing limits near the end and when the player loads no more: after 6 s without growth if we have 2 s ahead, otherwise 20 s, take what there is.
- That limit is on **extra** film. Nobody who has not loaded the film is left behind by a timer. Show who is loading in the panel, with the host's switch to stop waiting or wait again. After 30 s point the host there in the banner.

[mpv](https://github.com/mpv-player/mpv/blob/79b60256433fa170eef34523b9eab89fa81b2802/options/options.c#L1065-L1066) normally waits for just one second. [Hopper](https://github.com/wjbeckett/hopper-webos/pull/406) went from one to five after a stop every four seconds. [Watchparty](https://github.com/HeartwinJ/watchparty/pull/20) takes six, but goes on after 30 s. We keep the original's steps and leave that last choice to the host.

[Panorama](https://github.com/PaulusBilly/panorama/pull/81) saw the old place's reserve after a jump. With mpv 0.41 here, the loaded position came every quarter second, sometimes **before** `seeking` ended, sometimes up to 200 ms after. Wait for both the end and a new value since the jump began. Jumping back within what was loaded, with no more coming, gave no new value at all. Allow the last value after two periods (0.5 s) in that case.

## Not built or not tested

This does not change opening a film, Stremio 4, or the Web player's report when behind without a stall. A line slower than the film will still stop it: fewer stops but longer ones. In five simulated minutes at 0.9 seconds loaded per second (`room.mjs`):

| Guest | Player stalls / room stops | Room waiting | Guest advanced / skipped | Host replayed |
|---|---:|---:|---:|---:|
| Before, resuming at the host | 69 / 69 | 21.5 s | 277.3 / 67.8 s | 0 s |
| Fixed 1 s reserve, resuming at the guest | 24 / 17 | 4.3 s | 270.3 / 0 s | 25.2 s |
| 3 s and up, resuming at the guest | 4 / 4 | 31.2 s | 264.8 / 0 s | 2.8 s |

The fourth wait was still in progress at the end. Check the real shells at release (#39).

## See also

- [Waiting and going on](../PROTOCOL.md), [when it is the host's own video](paused-while-the-host-loads.md), [issue #10](https://github.com/jaimeferj/stremiowt-rs/issues/10)
