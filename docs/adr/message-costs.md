# Measure typical messages in seconds instead of timing a whole film

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes: the size has a limit, and one quick command shows what each message costs

## What the user asked

> Create also another issue to tackle performance, i want my app to be very efficient and fast.

Asked what matters most when two goals conflict:

> Smooth film is first, yes, then the rest

On 2026-12-29, about a plan with 20 minutes of measuring on a computer that does nothing else:

> #3 also seems like 20 mins tests is too much, i wanna measure cpu time and payload size on typical messages sent from my app. No need of full integration test

## What the agent chose

- **No number, no change.** Each change comes with a measurement from before and after. Making the film stutter to save memory is not a win.
- **`wt-bench messages` measures the messages**, since that second answer: how many bytes each one is, in 3.6 and between our own programs, and how much processor time it takes from the sender, the relay and the receiver. It takes seconds and needs no Stremio, no internet connection and no quiet computer. [BENCH.md](../BENCH.md#what-one-message-costs) has the numbers.
- **Processor time is counted by the system for our own thread.** Time on the clock would also count what other programs do.
- **The messages have no limit of their own.** [The network checks](network-limits.md) already limit the bytes for whole rooms, including a film of two hours. They cover the common messages, not every example here.
- **No longer done:** the quiet 20 minutes, a room of 4 that is watched for 10 minutes, and the film with and without our program.
- **Targets.** The first ones were guesses. These are what is left, next to short measurements on a busy laptop from 2026-12-29:

| | Target | Ours | The original, measured once |
|---|---|---|---|
| Memory of our process, as a host | under 40 MB | 14 MB | 187 MB |
| CPU while a film plays | under 0.1% of a core | 0.02 to 0.04% | about 0.6% |
| Size of the program | under 25 MB, and under 15 MB before direct connections | 23.7 MB | 47 MB |
| Start, without the tunnel | under 200 ms | 70 to 150 ms | not measured |
| From a pause to everybody told | the network's delay and 50 ms | 1 to 16 ms without a network, once 218 ms | not measured |

- **Dropped: lost frames, and what the Stremio app needs.** Nobody will measure them, so they are no targets.
- **After the smooth film: quick reactions, then memory, then size.**
- **Only the size has a hard limit** in the automatic checks. Time and CPU change too much on shared machines, so they are only shown.
- **That limit went from 15 to 25 MB on 2026-12-29, for [direct connections](direct-connections.md).** With them the program has 23.7 MB, and 13.6 MB without. They are what makes the way between two people short, and quick reactions come before size. Two parts of their library could go and save 1.3 MB: opening a port in the router, which is a setting, and a safer key exchange, which every direct connection uses. Both stay; [what each takes](../DIRECT.md#what-it-adds-to-the-program). The program is still half of the original's. Whatever goes over 25 MB has to raise the limit again, with its number and its reason.

The original also opens a Chromium that took 571 MB. That one goes away, but the film then plays in the Stremio app, and nobody has measured what that costs.

## Not built or not tested

- Memory, processor, start and pauses of the whole program were only measured while the computer was busy, and before direct connections came in. `interop/performance.sh` measures them again for whoever wants to know ([PERFORMANCE.md](../PERFORMANCE.md)); nothing waits for it.
- Why one pause took 218 ms. It did not come back.

## See also

- Replaces [Speed and memory are measured first, and improved against numbers](performance.md).
- [Issue 3](https://github.com/jaimeferj/stremiowt-rs/issues/3), and [how the released program is built](optimized-as-a-whole.md)
