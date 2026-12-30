# GitHub builds the programs to download, when a version gets its tag

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, voice and cameras on both systems; with 0.3.0 two people, one on Windows and one on Linux, saw each other

The [camera windows are gone](cameras-only-in-stremio.md), and with them their fonts and the two font licences.

## What the user asked

> Make the repo public so its easy to share the binaries. Upload the current binary assets for linux and windows

> include in them the voice chat

## What the agent chose

- **They are on the [releases page](https://github.com/jaimeferj/stremiowt-rs/releases)**: a `.tar.gz` for Linux, a `.zip` for Windows, and their checksums.
- **Everything somebody needs is in one archive**: our program, [the one for calls](voice-without-a-browser.md) next to it, where `install` looks for it, how to install, and the licences. The file still [installs itself](uninstall-keeps-films-and-settings.md).
- **GitHub's computers build them, not ours.** What is in a release is then the code that its tag names, and nothing of the computer or the person who made it. Built on the laptop, both programs held the paths of a home folder. It costs nothing, as the repository is public.
- **For Linux, on Ubuntu 22.04.** A program needs the C library it was built with, or a newer one. Built on the laptop, the program for calls started only on the newest systems.
- **For Windows, with [the same tools as every day](windows-tests-in-wine.md) for the main program.** For the call program, use Microsoft's tools on GitHub's Windows, with the C runtime built in. It has its own build already, and it can be tried there without Wine. The installer copies and removes both programs as it does on Linux.
- **A tag `v…` makes a release, on any branch.** So a version can be tried by friends before it is in `main`.
- **Before it is published, each archive is unpacked, installed, started and removed** on an Ubuntu and on a real Windows of GitHub, by a script. If that fails there is no release.
- **The licences of all the libraries are inside**, in `LIBRARIES.txt`, as they ask. `cargo-about` writes it. A library with a licence that is not in `downloads/licenses.toml` stops the build, so that none comes in without anybody noticing.
- **The licences of the fonts in the camera windows are accepted too**: the SIL Open Font License and the Ubuntu Font Licence. They cover the fonts, not our program, and their texts go into `LIBRARIES.txt`. The windows need letters for the names and for the sign that the camera is on.
- **Each one is a "pre-release"** until the full run with the real apps has passed ([issue 39](https://github.com/jaimeferj/stremiowt-rs/issues/39)).

## Set aside

- **Camera binaries with our own build of OpenH264.** Voice uses Opus. The camera build enables `iroh-live/openh264`, which enables the `source` feature of `openh264-sys2` and links the codec into our program. The [BSD licence](https://www.openh264.org/LICENSE.txt) allows redistribution with notices, but is not patent clearance. [Cisco's AVC terms](https://www.openh264.org/BINARY_LICENSE.txt) cover Cisco's own binary under conditions, not this build. Bundling their binary instead would not qualify either: it must be downloaded separately to the user's device, with user controls, attribution and the full terms. Until we choose another codec or settle licensing, the downloads workflow must not upload a program containing our own build of OpenH264, even as a test artifact. The check looks for `openh264-sys2/source` in the build for that target, not in the lock file shared by all systems. It does not rule out using a system codec.
- **Files built on the laptop**: see above. They would have been there sooner.
- **Packages** such as `.deb`, Flatpak or an installer for Windows: the program already installs itself.
- **Camera windows without fonts of their own**: they would have no text. The window library can also use the computer's fonts, which would show names in every script. That brings in more libraries, and we have not tried it.
- **Signing the Windows program**, so that Windows does not warn about it: it needs a certificate. Maybe later.
- **Programs for ARM and for macOS**: nobody asked.

## Not built or not tested

- **Each codec with real cameras.** They use [the graphics card's own](linux-cameras-in-the-graphics-card.md), and on Linux [Cisco's](linux-cameras-with-ciscos-codec.md) without it. With 0.3.0 two people, one on Windows and one on Linux, saw each other, but we don't know which codec that was.
- **The checks use test tones and a local relay, not real microphones or a film.** Before and after installing, the main program must find the call program and show its commands in `--help`. Two copies of the helper must each detect the other's tone.

## See also

- [`release.yml`](../../.github/workflows/release.yml), which does it, and [`downloads/`](../../downloads), with its scripts and texts
