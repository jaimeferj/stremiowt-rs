# Integration tests run for a release, when their own part changes or when somebody asks, and one command runs a release's

- **Status:** accepted
- **Date:** 2026-12-30
- **Decided by:** user and agent
- **Built:** yes: `./check release`, the workflow Integration, and the tests with [a stand-in for Stremio](stand-in-for-stremio.md)

## What the user asked

> Idk if testing for the performance of the camera and bandwidth is something that should be metered in every release or PR. We should make an integration test, and fake what would happen if the bandwidth is lower, faking it probably is best.
> Same with other integrations with stremio. Having integration tests its okay, but should not slow the main flow normally.
> I think we should create those integration tests, and reserve them just for releases or when something specific is touched, very special cases

And right after:

> I want fast iterations overall!

## What the agent chose

- **Three kinds of tests**, and `check` or a workflow says which is which:

| | Which | Where the list is |
|---|---|---|
| Always | the small tests, our page in Node, the evening, and the rooms with only our program | `core` in `check` |
| When what they look at changed | the recorded rooms, Windows, the voice program | the list of folders in `check` |
| For a release, or when somebody asks | the integration tests with a stand-in, the calls between two programs, and everything with the real Stremio | `interop/release.sh` |

- **Those with a stand-in also run when one of a few files changes**, in a workflow of their own, Integration. No other pull request starts it, so none waits for
  it. So far it has the whole workspace under Wine, and whom the whole program contacts there. Of the 79 merges until 2026-12-30, 12 changed one of its files.
- **On GitHub it also starts by hand and with a release's tag.** The downloads don't wait for it: they are a pre-release until the full run has passed.
- **`./check release` runs everything for a release, in order**, on a computer of ours: what `./check pr` has, whatever changed; the size; the calls; and
  the real Stremio on Linux and on Windows. It goes on after a failure, and at the end says of each whether it passed, failed or was skipped, and why.
- **It ends with 0 only if everything passed**, with 1 if something failed, and with 2 if something was skipped. A run that skipped the calls because the codec
  isn't there is not a release that was tested.
- **What passed doesn't run again for the same commit**, so that a second try takes minutes. The exception is the check of the sandbox: it runs each
  time that something is to start in there, and without it nothing opens Stremio.
- **It never opens Stremio on somebody's desktop.** Everything with the real app is in the sandbox or the container that it already had.
- **It names what it leaves out**, with the command: [the original's code](original-only-when-asked.md), and the two long measurements of what we cost. The user
  said that [20 minutes of measuring "is too much"](message-costs.md#what-the-user-asked). What they asked for instead, `wt-bench messages`, takes seconds.
- **A slow connection is made up**, on a made-up clock, in the small tests of the voice program. Between two real programs only one narrow line is left, for
  a release.

## What it costs

- **A change that breaks a crate it doesn't touch, only on Windows, is found at the release** or when somebody starts the workflow. That was so before.
- **The full run needs a computer that is set up for it**: Stremio's Flatpak, Docker, the two earlier voice programs and Cisco's codec. Nobody knows yet how
  long it takes; more than an hour is likely.

## Set aside

- **`make -k`, or a program that runs tasks** (`just`, `cargo-make`). Both can go on after a failure. Neither takes turns with the other checkouts, remembers what
  passed for a commit or tells a skip from a pass, which `check` already did or needed.
- **The calls and the real Stremio on GitHub.** The calls are measured in real time, on a computer that does nothing else, and need Cisco's codec, which we don't pass on. Nobody
  tried Stremio's Flatpak there.
- **The integration tests in Check, but not required.** The pull request would still show them as running, and they would take computers from the others.

## Not built or not tested

- The whole of `./check release` has not run yet: nobody is making a release. Its test (`interop/test-release.sh`) has a stand-in for every command.
- Nothing is left to build. The slow connection is made up in the voice program's own tests, which run when that program changes: [the camera waits for the connection](camera-waits-for-the-connection.md).
- What still needs a person, or no command has: [issue 39](https://github.com/jaimeferj/stremiowt-rs/issues/39).

## See also

- [Issue 93](https://github.com/jaimeferj/stremiowt-rs/issues/93), [how we test](../TESTS.md)
- It builds on [the real Stremio only for a release](real-stremio-only-for-a-release.md) and [the calls between two programs](measure-calls-once.md), and
  replaces neither.
