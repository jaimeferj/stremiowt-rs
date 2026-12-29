# Our script gets into Stremio's own page through one added script tag

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** agent
- **Built:** yes, on Linux; the program that uses it is on another branch

This page is about Linux. It was only proposed until there was [a way to open Stremio next to another one](own-stremio-next-to-others.md): without it, the script does not arrive when something else has Stremio's port.

The user asked for "an easy connection with the Linux app, instead of relying on Chromium" ([quote](rust-version.md)). How to make it is the agent's choice.

## What the agent chose

- **Start the normal Stremio app with two additions**: a mark in the address of its page, and a few lines inside the app's own local server, which add our script tag to that page only.
- **It is the usual page with the usual address**, so the login and the settings are the usual ones.
- **Nothing is installed in Stremio or written to its profile.** Started from its own icon, it is untouched.
- **An open Stremio is left alone.** Ours [opens next to it](own-stremio-next-to-others.md). The first plan was to ask the person to restart it.

## Set aside

- **WebKit's inspector**, which the .NET patch uses. It opens a window that has to be closed, and leaves a debugging port open to every program on the computer. It stays as the fallback.
- **A fork of Stremio's app.** A second Stremio to install, build and keep up to date.
- **A page of ours on another port.** Another address means a second login and separate settings.

## Not built or not tested

- The chat over the video, a profile with a login, a film from a real torrent, a room with an original program, hardware decoding, other Linux distributions.
- Starting it through the real `flatpak run`: one sandbox does not start inside another, so the tests start the same app with the same options in another way.

## See also

- [How it works, what the script changes and what was tried](../STREMIO.md)
- [What happens to the film if our program dies](film-goes-on-if-we-die.md)
