# The cameras are inside Stremio's window, not in windows of their own

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** no

This replaces the windows in [Voice and camera without a browser](voice-without-a-browser.md) and in [Camera pictures](camera-pictures.md),
and [what closing your own window does](hide-or-stop.md). The other decisions there stand.

## What the user asked

After trying a camera for the first time, when its window opened behind the film:

> I see the problem with the camera: it stays in the back! it should render in the same stremio window or something like that idk

And before that, still valid:

> i wanna be able to see myself and the other in the room, choose to not see my camera on top of the things we are watching, only see theirs. Also wanna be able to resize and move the cameras.

## What the agent chose

The user asked for the place. How it is done is the agents' choice.

- **The call stays in our own program.** `stremiowt-rs-call` opens the camera, sends, receives and decodes. Stremio's page only gets small finished
  pictures and draws them above the film, like the chat. So there is still [no browser that runs a call](voice-without-a-browser.md).
- **A picture travels as a JPEG in base64, over the link that our script in the page already has.** That is a WebSocket on Linux and Chromium's
  debugging port on Windows, so it is the same on both, and no new port is opened.
- **Smooth film is first.** The next picture is only made when the page has drawn the last one. If the page is busy, pictures are left out and none
  wait. A picture is never larger than it is shown. Nothing is made for one that is hidden, or while nobody has a camera on.
- **Nothing is sent to the others before you can see that you film.** Stremio's page first shows the camera-on sign. Then the camera opens. When the page
  says that it has drawn your picture, or the sign if you hide it, sending starts.
- **When Stremio shows nothing, your camera closes.** That is after three seconds, for example when Stremio is minimized, loads its page again, or was
  closed. The voices go on. If Stremio is back within a minute, the camera opens again by itself. After that it is off until you turn it on, and the panel says why.
- **Pictures you look at come back.** If a friend's camera stops for a moment, for the same reason, their picture returns without a click. Those you
  closed stay closed. If your own camera is off and you never asked for pictures, still nothing opens on its own.
- Move, resize, hide and names work as before, also in full screen, and clicks beside the pictures still go to the film. The page remembers the
  places as a part of its window, so they fit after the window changes size. The cross on somebody's picture stops receiving it. The cross on the
  sign, when it is alone, turns your camera off.
- **The windows stay as a way back** until somebody has seen this on a real Windows computer: `"cameraWindows": true` in the
  [settings](../APP.md#settings), without a switch in the panel. Then they can go, with `egui`, `wgpu` and `winit`: 167 of the 772 packages in the program for calls.

## Set aside

- **Keep the windows and only repair them.** Done first, because it was quick. But a window above another program's full screen is a favour that
  each desktop grants or not, and each can take it back.
- **Raw pictures.** Nothing to encode, but 0.6 MB for each one instead of about 20 KB, and Windows would need them as text.
- **A second connection for pictures, or an address that `<img>` reads.** On Windows, Stremio's page is `https://web.stremio.com`. It would have to be let in to a
  port on this computer, and Chromium may ask the person for that. On Linux we measured it, and it is not cheaper.
- **Give the page the H.264 that came in and let it decode** (`VideoDecoder`). The page would then do a part of the call, and Stremio's engine on Linux may
  not be able to. @VIDEODECODER@

## What it costs

@COST@

## Not known

- **Windows.** Neither seen nor measured there. The way of the pictures is another one, Chromium's debugging port.
- **A small processor.** A core of our laptop is faster than one of an older laptop with two cores: there the same work can take two or three times the share.
- **A Stremio behind another window.** The page can tell that it is minimized, but not always that another window covers it.

## See also

- [Issue 68](https://github.com/jaimeferj/stremiowt-rs/issues/68), [Calls](../CALLS.md)
