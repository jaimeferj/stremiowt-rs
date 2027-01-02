# The room's line at the top of Stremio is a small tab with three dots, and a click opens it

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes, on Linux; tried in Stremio's own page without Stremio

[Five looks](five-looks.md) changed how it is drawn, and what it opens has buttons too. Its size and when it comes and goes stay.

## What the user asked

> there is a big text showing up. I don't know what it was, like telling you if you are whatever, whatever. I mean, it's showing info, but it's cluttering the top part. I want it to be really small, and with three dots, so we can click on it and show more information.

That this is the line "Watch Together · room … · 2 connected: …" at the top centre is an agent's reading of a screenshot.

## What the agent chose

- **At rest it is a tab at the upper edge of the window**, 14 pixels high: the dot for the connection and three dots. In Stremio's page the search field
  and the buttons begin 14 to 16 pixels from the edge, so the tab covers none of them.
- **A click opens it and another one closes it.** Open, it says what the line always said. It stays as it was put until the page is loaded again.
- **The mouse on the closed tab** shows the same text as a tooltip.
- **Without a connection the whole tab is red, and it stays there during a film.** Before, it went away after 3 seconds like everything else.
- **Otherwise it comes and goes as before**: during a film it goes with Stremio's own buttons after 3 seconds without the mouse, and elsewhere it
  only fades a little. New: it does not go while the mouse is on it, as somebody may be reading.
- **Only the tab takes clicks**, and they don't reach the film. It does not take the keyboard either: the space bar stays the player's.
- **Messages stay where they were**: "waiting for…" and the short notices, among them that somebody has joined.

## Set aside

- **No line at all**, as the round button already has the room, the number of people and a dot: the user asked for something to click on.
- **Closing by itself after a while**: the user would have to open it again to read on.

## See also

- [Issue 120](https://github.com/jaimeferj/stremiowt-rs/issues/120), [how our script gets into Stremio's page](script-in-stremio-page.md)
