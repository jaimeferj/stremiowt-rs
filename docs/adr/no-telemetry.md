# No telemetry, and nothing goes to the original author's servers

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** yes, on Linux; the page's script and Windows are not recorded

## What the user asked

> We should not report telemetry to the original server stremioWT server!

> we shouldnt use the original authors server for anything

And later, about the error reports of `cloudflared`:

> i mean to the original authors server, if we have telemetry to cloudflare that ok

## What the agent chose

- **Wider than the request: no telemetry to anybody.** Also no install id, no bug reports, no updater, and not even the "opt out" message that the original sends.
- **The author's addresses are not in the code.** Short codes and GIF search need a server and have none: see [that decision](short-codes-and-gifs-off.md).
- **Every outside service is listed**, with its reason, in the README and in the checks. A new one has to be added there first.
- **Tests watch over it.** They read the code, and run a host and a guest without a network to record whom they try to reach.
  The program itself is recorded too: installed, started, used from other terminals, and removed.
- **The original's code only runs without a network** in our tests, because it reports by default. `/run` is hidden there too:
  through it, `systemd-resolved` looked up names outside from a sandbox without a network, on two of our computers.
- **Every room we compare with the original is recorded too**, with our program only. It takes three minutes, so it has its
  own command: `cargo test -p wt-privacy --test rooms -- --ignored`.

## What it does not cover

- `cloudflared`, Cloudflare's tunnel program, sends its own error reports to Cloudflare through `sentry.io` when it fails.
  The user is fine with that. We start it with its updates off, and the README names the reports.
- What Stremio and its add-ons contact.

## Not built or not tested

- The program is recorded without a session bus and without Stremio's window. Its tray icon, its notifications and the clipboard
  talk to the desktop of this computer.
- Without a network the program finds no address for a direct connection, so it never gets to asking iroh's servers there. The
  test of a host and a guest gives it an address and sees it ask.
- What our script contacts while it runs in Stremio's page is not recorded yet.
- The checks run on Linux only. They read the code for Windows too, but nothing records what the program contacts there.
- The tests use a stand-in for `cloudflared`. What the real one contacts was read in its source, not recorded.

## See also

- [What the program contacts](../../README.md), [issue 5](https://github.com/jaimeferj/stremiowt-rs/issues/5)
