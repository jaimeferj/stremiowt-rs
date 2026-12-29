# On Linux, the program is one file that installs and removes itself, and films and settings stay unless everything has to go

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, on Linux; there is no file to download yet, it is built from the source

## What the user asked

> i want the app to work without uninstalling the original one, working side-by-side, so it is easier to install, without having to uninstall the other one.

How to install and remove it is the agents' choice.

This page replaces [the first one](install-from-one-file.md). What changed: `uninstall` no longer takes the films of our Stremio's server along by
itself, and it stops in more cases where it could take something that nobody agreed to.

## What the agent chose

**One file to download.** `stremiowt-rs install` puts it in its place, `stremiowt-rs uninstall` takes it away. No script next to it, no package.

### Installing

- It writes three files, all with our own name and all in the person's home: the program in `~/.local/bin`, an entry in the applications menu, and its icon.
- **[The program for calls](voice-without-a-browser.md) is a fourth.** It is built apart. If it is next to the program that installs itself, it goes along, else the command says that it is missing. Without it everything but calls works, and nothing shows that there are calls.
- **Never as administrator.** With `sudo` it refuses.
- **It downloads nothing and contacts nobody.** If the Stremio app is missing, it says which command installs it.
- **Installing again is how to update.** The new program is written next to the old one and takes its name in one step, so one that is running goes on undisturbed until it is closed.
- The menu says "Watch Together (stremiowt-rs)", because the original's entry is "Stremio Watch Together".
- No service, nothing that starts by itself, and no kind of link: `stremiowt://` stays with the original. **Somebody with an invite pastes it** in the panel, or after `stremiowt-rs join`. A `stremiowt://` link can be pasted too.

### Removing

- **It first prints what goes and what stays, with the size, and asks.** Only a "yes" goes on. `--yes` answers beforehand. Where nobody can answer, as in a script, it changes nothing without `--yes`.
- **What goes:** these files, the log, the downloaded `cloudflared` and the list of genres.
- **What stays, because the person made it:** the settings, how often the roulette was right, its list of films, and anything in our folder that we don't know. `--everything` removes these too.
- **The folder of [our Stremio's server](own-stremio-next-to-others.md) also stays without `--everything`.** It holds films, up to about 2 GB, but also what the person set for that server in our Stremio, such as that limit. The command shows where it is and what it takes.
- **Not while it is in use.** It refuses while our program is running, and while our Stremio is still open, which can be long after our program ended. If it cannot find out, it refuses too. Our program cannot start while it is being removed.
- **It keeps to what it showed.** If those files change while the question waits, or one more comes into a folder that goes, it removes nothing.
- **It refuses where files of somebody else could go with ours.** That is when one of their folders, or a file directly in it, is a link into a folder of ours from which something would go. Whoever made that link may still need what is there.
- **Where it cannot look, it stops.** A folder that cannot be read does not count as empty.
- **It deletes by full name, never by pattern**, and nothing above our own two folders. Shared folders such as `~/.local/bin` stay, even when they are empty.
- An empty file for [the one copy](one-copy-in-the-foreground.md) stays in `$XDG_RUNTIME_DIR`. The system empties that folder at logout.
- Nothing of the original or of Stremio is touched, and the person's own Stremio keeps its films, login and settings.

## Set aside

- **Removing the films without being asked for everything**, as the first page said. The settings of that server went with them, and an unusual `XDG_DATA_HOME` or a link could put other files of the person there. A folder that stays cannot lose anything.
- **A shell script, as the original has.** A second file to download and trust, and it could not ask our program whether it is in use.
- **A Flatpak of our own.** It would have to start another Flatpak, which means leaving its sandbox, and that takes away most of its point.
- **Packages for each distribution.** They need administrator rights, and one for every system.
- **A link of our own, such as `stremiowt-rs://`.** Nobody sends such links: friends with the original send its codes and links.
- **Asking which program opens `stremiowt://` links.** It would change a setting of the original.

## Not built or not tested

- "Not while it is in use" looks at `$XDG_RUNTIME_DIR`, which is the same in all sessions of a person. Somebody who gives it another value by hand for one of them can start the program there while it is being removed. Only what they agreed to goes then, and the program that runs makes its folder again.
- A link into our folders from anywhere else, or from deeper in the folders of the others, is not found. It then leads to nothing.
- A home folder with `%` in its name: some desktops do not start any program from there.
- There is no file to download yet: `cargo run --release -p wt-app -- install` builds it and installs it. One built on a new system does not start on an older one, so where to build it has to be decided first.
- Windows is decided apart, in [issue 2](https://github.com/jaimeferj/stremiowt-rs/issues/2).

## See also

- [The decision before this one](install-from-one-file.md)
- [Issue 8](https://github.com/jaimeferj/stremiowt-rs/issues/8), [next to the original](next-to-the-original.md), [what each program uses](../SIDE-BY-SIDE.md)
