# The cameras are only inside Stremio, and the windows of their own are gone

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** agent
- **Built:** yes

This replaces "The windows stay as a way back" in [The cameras are inside Stremio's window](cameras-in-stremio.md). The other decisions there stand. What
[Move and resize each picture](camera-pictures.md) and [Closing your own picture](hide-or-stop.md) say about closing a window no longer applies to anything.

## Why now

The windows were to stay until somebody had seen the pictures inside Stremio on a real Windows computer. On 2026-12-30 the user said about 0.3.0:

> Yes, I tried the one 0.3 version on both on Windows and Linux and we could both see each other. It worked.

So two people, one on Windows and one on Linux, saw each other. That says nothing about the sound, a slow connection, full screen or the video codec that
was used. Nor did the user ask for the windows to go: that is the agents' plan.

## What the agent chose

- **The code of the windows goes, and what only it used**: `egui`, `wgpu`, `winit`, and the fonts with their two licences. The program for calls has 610
  packages in its lock file instead of 776. That is less to download, to build and to keep up to date, and one way to show a picture instead of two.
- **`"cameraWindows"` in the settings is ignored.** A file that still has it is read as before, and the pictures are inside Stremio. The file
  with the places of the windows, `camera-pictures.json`, stays where it is and nobody reads it.
- **There is no other way back.** Whoever does not see the pictures inside Stremio can go on talking, and we repair the page.

With that, [no window](no-window.md) has no exception any more.

## Two versions next to each other

`stremiowt-rs` and `stremiowt-rs-call` come together, but one of them can be left from another version. The voices work in each case, and nobody is
filmed without a sign of it.

| `stremiowt-rs` | `stremiowt-rs-call` | Pictures |
| --- | --- | --- |
| this one | 0.3.0 | inside Stremio |
| 0.3.0, also with `"cameraWindows": true` | this one | inside Stremio: the wish for windows is not read |
| this one | 0.2.0 | in the windows of 0.2.0. The sign that your camera is on is then a red dot without its text, as with 0.3.0 |
| 0.2.0 | this one | none: 0.2.0 cannot draw them. Those of the others are received for three seconds at most. Your camera does not open, and after four seconds you read that it is not available |

This is from reading the code of each version, not from trying each pair.

## Not built or not tested

- What the pictures cost on a real Windows computer. They were seen there, not measured.

## See also

- [Issue 68](https://github.com/jaimeferj/stremiowt-rs/issues/68), [Calls](../CALLS.md)
