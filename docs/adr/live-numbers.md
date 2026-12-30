# "Advanced" in the panel shows what the call really sends and receives, once a second while it is open

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes, tried with made-up numbers, and on Linux in a call of two programs with made-up pictures

## What the user asked

> It would also be useful to to have an advanced options where we could see the actual room up and down stats like bandwidth in real time, you know, so I
> could see like more advanced option stats like the actual camera input that has been sent. like the resolution that that is being sent and what is the
> download what is the webcam resolution for the other one

On 2026-12-30, for a thread of its own.

## What the agent chose

**What it shows.** "Advanced" is in "Voice call", for whoever is in the call, and closed until somebody opens it.

| Line | What it covers |
|---|---|
| Whole call: sent and received, in kbit/s | everything on our connections to the others in the call: voices, cameras, and what sending them costs. Average of the last 2 s |
| My camera: size, pictures per second, kbit/s, codec | each size that is being encoded now, which only happens while somebody watches it. The video alone |
| Each other person: received in kbit/s, size, pictures per second, codec, round trip, direct or relay | the connection to them, and the picture of theirs that is being shown |

- **The film is not in it.** Stremio gets it, not our program. Nor are the room's own messages, nor what the computer that opened the room passes on for the
  others. The first are a few bytes, and counting both means changes in every way a room can connect. A line below the numbers says so.
- **Measured, not set.** The settings stay where they are. A number that nobody measured is a dash, never 0: in the first 2 seconds, when nobody watches my camera, or when
  the last report is older than 3 seconds.
- **It costs nothing while it is closed.** The page asks once a second, only while the part and the panel are open. `stremiowt-rs` passes the question on and `stremiowt-rs-call`
  answers it once. So nobody has to remember that somebody is watching, and a page that goes away asks no more. The libraries keep these numbers anyway, so an answer measures nothing.
- **The panel is not drawn again.** The answer goes straight to the page, which changes only the text of the numbers. An open list or a slider under the mouse stays.
- **Nobody else is told**, no address is shown, nothing is sent or written anywhere.
- **Another version of the call's program goes on working.** It says in `ready` whether it knows the numbers. If it doesn't, there is no "Advanced".

## Set aside

- Loss: the library knows it only for what we send, which reads like the opposite next to "received".
- Whether the graphics card encodes, the size the camera itself gives, and why a picture is small or waits: not in what the library reports. They can follow.
- The same numbers in a terminal, to copy into a report: after somebody has used these.
- The call's program reporting by itself, between "on" and "off": then a page that disappears leaves it on.

## See also

- [Issue 104](https://github.com/jaimeferj/stremiowt-rs/issues/104), [the settings](camera-tuning.md), [how it works](../CALLS.md#the-two-programs)
