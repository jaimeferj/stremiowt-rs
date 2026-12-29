# A new program in Rust, in its own repository, that uses the Stremio app and not Chromium

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes, on Linux: the program itself, tried with the real Stremio app in a sandbox, not yet with a film and friends

## What the user asked

> Check why Watch Together for Linux use chromium instead of the stremio app, and how could we make to use i

> Check whether we could make a rewrite or a new repo that uses other technology instead of .net for StremioWT

> Ill leave the main thread finishing the .net patch. Then create a rust project to implement StreamioWT using the same protocol version and everything, just in another language. […] and then allow for an easy connection with the Linux app, instead of relying on Chromium

## What the agent chose

- **Another language does not remove Chromium by itself.** The original controls Stremio through Chrome's debugging protocol, and Stremio's Linux app is not Chrome: it uses WebKit. So the link to the app is a piece of work of its own: see [how our script gets into Stremio](script-in-stremio-page.md).
- **It counts as the same protocol version.** The original refuses any other version, so when it changes its version, we are locked out of its rooms until we follow. See [the same protocol](same-protocol.md).

## Set aside

- **Only patching the original .NET program.** The agent advised doing this first. The user kept that patch in its own thread and asked for the Rust project as well.
- **A fork of Stremio's Linux app.** See [the script in Stremio's page](script-in-stremio-page.md).
- **Go or TypeScript.** The agent named them as possible; the user asked for Rust. No reason was written down.

## See also

- [What comes first](order-of-work.md)
