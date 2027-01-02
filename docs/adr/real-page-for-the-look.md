# How our panel looks is tested inside Stremio's own page, in both kinds of browser, without starting Stremio

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes

## What the user asked

> it seems like the UI that we are making broke because of how Stremio is showing our page or our tab. So maybe we need a way to test the UI faithfully.

And to the agent's proposal:

> yes, build it, starting with the decision record. Remember not to launch stremio for the test you make

## Why the stand-in did not see it

Stremio's page has one rule for every element: no `appearance`, no background, no border, `overflow: hidden`. Ours are in the same document, so it applies to
them too. The page of [the stand-in](stand-in-for-stremio.md) is ours and did not have that rule. There the slider of [issue 116](https://github.com/jaimeferj/stremiowt-rs/issues/116)
was complete. In Stremio's page only its knob is left, and the agent saw the same in both browsers.

Copying the rule into the stand-in helps with this one, and not with the next one: Stremio changes its page when it wants, and the last time was a day before this.

The user decided that it is built, and that Stremio is not started. The rest is the agent's.

## What the agent chose

- **`./check ui` opens the page that Stremio's app opens**, at the same address, with the script that our program would put there, byte for byte. The state
  is made up: no room, a room, a call, the chat, the roulette.
- **Not Stremio**: neither its app, nor its server, nor mpv. A few lines stand in for the server, and a second one for the connection to our program.
- **In both kinds of browser.** WebKitGTK is the one from the runtime of Stremio's app on Linux if that is installed, and else the computer's. Chromium stands for
  WebView2 on Windows, which is made of it.
- **It looks for what is wrong with any control, not with a list of them**, so a new button is tested without a new test:
  - it can be seen, nothing is over it, and its text is not cut off;
  - a real mouse does something to it: our program hears of it or the panel changes;
  - a slider has a track, and the part up to its knob looks different from the rest.
- **The player is Stremio's own, with its bar**, and a few lines in the page answer it as mpv would (`interop/ui/mpv.js`). The film is a picture behind the page, half
  bright and half dark. There nothing of ours may be over Stremio's words, buttons and sliders, or over something else of ours. Our open panel may: a person closes it again.
- **It leaves a picture of each state** in `target/ui/BROWSER/LOOK/`, for [each of the five looks](five-looks.md) with `--looks`, and for a smaller window with `UI_SIZE=420x640`. A person or an agent looks at them after changing how something looks. Whether it is nice is not something that a test says.
- **Stremio's page is downloaded and kept, not committed**: 18 MB, and its code is not ours. It is in the user's cache folder, for all checkouts. The browser has no
  network. What it asks for and is not there yet, a small program outside its sandbox gets from `web.stremio.com`, and from nowhere else.
- **An ordinary run takes the page that was kept**, so that it fails for what we changed. A release takes the newest, and so does GitHub, which has kept none.
- **When it runs**: by hand, for a release, and on GitHub when our page or the test changes. No pull request waits for it.
- **The stand-in stays**, for what needs both programs: rooms, a page loaded again, subtitles. This record replaces only its place as the test of the look.

## Set aside

- **Only the rule for every element, copied into the stand-in**: quick, and worth having. But it is again our idea of Stremio's page.
- **Starting the real Stremio**: the user does not want it, and it is slow. It stays [for a release](real-stremio-only-for-a-release.md).
- **Pictures compared with earlier ones**: another font, another version or Stremio's Christmas lights change them.
- **Playwright's WebKit**: it is not the GTK one, and a package from npm.

## What it showed

- On the page as it was, both browsers say of each volume slider that it "has no line to be seen, only a knob". With the change for issue 116 both say that all is right.
- A second fault that nobody had reported: a time next to a long name broke into "12:0" and "3". It is repaired here, and the test now looks for short words on two lines.
- In the player, three faults that nobody had reported. The room's line at the top was over the name of the film: [the small tab](small-line-at-the-top.md) repairs that.
  The chat bar's hint was over the time and the line of the film, and the last message was behind the bar. Both are higher now. Stremio also cut the bar's shadow into a rectangle.
- Eighteen states take about 45 seconds in Chromium and 80 in WebKitGTK. The way without the runtime, which GitHub uses, was tried in a container with Ubuntu 24.04.

## Not built or not tested

- The blur behind our panel: it is not in WebKitGTK's pictures, and Stremio's text shows through. Whether that is so in Stremio's app too, where a graphics card draws it, was not looked at.
- WebView2 itself, and what differs between it and Chromium.
- What Stremio puts over the film later: its menus, the next episode, the end.
- Whether the picture is right in front of a real film, which mpv draws under the page.

## See also

- [Issue 116](https://github.com/jaimeferj/stremiowt-rs/issues/116), [the stand-in for Stremio](stand-in-for-stremio.md), [how we test](../TESTS.md)
