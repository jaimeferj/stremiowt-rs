# Move and resize each picture and hide your own without turning the camera off

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, on Linux; tried with made-up cameras, on virtual screens and in GNOME 50.1 in a container, not on a real desktop

The rule for closing your own picture is [replaced by separate actions for hiding and stopping](hide-or-stop.md),
and the windows by [pictures inside Stremio's window](cameras-in-stremio.md). [No window is left](cameras-only-in-stremio.md).
Where they start, how large and how to cut them is now in [small cameras](small-cameras.md).

## What the user asked

> Btw, for the camera i wanna be able to see myself and the other in the room, choose to not see my camera on top of the things we are watching, only see theirs. Also wanna be able to resize and move the cameras. For all that, i dont think we need a e2e check with the actual stream playing, just fake cameras for example and ui checks

## What the agent chose

This replaces the [single window and what closing it does](voice-without-a-browser.md#what-the-agent-chose), not when the camera starts.

- Drag a picture to move it and a corner to resize it. Keep the shape of the picture. Start near the bottom right, with your own smaller.
- Remember the places and sizes and whether to show your own picture, not names or who was there. A screen can be gone next time: then start in the default corner again.
  A picture that stuck out of the screen comes back whole, also when you turn your camera on, because it can carry the camera-on sign.
- Closing your picture hides it **only for you**. To stop sending, turn off Camera. There is a separate switch to see yourself again.
- Always leave a sign when the camera is on, even if the panel and menu are closed. Put it on the other pictures, or on its own if none are left. Closing that last sign turns the camera off. **Never** remember that the camera was on.
- Closing somebody else's picture stops receiving it, also when that camera starts again. Show the cameras, or turning on your own camera, brings it back.
- If you see no pictures and your camera is off, nothing opens on its own just because somebody joins a call with a camera. If you are already
  looking at the pictures, a new camera gets its window too.

See [Calls](../CALLS.md).
