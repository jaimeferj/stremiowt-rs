# The cameras are inside Stremio's window, not in windows of their own

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, tried on Linux in a sandbox with Stremio and made-up cameras, and with 0.3.0 two people, one on Windows and one on Linux, saw each other

This replaces the windows in [Voice and camera without a browser](voice-without-a-browser.md) and in [Camera pictures](camera-pictures.md),
and [what closing your own window does](hide-or-stop.md). The other decisions there stand.

"The windows stay as a way back" is [replaced](cameras-only-in-stremio.md): the windows are gone.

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
- **Smooth film is first.** Each picture waits for the page's answer before making the next. If the page is busy, old frames are skipped. If the page
  cannot show pictures, we retry twice a second. A hidden preview sends only the sign. We size each JPEG to the last width the page reported,
  rounded up to a multiple of 16, at most the original width. We use a copy in ordinary memory because a graphics card does not always give a picture back later.
- **Your own picture does not wait for the network.** Finding out how others can reach us can take five seconds. We show the preview in the meantime,
  but still wait for that step to finish before connecting to anyone.
- **Nothing is sent to the others before you can see that you film.** Stremio's page first shows the camera-on sign. Then the camera opens. When the page
  says that it has drawn your picture, or the sign if you hide it, sending starts.
- **The sign is on your own picture, or alone if you hide that.** It is never on a friend's: there it would seem to be about their camera.
- **When Stremio shows nothing, your camera closes.** That is after three seconds, for example when Stremio is minimized, loads its page again, or was
  closed. The voices go on. If Stremio is back within a minute, the camera opens again by itself, and again the sign is there first. Meanwhile the
  panel, the menu and `stremiowt-rs status` say that it is paused and will come back. Whoever turns it off in that minute has turned it off for good.
  After the minute it stays off, and they say why until you turn it on again.
- **Without a film the pictures are there too**, above Stremio's menus: they belong to the window, not to the player.
- **If Stremio is not open, the camera does not open.** After four seconds you read, on the desktop if there is no page to show it, that the picture is
  shown in Stremio and that you have to open its window first.
- **Pictures you look at come back.** If a friend's camera stops for a moment, for the same reason, their picture returns without a click. Those you
  closed stay closed. If your own camera is off and you never asked for pictures, still nothing opens on its own.
- **An open panel does not cover the pictures.** The panel is where you turn the camera on. While it is open, all pictures stand beside it, in the same
  order and size, and go back when it closes. One that you move meanwhile stays where you put it.
- Move, resize, hide and names work as before, also in full screen, and clicks beside the pictures still go to the film. The page remembers the
  places as a part of its window, so they fit after the window changes size. The cross on somebody's picture stops receiving it. The cross on the
  sign, when it is alone, turns your camera off.
- **The windows stay as a way back** until somebody has seen this on a real Windows computer: `"cameraWindows": true` in the
  [settings](../APP.md#settings), without a switch in the panel. They are as they were, with
  [the sign on every picture](camera-pictures.md). Then they can go, with `egui`, `wgpu` and `winit`: 167 of the 772 packages in the
  program for calls.

## Set aside

- **Keep the windows and only repair them.** Done first, because it was quick. But a window above another program's full screen is a favour that
  each desktop grants or not, and each can take it back.
- **Raw pictures.** Nothing to encode, but 0.6 MB for each one instead of about 20 KB, and Windows would need them as text.
- **A second connection for pictures, or an address that `<img>` reads.** On Windows, Stremio's page is `https://web.stremio.com`. It would have to be let in to a
  port on this computer, and Chromium may ask the person for that. On Linux we measured it, and it is not cheaper.
- **Give the page the H.264 that came in and let it decode** (`VideoDecoder`). The page would then do a part of the call, and Stremio's engine on Linux may
  not be able to. It has not been tried. If making the JPEGs turns out to be the large part of the cost, this is the next thing to look at.

## What we saw

On 2026-12-29, with the real Stremio in a sandbox (GNOME, 1920x1200) and two people with invented cameras:

- You see yourself when you are alone in the call, and both pictures when a friend is there: about 15 a second each, above the menus and
  above a film that plays in full screen.
- They cover neither the seek bar nor the buttons. A click beside a picture stops the film, a click on one does not.
- With Stremio minimized, the camera was closed after 3.4 seconds. It was back 0.6 seconds after the window returned.
- After quitting, nothing was left running.
- **A known limit:** a picture that you moved keeps its place as a part of the window. In a very small one (400x360) it can lie over the player's
  buttons. You can move it again.

## What it costs

Measured on 2026-12-29 on one laptop (Intel Core Ultra 7 355), with the real Stremio 1920x1200 in a sandbox, for only two rounds of six seconds with each film.
Two invented pictures of 426x240 ran above the film, 15 a second each, of about 19 KB. All shares are of one processor core.

| Film | Dropped film frames, without and with pictures | Page and its network process, without and with | Our link, without and with |
| --- | --- | --- | --- |
| 1080p, 8 Mbit/s | 0 and 0 of about 290 | 6% and 21% | 0% and 2% |
| 4K, 24 Mbit/s | 1 and 0 of about 290 | 5% and 18% | 0% and 3% |

- With the desktop and Stremio itself added, two pictures cost about 16 to 18% of a core. The film ran at its speed, with no late frames.
- The count of dropped frames does count: with the film at eight times its speed it rose by more than 300 in 2.5 seconds.
- A second connection only for pictures cost the same, so it is not worth a new port.

We then tried the same 1080p film with two people in a call, changing only `cameraWindows`. Again, two rounds of six seconds, in reverse order the
second time. The page showed two pictures 192 and 320 pixels wide at about 15 a second each. The program for calls used about 10% of one core with
windows and 6% with JPEGs. But the page and its network process went from 6% to 18%. Counting also the page link, Stremio and the desktop, that was
about 30% with windows and 36% inside Stremio, against 12% without a call. This excludes the other person's program and the test harness. Neither
way lost a film frame or had a late one in about 290. **Inside Stremio is not cheaper.**

Separately we sent `sync`, `wait` and `go` through the page link, one every 25 ms, in two runs of two rounds of six seconds. They ran the real
handlers without pausing or seeking. Every answer came back: 948 with windows and 951 inside Stremio.

| There and back | Typical | 99 of 100 within | Worst, first and second run |
| --- | --- | --- | --- |
| With windows | 1 to 2 ms | 8 ms | 6 and 25 ms |
| Inside Stremio | 4 to 7 ms | 27 ms | 32 and 27 ms |

**A known limit:** with pictures inside Stremio, a few answers take around 27 ms. That is mostly the way back. In the second run we also noted when the
message reached the page: typically after 1 ms, at worst after 13 ms inside and 24 ms with windows. Between the runs we let the page read the
pictures with the browser's own `fromBase64`, and saw no difference in the worst times. All of this is on one computer, not the delay between friends.

## Not known

- **Windows.** [Seen there with 0.3.0](cameras-only-in-stremio.md), not measured. The way of the pictures is another one, Chromium's debugging port.
- **A small processor.** A core of our laptop is faster than one of an older laptop with two cores: there the same work can take two or three times the share.
- **A Stremio behind another window.** The page can tell that it is minimized, but not always that another window covers it.

## See also

- [Issue 68](https://github.com/jaimeferj/stremiowt-rs/issues/68), [Calls](../CALLS.md)
