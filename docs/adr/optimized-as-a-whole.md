# The released program is optimized as a whole, and an error in one connection does not end the room

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes

This is about `[profile.release]` in `Cargo.toml`: what the compiler does for `cargo build --release`.

## What the agent chose

| Setting | Why |
|---|---|
| `lto = "fat"`, `codegen-units = 1` | The compiler sees our code and all the libraries together, and leaves out what nobody calls. The program gets a fifth smaller: 13.3 MB and not 17.0. |
| `strip = true` | The names of the functions are left out, between 6 and 7 MB. An error in the log still says its file and line. |
| `opt-level` stays at 3 | For speed and not for size, because smooth film and quick reactions come before size. |
| `panic` stays at `"unwind"` | See below. |

The numbers of each are in [PERFORMANCE.md](../PERFORMANCE.md#how-the-released-program-is-built). The price is
the time to build a release, above all after a small change: 75 seconds and not 20, on a busy laptop. The builds for tests and for trying
things out stay as they were.

**Why not `panic = "abort"`.** It is the usual advice for a small program, and it would save another 1.3 MB. But a panic would then end the whole
program. Today it ends one task: the relay has one for each connection from the Internet, and so has the link to Stremio, and both are
written so that the others go on. An error that somebody's strange message can cause there would otherwise end the evening for everybody.
This is not so everywhere: after a panic inside our own part of the room (`wt-session`), that part does not work any more.

**The limit for the size stays at 15 MB.** The library for direct connections will go over it: the branch that brings it has to raise the limit
openly, in a record and with its number. It did: the limit is 25 MB since then, see [the aims](message-costs.md).

It is `release` and not a profile with another name, because the README, the scripts and the tests with the real Stremio all build
`--release`. What is tested last is what people get. Whoever runs those scripts many times can switch the slow part off with
[two variables](../PERFORMANCE.md#to-build-faster-while-you-try-things).

## Set aside

- `lto = "thin"`: 0.9 MB more, and after a small change it takes almost as long.
- `opt-level = "s"`: 2.9 MB less, and nobody has measured what it costs in speed. Worth another look when direct connections are in, whose library adds more than all of today's program has left below the aim.

## Not built or not tested

- What it does to memory, processor and reactions. That needs a computer with nothing else to do.
- On Windows. Everything there is for it today builds with the same settings, but the program itself is missing, so its size is not known.

## See also

- [Issue 3](https://github.com/jaimeferj/stremiowt-rs/issues/3), and [the aims](message-costs.md)
