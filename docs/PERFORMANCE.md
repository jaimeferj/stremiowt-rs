# What the program costs the computer

`interop/performance.sh` measures the whole program as it is released: its size, how fast it starts, its memory, how much
processor it uses, how often it wakes up, and how long a pause takes to reach the others. The aims, and the rule that nothing is
changed without a number, are in [the decision](adr/performance.md).

```sh
interop/performance.sh                      # builds the program of this folder and measures it
interop/performance.sh PROGRAM              # measures a program that is already built, to compare two
interop/performance.sh PROGRAM --runs 1 --seconds 5 --starts 3 --pauses 2      # a quick look
```

It needs `unshare`, `ip`, `strip` and `dbus-daemon`. **The computer should have nothing else to do.** The script prints the load at
the beginning and at the end, and says so when it was too much.

## How it measures

Five people sit in one room, each with a copy of the real program, a home folder and a runtime folder of their own. The program
is started by its commands, as anybody would, and hosts with `host --lan`. What is not real:

- **Stremio.** A stand-in for `flatpak` says that the app is there and writes down how it was started. The measuring program then
  opens the page: it loads our script's address, connects to the link and answers like the model of the page that the other tests
  use (`crates/wt-interop/src/native.rs`).
- **The network.** It has one made-up address and leads nowhere, so nothing leaves the computer and no port of it is used. `unshare`
  makes it and not `bwrap` as in the other scripts, because `bwrap` cannot add an address, and `host --lan` needs one.
- **The desktop.** A session bus with nothing on it: no tray, no notifications, nobody to keep the screen on.

One run is an evening: the host's program alone, then a room with four guests, then a film that everybody plays, then pauses from the
host and from a guest. Before each part everybody is left alone for 5 seconds.

## What the numbers mean

| Number | Meaning |
|---|---|
| Until it asks for Stremio | From starting the program until it runs `flatpak run`. |
| Until the page has the panel | The same, until the page is told what the panel shows. The page is there at once here; the real one takes its own time. |
| Until a room has its invite | The same with `host --lan`, until the invite is printed. |
| Memory, RSS | Everything the program has in memory, its own file included. |
| Memory, PSS | The same, but what it shares with other programs, such as the C library, is divided among them. |
| Memory, its own | Only what the program wrote. The system cannot take it back when memory is short, the rest it can read again. |
| Processor | Time on a processor, as a part of one core. Counted by the kernel in nanoseconds, threads that ended included. |
| Wake-ups | How often its threads went to sleep, all of them together, which is how often something had woken them up. |
| Until another page is told | From the pause in one page until the message is at the page of another: two programs, the relay and no network delay. |

Each person's program is a file of its own. The same file five times would be in memory once, and each would seem to need a fifth of it.

## What it does not measure

- The film: lost frames, and how far apart the players are. The model of the page has no picture.
- What Stremio needs, and what our script costs inside its page.
- A room with a tunnel. `cloudflared` is a program of its own, and without a network ours would look for its address every second.
  Guests encrypt what they send through a tunnel, and here they do not.
- The tray and the notifications on a real desktop.
- Windows.
