# Our panel keeps its own text sizes, follows the window, and anybody can make it wider or its text larger

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** agent
- **Built:** yes

## What the user asked

> the image you sent me is okay, but when actually using the V app, the text normally gets cluttered. They don't really look correct. I think it's the text size. I don't know if we can resize the pop-up menu where everything is showing, but maybe we need some way to adapt correctly.

On 2026-12-30, in [issue 119](https://github.com/jaimeferj/stremiowt-rs/issues/119).

## Why it looked wrong

It was the text size. Our panel is inside Stremio's page, and Stremio has a rule for every element: `* { font-size: 1rem; overflow: hidden; word-break: break-word; … }`. So the sizes that we gave to a row or a button never reached the text in them, and a name could get as narrow as one letter instead of moving something else to the next line. Our test pictures had no such rule.

## What the agent chose

- **Inside the panel, Stremio's rule is undone once, for everything**, not in each place where it shows.
- **One set of sizes**: three for text (title, text, small) and four distances (4, 8, 12 and 16 pixels), named at the top of the panel's styles. Only a few small signs have less around them.
- **What does not fit goes to the next line whole.** What is said about a person is under their name, and a button that has no room next to a long name goes below it. A word is only broken when it is longer than the line.
- **It follows the window.** On a large window the panel grows as much as Stremio's own text does. On a small one it is never wider or higher than the window. What is in it, and in the button, also follows Stremio's own interface scale; before, that scale could put the panel's top outside the window.
- **Both ways to make it larger, because they solve different things.** `A−` and `A+` at the top change the size of everything in the panel. Dragging its free edge changes only the width, for long names.
- **Both are remembered on that computer**, in Stremio's page, next to where the button was moved to. Nobody else in the room sees them.
- **A drag goes on when the panel is drawn again**, because the edge is not part of what is drawn again.

## Set aside

- **Only dragging.** The text would stay as small as it is.
- **Only a text size.** A long name and a volume may still want a wider panel.
- **Changing the height too.** The panel is as high as what is in it, up to the window, and the rest scrolls.
- **Sizes that follow the panel's width.** Somebody who wants more room for names would get larger letters instead.

## Not built or not tested

- The chat bar, the roulette's own screen and the button that opens the panel do not follow `A−` and `A+`.
- Tried in Stremio's real page, in Chromium and in WebKit, not in the installed Stremio.

## See also

- [How the page's files work](../STREMIO.md)
- [How the look is tested in Stremio's real page](stand-in-for-stremio.md)
