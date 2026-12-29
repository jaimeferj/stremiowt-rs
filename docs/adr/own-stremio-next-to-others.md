# Our program opens a Stremio of its own, next to any other

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** no: tried with the real Stremio app in a sandbox, being built on the branch `stremio`

This is about Linux. The user has not been asked about it, and the part they may care about is the shared profile, below. The reason is what they asked in [issue 8](https://github.com/jaimeferj/stremiowt-rs/issues/8):

> i want the app to work without uninstalling the original one, working side-by-side, so it is easier to install, without having to uninstall the other one.

## Why something had to change

Stremio's page always comes from port 11470 of the computer. The first Stremio, or the original's streaming service, takes that port. A second Stremio got its page from the first one's server, without [our script](script-in-stremio-page.md). And Stremio allows only one open window: opening it again only brings the first one to the front.

## What the agent chose

- **An open Stremio is left alone and ours opens next to it.** Our program never closes a Stremio that it did not open, and never asks anyone to.
- **Our Stremio always gets its page from its own server.** Its page keeps the usual address, so the login and the settings are there. A small proxy inside our Stremio's server answers for that address, for our Stremio only. It listens on this computer only, and gives nothing to websites that find its port.
- **Our Stremio never takes port 11470.** The original and a normal Stremio can always have it, whichever starts first.
- **Our Stremio starts without the desktop's message bus**, which is what makes it a separate one.
- **The same way in every case**, also when no other Stremio is open.
- **One of ours that is still open from last time is waited for.** Quitting our program leaves its Stremio open, because somebody may be watching a film in it. Started again, the program would open a second one, and both would keep their films in one folder and could delete each other's. So it says that the old one is still open, does not close it, and goes on by itself once it is closed.

## Two Stremio open at once share one profile

Each one keeps the library and the settings in memory. When it saves, it writes all of the library, or all of the settings and add-ons, over what the other one saved, even minutes earlier. This happened in tests, in both directions: films added to the library, how far a film got, add-ons and settings were gone after reopening. The profile's files stayed sound.

- **Our program says so once when it starts and finds a Stremio open**: what can be lost, and that closing one of the two avoids it. Then it goes on.
- The original's streaming service alone does not use the profile, so it needs no notice. A Stremio opened after ours gets none.
- With a Stremio account, the library and the add-ons should mostly come back from the account. That is only what Stremio's source says; it was not tested.

## What our Stremio loses

- Keeping the screen on while a film plays, and opening links in the browser. Our program has to do both.
- Media keys, its tray icon and going on in the background.

## Set aside

- **Give our page port 11471 instead.** Tried: the login is lost and the player says that the stream is not supported.
- **Restart the open Stremio**, as planned before. When it was opened with the original, that would cut the original's film.
- **A separate profile for our Stremio.** Nothing is ever lost, but it means a second login and separate settings. It is what to do if sharing the profile causes trouble.
- **A separate Stremio only when another one is open.** Then a normal Stremio opened after ours would only bring ours to the front, which was seen in a test.

## Not built or not tested

- Nothing of this is in the program yet. Keeping the screen on, opening links and the notice are not even tried.
- A real login, real torrents, casting, a film in another player, and a room of the original going on meanwhile.
- Typing accents and ñ in the chat, and the dark theme and the cursor. They may depend on the message bus.
- A computer that already goes through a proxy: ours has to pass requests on to it.
- Both keep films in one folder while they play. When it is full, one may delete the other's oldest files.

## See also

- [Next to the original](next-to-the-original.md), and [how the link works and how to repeat the tests](../STREMIO.md)
