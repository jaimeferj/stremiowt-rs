# On Windows too, the program is one file that installs and removes itself

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, tests under Wine and a Windows check of installation, help, version, voice and removal

The same commands and the same rules as [on Linux](uninstall-keeps-films-and-settings.md). This page is about what differs.

## What the agent chose

- **It writes three things, all with our name and all of the person**: the program in `%LOCALAPPDATA%\Programs\stremiowt-rs\`, "Watch Together (stremiowt-rs)" in the Start menu, and an entry in Windows' list of installed apps. That is where people look for how to remove a program.
- **If `stremiowt-rs-call.exe` is next to it, it comes along.** The installer copies, updates and removes both together, as [on Linux](uninstall-keeps-films-and-settings.md). If there is no call program in the download, it keeps any previous one and says so.
- **No administrator rights**, no service, nothing that starts by itself, no kind of link, and `PATH` stays as it is. The installer prints the whole path to type in a terminal.
- **Removing it from that list asks in a small window**, with the same text as in the terminal: what goes, what stays.
- **Installing over one that is running works.** Windows does not let anybody replace the file of a running program, but it can be renamed. The old one goes the next time something is installed or removed.
- **The program can remove itself.** Windows does not allow that directly either, so a copy in the folder for temporary files, or in `Programs` if that is on another disk, waits until it has ended, deletes it, and goes too. The crate `self-replace` does this.
- **Stremio may stay open** while ours is removed. It is the person's normal Stremio, and unlike on Linux nothing of ours stays in its folders.
- **One at a time installs or removes**, and on Linux too. `%LOCALAPPDATA%\stremiowt-rs.installing` is there meanwhile, and goes with whoever made it. An empty one, as a power cut leaves it, serves as it is, and stays. Anything else with that name is not ours: it stays, and nothing is installed or removed until the person moves it. On Linux it is a lock on the home folder, which leaves no file.
- **It does nothing if the program's folder is a link**, because what is there may be somebody else's.
- **There is no `--everything`.** On Linux it takes the whole data folder, after making sure that no link leads from there to somebody else's files. Windows has more kinds of links, and the Wine of the daily tests makes none, so nobody could show that it would be safe. Settings and what the roulette remembers stay, and it says where. That folder can be deleted by hand: `%LOCALAPPDATA%\stremiowt-rs`.

## Set aside

- **An installer such as MSI or Inno Setup**: a second program to build and to trust, for three things that the program can write itself.
- **Adding our folder to `PATH`**: it changes a setting that other programs share, and few people on Windows will use the commands.

## Not built or not tested

- **SmartScreen warns about programs that nobody has signed**, and ours is not signed. The same goes for some antivirus programs. Neither can be seen under Wine.
- What happens if somebody replaces one of our folders with a link to another: the tests for it (`links_between_our_folder_and_theirs` and the one before it) wait for a real Windows.

## See also

- [Next to the original](next-to-the-original.md), [what each program uses](../SIDE-BY-SIDE.md), [the program on Windows](windows-program.md)
