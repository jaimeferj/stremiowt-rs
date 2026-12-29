# No telemetry, and nothing goes to the original author's servers

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes, on Linux; Windows is not recorded

## What the user asked

> We should not report telemetry to the original server stremioWT server!

> we shouldnt use the original authors server for anything

And later, about the error reports of `cloudflared`:

> i mean to the original authors server, if we have telemetry to cloudflare that ok

## What the agent chose

- **Wider than the request: no telemetry to anybody.** Also no install id, no bug reports, no updater, and not even the "opt out" message that the original sends.
- **The author's addresses are not in the code.** Short codes and GIF search need a server and have none: see [that decision](gif-search-and-invite-page-off.md), and [what short codes use since then](short-codes-in-irohs-lookup.md).
- **Every outside service is listed**, with its reason, in the README and in the checks. A new one has to be added there first.
- **Tests watch over it.** They read the code, and run a host and a guest without a network to record whom they try to reach.
  The program itself is recorded too: installed, started, used from other terminals, and removed.
- **The original's code only runs without a network** in our tests, because it reports by default. `/run` is hidden there too:
  through it, `systemd-resolved` looked up names outside from a sandbox without a network, on two of our computers.
- **Every room we compare with the original is recorded too**, with our program only. It takes three minutes, so it has its
  own command: `cargo test -p wt-privacy --test rooms -- --ignored`.
- **Film posters only come from `*.metahub.space`**, where Stremio's catalogue keeps them. The original loads whatever
  `https` address comes with a film, and in a room a film can come from somebody else: they could have everybody's Stremio
  ask a server of theirs, which then sees each IP address. A film with another poster shows its name only. GIFs in the chat
  had such a rule already. To undo it: `posterUrl` in `inject.js`.
- **Our script is recorded in the real Stremio**, in the sandbox of `interop/native`. The person's own proxy is a stand-in that
  writes down every address the page asks for and lets none through. Each part of the script that shows a picture or asks for
  something has a step with the exact hosts it may contact, and none may open the browser. It needs the app from Flathub, so it has its own command too:
  `cargo test -p wt-privacy --test page -- --ignored`.

## What it does not cover

- `cloudflared`, Cloudflare's tunnel program, sends its own error reports to Cloudflare through `sentry.io` when it fails.
  The user is fine with that. We start it with its updates off, and the README names the reports.
- What Stremio and its add-ons contact.

## Not built or not tested

- The program is recorded without a session bus and without Stremio's window. Its tray icon, its notifications and the clipboard
  talk to the desktop of this computer.
- Without a network the program finds no address for a direct connection, so it never gets to asking iroh's servers there. The
  test of a host and a guest gives it an address and sees it ask.
- The recording of the page has no film that plays and no subtitle of an add-on. Our script gets a subtitle only from the address
  that Stremio's own list has for it.
- Nothing answers in the recordings, so they do not see where an answer sends us next. `cinemeta-catalogs.strem.io` was missing
  from the list because of that, until we asked the real catalogue. GitHub's download is the other one we know of.
- The checks run on Linux only. They read the code for Windows too, but nothing records what the program contacts there.
- The tests use a stand-in for `cloudflared`. What the real one contacts was read in its source, not recorded.

## See also

- [What the program contacts](../../README.md), [issue 5](https://github.com/jaimeferj/stremiowt-rs/issues/5)
