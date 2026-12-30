# Every change is measured on the network, and one that costs more than its limit does not pass

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, and it has run on GitHub

It no longer starts for every change to the code: [only for one that can alter the numbers](fewer-runs-for-a-pull-request.md).

## What the user asked

> In that issue put also a way to measure the network fingerprint of my solution, performance etc, as the t3code CI checks them (check it for ideas!!)

## What the agent chose

- **A program of ours, `wt-bench`, plays fixed situations** with the real relay and real sessions on one computer: joining, watching, pausing, changing the film, chatting, losing the connection, and rooms of 2 to 20 people. Each is played in 3.6 and in [our faster way](fast-protocol.md).
- **Made-up time.** Two hours pass in seconds, and a busy computer gives nearly the same counts as an idle one. That is what lets a limit be close to the number.
- **The limits are in the repository** (`crates/wt-bench/limits.json`), 15 % above what was measured, and 5 % for a whole film. Whoever needs more has to change that file, so it shows.
- **Each change is compared with `main`** in a table on the page of the run.
- **It is the first automatic check on GitHub.** It runs on Linux only, as one job of at most 15 minutes, and only when the code changes.

## What it costs

It runs on every push to `main` that touches the code, and on pull requests. The first took 2 minutes, most of them to build.

## Set aside

- **Running every test on GitHub too.** It would cost many more minutes, and the tests already run before each merge. That can be another decision.
- **A comment on each pull request**, as T3 Code does. The table is on the page of the run, one click away, and a comment would need the right to write to the repository.
- **Limits for processor and memory.** They change from one computer to another, so they are [measured apart](message-costs.md).

## Not built or not tested

- The comparison with `main` on GitHub. There is nothing to compare with until this is on `main`.
- What Cloudflare and encryption add. That is measured by hand, through a real tunnel.
- A room with both protocols: each guest costs there what they cost in a room of their own kind.

## See also

- [How it measures, and what each number means](../BENCH.md)
- [The other tests run on GitHub too](check-on-github.md)
- [Issue 4](https://github.com/jaimeferj/stremiowt-rs/issues/4)
