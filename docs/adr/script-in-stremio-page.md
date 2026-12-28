# Our script gets into Stremio's own page through one added script tag

- **Status:** proposed
- **Date:** 2026-12-28
- **Decided by:** agent
- **Built:** no: being built on the branch `stremio`

Proposed because it has a known problem, and [issue 8](https://github.com/jaimeferj/stremiowt-rs/issues/8) is comparing ways to solve it. This page is about Linux.

The user asked for "an easy connection with the Linux app, instead of relying on Chromium" ([quote](rust-version.md)). How to make it is the agent's choice.

## What the agent chose

- **Start the normal Stremio app with two additions**: a mark in the address of its page, and a few lines inside the app's own local server, which add our script tag to that page only.
- **It is the usual page with the usual address**, so the login and the settings are the usual ones.
- **Nothing is installed in Stremio or written to its profile.** Started from its own icon, it is untouched.
- **Stremio has to be restarted for this.** If it is open, the program says so and waits for a yes. It closes it through Stremio's own "quit", never by killing it.

## The known problem

The app's local server uses port 11470. If the original's streaming service already has that port, the app takes the next one and our script is not in the page. So far our program notices and refuses to start.

## Set aside

- **WebKit's inspector**, which the .NET patch uses. It opens a window that has to be closed, and leaves a debugging port open to every program on the computer. It stays as the fallback.
- **A fork of Stremio's app.** A second Stremio to install, build and keep up to date.
- **A page of ours on another port.** Another address means a second login and separate settings.

## Not built or not tested

- A film playing, the chat over the video, a profile with a login, a room with an original program, hardware decoding, other Linux distributions.

## See also

- [How it works](../STREMIO.md)
