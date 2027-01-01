# Cameras are small faces that people can crop, with a line only while somebody talks

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes: tried with made-up cameras in both kinds of browser, not with a real call

This changes how the cameras [inside Stremio's window](cameras-in-stremio.md) look and start. [What hiding and stopping do](hide-or-stop.md) stays.

## What the user asked

> the cameras should be resizable and cropable, the outline is ok only while talking if you like, but the idea is that they dont take much space on the film. also the self camera should be hiddeable too.

## What the agent chose

- They start at the top right, one under the other, as a cut of the middle of the picture: about 8 % of the window's width instead of 25 %.
- A corner makes the picture larger. An edge cuts it, and the picture itself stays where it is. A double click shows the whole picture or only the
  face again. With the keyboard: arrows move, `+` and `-` resize, Shift and an arrow cut.
- At rest there is only the picture. The name, the buttons and the handles come with the mouse or the keyboard.
- Our own, hidden, becomes a small dot with a red point that brings it back. While our camera is on there is always that red point, on our picture
  or on the dot, and a picture is only sent if it can be seen. It was a sign with words, which covered more than the face does now.
- While our panel is open the cameras stand beside it, or in a row at its foot if the window is narrow. Closed, each is back where it was.
- The places that people had chosen before are forgotten once: they were for large pictures.

## Known

- The line around a picture is never there for our own: our program does not tell the page when we talk ourselves.

## Set aside

- Cutting the picture before it is sent: others can want another cut, and the whole picture must come back with a double click.

## See also

- [Move and resize each picture](camera-pictures.md), [five looks](five-looks.md).
