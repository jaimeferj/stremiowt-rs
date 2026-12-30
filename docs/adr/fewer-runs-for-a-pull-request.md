# The network is measured, and the downloads are tried, only for a change that can alter what they show

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes

This adds to [the limits on the network](network-limits.md) and to [the downloads](downloads-from-github.md): what they do stays the same.

## What the user asked

> Having integration tests its okay, but should not slow the main flow normally.
> I think we should create those integration tests, and reserve them just for releases or when something specific is touched, very special cases

> I want fast iterations overall!

Before that they had asked [to measure each change on the network](network-limits.md#what-the-user-asked). So it stays, and only starts for less.

## What the agent chose

- **Network use starts for the crates that `wt-bench` is built from.** It isn't built from `wt-app`, `wt-call`, `wt-direct`, `wt-install`, `wt-privacy` or
  `wt-stremio`, so its numbers are the same with any change there. The translations don't start it either: it measures in French, and there each text is its own key.
- **The list says what doesn't start it**, so a new crate does until somebody writes it down.
- **A draft doesn't start it**, as [the user decided for the others](checks-wait-until-ready.md). It had been forgotten.
- **Downloads doesn't start for a text of its own**: how to install on Linux and on Windows, and what the releases page says.
- **Check, Windows calls, Integration and the stand-in stay as they are.** Each already looks only at what a change touches.

## What no longer runs, and who finds it

| What no longer starts | What it could find | Where that is found now |
|---|---|---|
| Network use, for a change only in those six crates or in the translations | Nothing about the network | If `wt-bench` ever needs one of the six, `Cargo.lock` changes, and with it the workflow starts. Whoever does that takes the crate off the list |
| | Translations that don't compile | Check, in the same pull request |
| | A crate that needs something new, without its `Cargo.lock` | The next change that starts Network use, or the next Downloads: both build with `--locked`, and Check does that only for `wt-call` |
| Network use, for a draft | More bytes than the limit | The same, once it is ready, and again on `main` |
| Downloads, for how to install | A text that is missing or empty | When there is a tag, before anything is published: without it there is no release |
| Downloads, for what the releases page says | Nothing: only a tag reads it | As before: whoever writes it reads it |

So two mistakes are found later than before: a text on how to install that somebody deletes, at the release, and a forgotten `Cargo.lock`, by the next change that is built with `--locked`.

## What it saves

Of the 88 merges until 2026-12-30, by the files that each one changed:

| | The list before | The list now | Each takes |
|---|---|---|---|
| Network use | 71 | 48 | 85 seconds |
| Downloads | 17 | 11 | 19 minutes |

These are not runs: 23 of the 71 and 3 of the 17 are older than their workflow.

A pull request doesn't wait less for Check, which takes longer than Network use and runs beside it. One that changes a text of the downloads ends in about 2 minutes
instead of 19.

Since [the original's code is gone from it](original-only-when-asked.md), Check ends in 121 seconds and all its computers together take 9 minutes, the medians of 11 pull
requests. The three before took 117, 140 and 413 seconds (one job of the last ran twice), and 12 to 13 minutes.

## Set aside

- **Network use only for a release.** The user asked for it on changes, and a program that got heavier is easier to repair on the day it happens.
- **Not measuring for a change that is only in the tests.** `wt-bench` reads one of the files in `wt-roulette/tests`, and it would have saved 3 more of the 88.
- **`wt-bench` in `./check release`.** `main` has been measured with each change that can alter it.

## Not built or not tested

- That GitHub reads the lists as we do. The first pull requests after this one will show it: one that is only about Stremio's page starts no Network use.

## See also

- [Integration tests for a release](integration-tests-for-a-release.md), [issue 93](https://github.com/jaimeferj/stremiowt-rs/issues/93)
