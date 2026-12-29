# The released program is optimized as a whole, and an error in one connection does not end the room

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes

This is about `[profile.release]` in `Cargo.toml`: what the compiler does for `cargo build --release`.

## What the agent chose

| Setting | Why |
|---|---|
| `lto = "fat"`, `codegen-units = 1` | The compiler sees our code and all the libraries together, and leaves out what nobody calls. The program gets a fifth smaller, and is in less memory. |
| `strip = true` | The names of the functions are left out, 6 MB. An error in the log still says its file and line. |
| `opt-level` stays at 3 | For speed and not for size, because smooth film and quick reactions come before size. |
| `panic` stays at `"unwind"` | See below. |

The numbers of each are in [PERFORMANCE.md](../PERFORMANCE.md#how-the-released-program-is-built). A release takes longer to build, also after a
small change. The builds for tests and for trying things out stay as they were.

**Why not `panic = "abort"`.** It is the usual advice for a small program, and it would save another 1.3 MB. But a panic would then end the whole
program. Today it ends one task: the relay has one for each connection from the Internet, and so has the link to Stremio, and both are
written so that the others go on. An error that somebody's strange message can cause would otherwise end the evening for everybody.

It is `release` and not a profile with another name, because the README, the scripts and the tests with the real Stremio all build
`--release`. What is tested is what people get.

## Set aside

- `lto = "thin"`: 0.8 MB more, and not faster to build here.
- `opt-level = "s"`: 2.8 MB less. Worth another look when direct connections are in, whose library adds more than all of today's program has left below the aim.

## Not built or not tested

- The Windows program is built with the same settings, and nobody has measured it.

## See also

- [Issue 3](https://github.com/jaimeferj/stremiowt-rs/issues/3), and [the aims](performance.md)
