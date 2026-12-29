# On Windows it is the same program, with a named pipe, an icon near the clock and no window of its own

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, tried under Wine only

The user asked for Windows ([quotes](windows.md)). How the program does there what it does [on Linux](one-copy-in-the-foreground.md) is the agent's choice.

## What the agent chose

- **One program, and only what Windows does differently is written twice**: folders, the pipe, the icon, notifications, how it hears that it has to end. What the menu offers, how a command is handed over and what goes in the log are the same code.
- **Everything is in `%LOCALAPPDATA%\stremiowt-rs\`**, where the original has `StremioWT`. Nothing for the whole computer, and never as administrator.
- **A lock on a file decides who is first**, as on Linux. Windows lets go of it however a program ends.
- **Later commands go through a named pipe that only this person can open.** Not even a reader: by default Windows lets everybody on the computer read from a pipe. Programs on other computers are refused. The pipe has a new random name each time, written in our folder, so nobody can put one of theirs in its place beforehand. Windows removes that file when the program ends, also if it is killed: afterwards somebody else can have a pipe of that name.
- **It is a program for the terminal.** `stremiowt-rs status` prints and waits like any other command, and ends with its code. Started with a double click or from the Start menu, it lets go of the black window that Windows opens for such programs. From Windows 11 24H2 on, Windows is told not to open it at all; before, it can be seen for a moment.
- **A hidden window** draws the icon and its menu, and hears that the person logs out. Windows only tells windows, not programs for the terminal. The room is then left in order, in the seconds that Windows gives.
- **Notifications come from the icon.** A click on "Stremio was closed" opens it again. Why the program could not start is said in a small window with one button, because there is no icon any more to say it.
- **Without a desktop the rest still works**: no icon is a line in the log, not an error.

## Set aside

- **A program without a terminal window, that prints when it finds one**, as the original is: the terminal does not wait for it, so what it prints lands after the next prompt, and scripts do not get its result.
- **Two programs, one for the terminal and one for the menu**: two files to download and to keep the same.
- **The newer kind of notification, with buttons**: Windows wants the program registered for it, and Wine cannot show one, so nobody here would see it break.
- **A named mutex**, as the original has: the lock on a file works the same on both systems.

## Not built or not tested

- **After a power cut the file with the name of the pipe stays** until the next start. Somebody with another account on the same computer, who saw that name before, could make a pipe of that name and be sent one command: with `join`, that has the invite in it. The agent leaves it at that. To close it, a command would have to see whose pipe it is, and what we use has no way to ask that without `unsafe`, or the program would have to show first that it knows a secret from the file, and commands would then wait longer.
- Wine is not Windows: how the icon, its notifications and the black window look and behave there has to be seen on a real one.

## See also

- [How it is used](../APP.md), [installing it on Windows](windows-install.md), [building and testing for Windows](../WINDOWS.md), [issue 2](https://github.com/jaimeferj/stremiowt-rs/issues/2)
