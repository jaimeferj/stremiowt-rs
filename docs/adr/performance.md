# Speed and memory are measured first, and improved against numbers

- **Status:** replaced by [Measure typical messages in seconds instead of timing a whole film](message-costs.md)
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** partly: the measuring and the limit for the size; some targets have no final number yet

## What the user asked

> Create also another issue to tackle performance, i want my app to be very efficient and fast.

Asked what matters most when two goals conflict:

> Smooth film is first, yes, then the rest

## What the agent chose

- **No number, no change.** Each change comes with a measurement from before and after. Making the film stutter to save memory is not a win.
- **First targets**, guesses to correct after the first measurement:

| | Target | The original, measured once |
|---|---|---|
| Memory of our process | under 40 MB | 187 MB |
| CPU while a film plays | under 0.1% of a core | about 0.6% |
| Size of the program | under 25 MB, and under 15 MB before direct connections | 47 MB |
| Start, without the tunnel | under 200 ms | not measured |
| From a pause to everybody paused | the network's delay and 50 ms | not measured |
| Lost frames, compared with Stremio alone | none | not measured |

- **After the smooth film: quick reactions, then memory, then size.**
- **Only the size has a hard limit** in the automatic checks. Time and CPU change too much on shared machines, so they are only shown.
- **That limit went from 15 to 25 MB on 2026-12-29, for [direct connections](direct-connections.md).** With them the program has 23.7 MB, and 13.6 MB without. They are what makes the way between two people short, and quick reactions come before size. Two parts of their library could go and save 1.3 MB: opening a port in the router, which is a setting, and a safer key exchange, which every direct connection uses. Both stay; [what each takes](../DIRECT.md#what-it-adds-to-the-program). The program is still half of the original's. Whatever goes over 25 MB has to raise the limit again, with its number and its reason.

The original also opens a Chromium that took 571 MB. That one goes away, but the film then plays in the Stremio app, and nobody has measured what that costs.

## Not built or not tested

- `interop/performance.sh` measures the program and has the limit for the size. [PERFORMANCE.md](../PERFORMANCE.md) says how, and what the numbers are.
- Memory, processor, start and pauses have only been measured while the computer was busy with other things. The final numbers are missing.
- Lost frames, and what the Stremio app itself needs.

## See also

- [Issue 3](https://github.com/jaimeferj/stremiowt-rs/issues/3), and [how the released program is built](optimized-as-a-whole.md)
