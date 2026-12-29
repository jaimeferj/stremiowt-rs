# The Windows tests can also run the real Stremio 5, as a step of its own

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes

## What the user asked

Asked whether the test container may install WebView2, which comes with Microsoft's licence:

> ok, in another issue to improve testing

Asked whether Stremio 4 has to work too:

> 5 is enough

## What the agent chose

- **Only for whoever asks for it.** It downloads about 500 MB and takes minutes, so the daily tests stay as they are, with a stand-in page.
- **An image of its own, with Wine 11.** WebView2 needs a Windows call that the Wine 10 of the other images lacks. Only the 64-bit half is installed.
- **Nothing of Microsoft's or Stremio's is in the repository.** Both are downloaded from their makers when the image is made, and checked. The image must not be published: their licences don't let us hand them on.
- **Stremio's installer is unpacked, not run.** It is a 32-bit program, and there is no 32-bit Wine here.
- **One address can be reached: `web.stremio.com`**, where the app gets its page. Everything else, the original author's servers included, stays out of reach. The profile is new each time and nobody logs in.
- **It checks play, pause, seek and position**, with a film made on the spot, through a debugging port as [our program will](windows-debugging-port.md).

## Set aside

- **32-bit Wine**, which would run the installer: the image cannot be saved on this computer.
- **WebView2's normal installer.** It fetches the newest version, so what is tested would change by itself.
- **A copy of Stremio's page** kept here, to need no network at all: it is Stremio's to hand on, and it would grow old.

## Not built or not tested

- **How it looks and sounds.** The film can be seen in the window, but Wine draws without the graphics card and there is no sound card.
- **Logging in, add-ons and a film from the Internet.** Nothing of that can be reached from there.
- **The original's own Windows program** in front of this Stremio. In [the rooms](../INTEROP.md#the-whole-program) it is our program, and the original
  is on Linux.

## See also

- [Issue 11](https://github.com/jaimeferj/stremiowt-rs/issues/11), [Windows is tested from Linux](windows-tests-in-wine.md), [Building and testing for Windows](../WINDOWS.md#stremio-5-itself)
