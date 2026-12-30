# What Stremio's page looks like is tested in a browser without a window, with a stand-in for Stremio around it

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** agent
- **Built:** partly: the cameras, the volume of each person in the call, a page loaded again in the middle of a room, and one person's subtitle for everyone

The user wants [integration tests that don't slow down everything else](integration-tests-for-a-release.md#what-the-user-asked). This is how those for Stremio are made.

## What the agent chose

- **The whole program runs, and only Stremio is made up**: its app and server, the page and mpv are `interop/stand-in/`. Our program starts it as it starts the
  real one, through `flatpak`, and our hook, proxy and page script do in it what they do there. The tests drive it with the helpers of `interop/native/`.
- **The page is in a real browser, Chromium without a window.** The tests in Node (`crates/wt-stremio/src/tests/`) have a page too, but nothing in it has a
  place or a size.
- **A step goes to Chromium only if Node can't show it**:

| | Where |
|---|---|
| What the page script says and answers, what a click on one of its buttons sends, and when the panel is drawn again | Node, always |
| Where a picture is, what it covers, and whether it can be seen | Chromium |
| A real mouse: a drag, a corner, a click that must not reach the film, a slider that is held | Chromium |
| The window as full screen, and a page that is really loaded again with what it had remembered | Chromium |
| A subtitle on its whole way, from one page through both programs to the other page, and the notice under the mouse | Chromium. Stremio's player and its menu are the ones made up for Node |

- **The page is ours, with Stremio's measures.** The height of the player's bar, its keys and where it listens for the mouse are those of
  [Stremio's own page](https://github.com/Stremio/stremio-web), read once. None of its code is here.
- **Whoever carries the call is made up too** (`call.mjs`): the pictures are two JPEGs of 64 × 36, and whoever is in the call starts and stops talking all the
  time.
- **It runs in [our sandbox](tests-in-a-sandbox.md)**: no network, no screen, a profile that is empty and gone afterwards, and a port that the browser picks.
- **Two people have a sandbox each**, as at two computers: our program looks among all the programs of a computer for a Stremio that it has opened before, and
  would find the other person's. They are the people of `interop/native/proof.sh`, which does the same with the real Stremio, and what one says to the other
  goes through a proxy that writes it down. Around both is the home network that `evening` has, which leads nowhere.
- **Chromium is a tool for these tests, as Node is.** Nothing of it goes into the program or its downloads, and nobody needs it to build or use them. The
  tests take one that is on the computer already, and download none.
- **It runs for a release, by hand, and when our page or one of its few files changes.** Never in Check, and no pull request waits for it.
- **Its workflow is its own, beside Integration.** Of the 82 merges until 2026-12-30, 21 changed the page or one of these files, and 19 of those nothing that
  Integration looks at. They would have started its two jobs with Wine for nothing.

## What it can't tell

The real Stremio stays in `./check release`, because only that shows:

- Its real page: a new version may have another bar, another layer or another place where it listens.
- WebKitGTK on Linux and WebView2 on Windows. The first is another browser than Chromium, with its own way to paint and to give out the mouse.
- mpv: how the picture gets under the page, what it says and when, and any film.
- A window on a desktop: minimised, behind another one, or on a second screen.
- A camera, a microphone and a connection. For those there are [the calls between two programs](measure-calls-once.md).

## Not built yet

The rest of what `interop/native/proof.sh` shows.

## Set aside

- **Playwright or Puppeteer**: the first packages from npm in this repository, for a browser that takes orders over a WebSocket, which Node has.
- **jsdom**: it has no layout, so it knows no more than our page in Node.
- **The browser of `chromiumoxide` or another Rust library in `wt-interop`**: many dependencies, and `interop/native/` already says in JavaScript what a person does.
- **WebKitGTK's own test browser**: nearer to Linux's app, but on GitHub it would be installed for each run, and it isn't what Windows has.
- **Pictures compared with earlier ones**: another font or version of the browser changes them. We ask for a place, a size or the colour of one point.

## See also

- [Issue 93](https://github.com/jaimeferj/stremiowt-rs/issues/93), [how we test](../TESTS.md), [the cameras in Stremio](cameras-in-stremio.md)
