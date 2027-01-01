# The program has five looks, Front row is the first one, and each person chooses their own

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes: tried in Stremio's own page with both kinds of browser, without Stremio and with no real film behind it

It replaces how everything of ours looks in Stremio: the panel, the line at the top, the chat, the roulette and the messages. What they do stays.

## What the user asked

> make 5 mock ups designs for this project UI/UX with complete workflows. I want it to look sharp, modern, really good [...] The current design can be thrown again completely, you own it

> Take into account how our project is drawing inside another app for the designs

And when they had seen the five, on 2026-12-30:

> i like 2, 1, 5 in that order. maybe you can implement all, put 2 as the default and allow the user to select the theme

On 2027-01-01, when the agent had understood only those three:

> when i send implement all, i meant all 5

## What the agent chose

- **Front row** (2): a column at the right edge, and the room is a row of seats where people sit. **Subtitles** (1): a drawer from the top
  edge with large sentences, and over the film words look like subtitles. **Windows** (5): a strip at the right edge with a lit window for each person.
  **On air** (3): captions of live television, at the lower left. **House lights** (4): one bright page before the film, and little light during it.
- The looks share the same elements and the same code, and a look is a style sheet with small drawings. So a new function works in all five,
  and the tests of what the panel does need no look.
- The choice is in the panel, on each computer, and is not sent to anybody.
- What stays on the screen or comes by itself never covers Stremio's words, buttons, times or subtitles. Something large that a person opens may.
- No blur, no glows and few layers: the film is behind the page, and each of these costs the graphics card something in every picture.
- The fonts are in the program, because Stremio's own are for Stremio and a page of ours asks no other server. Only the letters of the languages
  that they draw well are in them; the other languages use the font of the computer. Their licence goes with each download: `downloads/fonts.txt`.
- [The small tab at the top](small-line-at-the-top.md) has one mark for each person beside its three dots. What it opens also has buttons for the participants, the call and the chat.
- In a narrow or low window the panel takes all of it and is one page to scroll. Only the last message is then shown, for a moment, at its foot, and the
  cameras stand in a row under it. The smallest window that we look at is 400 × 360.

## Set aside

- A page of its own for each look: it would be the same program five times.

## Known

- In the smallest window a notice can lie for a few seconds over the last message while somebody writes in the chat.

## See also

- [Cameras over the film](small-cameras.md), [the line at the top](small-line-at-the-top.md), [the sizes of the panel](panel-fits-and-grows.md).
