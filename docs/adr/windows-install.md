# On Windows too, the program is one file that installs and removes itself

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** no: being built on the branch `app-windows`

The same commands and the same rules as [on Linux](install-from-one-file.md). This page is about what differs.

## What the agent chose

- **It writes three things, all with our name and all of the person**: the program in `%LOCALAPPDATA%\Programs\stremiowt-rs\`, "Watch Together (stremiowt-rs)" in the Start menu, and an entry in Windows' list of installed apps. That is where people look for how to remove a program.
- **No administrator rights**, no service, nothing that starts by itself, no kind of link, and `PATH` stays as it is. The installer prints the whole path to type in a terminal.
- **Removing it from that list asks in a small window**, with the same text as in the terminal: what goes, what stays.
- **Installing over one that is running works.** Windows does not let anybody replace the file of a running program, but it can be renamed. The old one goes the next time something is installed or removed.
- **The program can remove itself.** Windows does not allow that directly either, so a copy in the folder for temporary files waits until it has ended, deletes it, and goes too. The crate `self-replace` does this.
- **Stremio may stay open** while ours is removed. It is the person's normal Stremio, and unlike on Linux nothing of ours is in its folders.

## Set aside

- **An installer such as MSI or Inno Setup**: a second program to build and to trust, for three things that the program can write itself.
- **Adding our folder to `PATH`**: it changes a setting that other programs share, and few people on Windows will use the commands.

## Not built or not tested

- **SmartScreen warns about programs that nobody has signed**, and ours is not signed. The same goes for some antivirus programs. Neither can be seen under Wine.
- There is no file to download yet.

## See also

- [Next to the original](next-to-the-original.md), [what each program uses](../SIDE-BY-SIDE.md), [the program on Windows](windows-program.md)
