# What Stremio's page looks like is tested in a browser without a window, with a stand-in for Stremio around it

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** agent
- **Built:** yes: the cameras, the volume of each person in the call, a page loaded again in the middle of a room, one person's subtitle for everyone, the chat, the role of the host, and leaving

The user wants [integration tests that don't slow down everything else](integration-tests-for-a-release.md#what-the-user-asked). This is how those for Stremio are made.

Whether our panel looks right is tested [in Stremio's own page](real-page-for-the-look.md) instead, because this one hid a slider that had no track there.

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
| Real keys: what somebody types in the chat, while the page listens for the same keys | Chromium |
| The question who hosts, over the film, and that no film notices the answer | Chromium |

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

## Where the rest of `proof` is found

`interop/native/proof.sh` has two people in a room with the real Stremio. What they do, and what has to come of it, is also looked for without Stremio, most of it always. What only `proof` can tell is in the table too:

| What `proof` shows | Where it is found without Stremio |
|---|---|
| One person opens a film, pauses, goes on and jumps, and the other's film follows | Always: `evening`, with both programs, and `rooms` |
| Each of these is told once, and nothing that comes from the room is told again | Always: the page in Node |
| The next episode, and that it doesn't get the time of the last | Always: the page in Node, and `rooms`. The player's own key for it is Stremio's |
| The chat arrives once | Always: `rooms`. Here: that no film notices its keys |
| With host controls on, a guest's film comes back, and the host's doesn't notice | Always: `rooms`, and the page in Node for the switch in the panel |
| The role of the host goes to someone else and back | Always: `rooms`, and the page in Node for the buttons. Here: that no film notices |
| Somebody declines it | Always: the tests of `wt-app`, and the page in Node for the button |
| Whoever leaves has their film back where it was, and the other's goes on | Here |
| Two of ours talk over one stream, or in numbered requests where none gets through | Always: `rooms` looks for the one stream, and `polling` for the numbered requests. That every message after the start goes that way: only in `proof`, for a release |
| A room where no stream gets through (`requests`) | Always: `polling`, which has the scenarios of `rooms`. What the players do there: only in `proof`, for a release |
| No film ends up at a speed of ours (`apart`) | Always: the page in Node |
| How close the players of three people are, and how soon (`apart`) | With a made-up player always: the page in Node. With real ones: only in `proof`, for a release |
| What we cost while a film plays, and lost pictures (`numbers`) | Only in `proof`, when somebody asks: [nothing waits for those numbers](message-costs.md) |
| A room with the original's program (`host`, `guest`) | [Only when somebody asks](original-only-when-asked.md) |

So those steps aren't repeated here.

## Set aside

- **Playwright or Puppeteer**: the first packages from npm in this repository, for a browser that takes orders over a WebSocket, which Node has.
- **jsdom**: it has no layout, so it knows no more than our page in Node.
- **The browser of `chromiumoxide` or another Rust library in `wt-interop`**: many dependencies, and `interop/native/` already says in JavaScript what a person does.
- **WebKitGTK's own test browser**: nearer to Linux's app, but on GitHub it would be installed for each run, and it isn't what Windows has.
- **Pictures compared with earlier ones**: another font or version of the browser changes them. We ask for a place, a size or the colour of one point.

## See also

- [Issue 93](https://github.com/jaimeferj/stremiowt-rs/issues/93), [how we test](../TESTS.md), [the cameras in Stremio](cameras-in-stremio.md)
