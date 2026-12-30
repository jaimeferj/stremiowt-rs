# You can turn each person in the call down

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes, tried with made-up sounds and people

## What the user asked

> Create another issue for changing other people volume in the room (their mic). Then open a new thread to implement it

## What the agent chose

- A slider for each other person in the call, in the panel under "Voice call", and `stremiowt-rs volume <0-100> <name>` in a terminal.
  Only what you hear changes. Nobody is told, and neither the film nor your microphone is touched.
- From 0 to 100 %, where 100 % is as before. The scale is the one of mpv, which plays the film (the cube of the
  number), because the ear needs finer steps near silence.
- It takes effect at once, on the sound that plays. The connection stays as it is, so there is no gap.
- Someone at 0 % still shows as talking: that is measured before the volume.
- **It is kept by the person's identifier in the call.** So it stays when their connection drops and comes back, and when you leave the call
  and join again. It ends with the room, or when they join again themselves: both give a new identifier.
- The panel draws the slider itself: the track, filled up to the volume, and the knob. Stremio's own style takes a browser's track away, and left only
  a knob ([issue 116](https://github.com/jaimeferj/stremiowt-rs/issues/116)). The log gets one line for each change, with the person's number and no name.
- It is not saved. Identifiers are new for each call, and names are not unique: the next Ana may be somebody else.
- The page gets a number for each person, not the identifier. Two people with the same name each have their own slider. The terminal cannot tell them
  apart, so there it says to use the panel.
- `stremiowt-rs-call` says when it knows volumes. Beside an older one there is no slider, and the command says why.

## Set aside

- **Louder than 100 %**, which the issue proposed (an agent's idea) and Discord has. The library stops at 100 %, so we would have to change it or play the sound
  ourselves. Each microphone's level is already evened out by its sender's program, and a voice that is loud already would distort.
  To hear someone quiet, turn the others and the film down, and your computer up.
- Finding a person who joined again by their name. It could turn down the wrong one, and the slider is there.
- A mute button: that is 0 %.

## See also

- [Issue 95](https://github.com/jaimeferj/stremiowt-rs/issues/95), [Calls](../CALLS.md), [You can choose the microphone](choose-the-microphone.md)
