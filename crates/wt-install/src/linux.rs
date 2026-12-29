//! In the home, where programs from outside the distribution go.

use std::collections::BTreeSet;
use std::env;
use std::fs::{self, File, Metadata, OpenOptions, Permissions, TryLockError};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::files::{at, failed, put, say, unfinished};
use crate::uninstall::Thing;
use crate::{CALL, NAME, THEIRS};

pub const CLOUDFLARED: &str = "cloudflared";

/// Of the files in the data folder. Ours are in `$XDG_RUNTIME_DIR`.
pub const IN_USE: [&str; 0] = [];

/// Why `--everything` cannot be had.
pub const NOT_EVERYTHING: Option<&str> = None;
pub const THIS_STAYS: &str = "This stays, and --everything removes it too:\n";

const USUAL: &str = ".local/share";
const STREMIO: &str = ".var/app/com.stremio.Stremio";
const THEIR_SERVER: &str = ".stremio-server";

/// Where our things are in a person's home.
#[derive(Clone, Debug)]
pub struct Places {
    home: PathBuf,
    bin: PathBuf,
    /// Settings, log, `cloudflared` and the roulette's files.
    data: PathBuf,
    menu: PathBuf,
    icon: PathBuf,
    /// What our Stremio's server keeps, inside the Stremio app's own data.
    server: PathBuf,
    /// The folders of the original and of the person's streaming servers.
    theirs: BTreeSet<PathBuf>,
    /// Where those are, and what else a person has.
    shared: BTreeSet<PathBuf>,
}

impl Places {
    pub fn of_the_user() -> Result<Places, String> {
        if nix::unistd::geteuid().is_root() {
            // It would end up in the administrator's home, or belong to them in the person's.
            return Err("Run this as yourself, without sudo: it only writes in your home.".into());
        }
        let dir = |name| {
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let home = dir("HOME").ok_or("HOME is not set")?;
        let data = dir("XDG_DATA_HOME").unwrap_or_else(|| home.join(USUAL));
        Ok(Places::at(&home, &data))
    }

    /// `data` is `$XDG_DATA_HOME`, by default `~/.local/share`.
    pub fn at(home: &Path, data: &Path) -> Places {
        let stremio = home.join(STREMIO);
        let mut theirs = BTreeSet::from([home, &stremio].map(|dir| dir.join(THEIR_SERVER)));
        let mut shared = BTreeSet::from([home.into(), stremio.clone(), stremio.join("data")]);
        for data in [data, &home.join(USUAL)] {
            theirs.extend(THEIRS.map(|name| data.join(name)));
            shared.insert(data.into());
        }
        Places {
            home: home.into(),
            bin: home.join(".local/bin"),
            data: data.join(NAME),
            menu: data.join("applications").join(format!("{NAME}.desktop")),
            icon: data
                .join("icons/hicolor/scalable/apps")
                .join(format!("{NAME}.svg")),
            server: stremio.join("data").join(NAME),
            theirs,
            shared,
        }
    }

    /// Until it is dropped, nobody else installs or removes. None: another one is at work.
    pub fn alone(&self) -> io::Result<Option<File>> {
        // The home itself: it is always there, also without a login session, and no file of ours stays behind.
        let home = File::open(&self.home)?;
        match home.try_lock() {
            Ok(()) => Ok(Some(home)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    fn program(&self) -> PathBuf {
        self.bin.join(NAME)
    }

    /// The person's menu entries, those of other programs too.
    pub fn applications(&self) -> &Path {
        self.menu.parent().expect("a folder of the person")
    }

    fn call(&self) -> PathBuf {
        self.bin.join(CALL)
    }

    pub(crate) fn data(&self) -> &Path {
        &self.data
    }

    /// Of our Stremio's server.
    pub(crate) fn films(&self) -> Option<&Path> {
        Some(&self.server)
    }

    /// The folders of others. A link there is one of their files.
    pub(crate) fn theirs(&self) -> &BTreeSet<PathBuf> {
        &self.theirs
    }

    /// Where the folders of others are. A link there can be one of them, or anything else.
    pub(crate) fn shared(&self) -> &BTreeSet<PathBuf> {
        &self.shared
    }

    /// Only ours: the others have been there before.
    pub(crate) fn folders(&self) -> [&Path; 1] {
        [&self.data]
    }

    /// What we have outside of folders of our own. The menu entry first: if something fails later, no entry leads to
    /// nothing.
    pub(crate) fn things(&self) -> Result<Vec<Thing>, String> {
        let (program, call) = (self.program(), self.call());
        Thing::files([
            unfinished(&self.menu),
            self.menu.clone(),
            unfinished(&self.icon),
            self.icon.clone(),
            unfinished(&program),
            program,
            unfinished(&call),
            call,
        ])
    }
}

/// What gets installed.
pub struct Program<'a> {
    /// `/proc/self/exe` for the one that is running, which is there even when its file has been replaced or deleted.
    pub file: &'a Path,
    /// The one for calls. It is built apart, and without it all the rest works.
    pub call: Option<PathBuf>,
    /// An SVG.
    pub icon: &'a str,
    /// Its menu entry, with the bare name of the program and of the icon.
    pub menu: &'a str,
}

/// Also puts a newer version in the place of an older one.
pub fn install(places: &Places, program: &Program, out: &mut dyn Write) -> Result<(), String> {
    let target = places.program();
    let update = target.symlink_metadata().is_ok();
    let menu = menu_entry(program.menu, &target, &places.icon)?;

    let open = |file| File::open(file).map_err(at(file));
    let file = open(program.file)?;
    if let Some(call) = &program.call {
        put(&places.call(), open(call)?, 0o755)?;
    }
    put(&target, file, 0o755)?;
    put(&places.icon, program.icon.as_bytes(), 0o644)?;
    // Last: a menu entry never leads to something that is not there yet.
    put(&places.menu, menu.as_bytes(), 0o644)?;

    let in_path = env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|dir| dir == places.bin));
    say(
        out,
        &report(places, update, program.call.is_some(), in_path),
    )
}

fn report(places: &Places, update: bool, with_calls: bool, in_path: bool) -> String {
    let program = places.program();
    let mut text = if update {
        "Installed again. If it is running, that is still the old one: quit it and start it again.\n"
            .to_owned()
    } else {
        String::from(
            "Installed. It is in your applications menu, as \"Watch Together (stremiowt-rs)\".\n",
        )
    };
    text += "These are its files:\n";
    let call = places.call();
    for file in [&program, &places.menu, &places.icon]
        .into_iter()
        .chain(with_calls.then_some(&call))
    {
        text += &format!("  {}\n", file.display());
    }
    if !with_calls {
        let what = if call.symlink_metadata().is_ok() {
            "Still the old"
        } else {
            "Not"
        };
        text += &format!(
            "{what} {CALL}, the program for calls: it was not next to this one. The README says how to build it.\n"
        );
    }
    let command = if in_path {
        NAME.to_owned()
    } else {
        program.display().to_string()
    };
    text += &format!("In a terminal: {command} --help\n");
    if !in_path {
        text += &format!(
            "To type only {NAME}, {} has to be in your PATH. On many systems it is there the next time you log in.\n",
            places.bin.display()
        );
    }
    text + &format!("To remove it: {command} uninstall\n")
}

pub fn create(file: &Path, mode: u32) -> io::Result<File> {
    let file = OpenOptions::new()
        .write(true)
        // Never through a link that somebody left there.
        .create_new(true)
        .mode(mode)
        .open(file)?;
    // The mode above went through the person's umask.
    file.set_permissions(Permissions::from_mode(mode))?;
    Ok(file)
}

pub fn take_the_place(new: &Path, of: &Path) -> io::Result<()> {
    fs::rename(new, of)
}

pub fn remove_file_or_link(file: &Path) -> io::Result<()> {
    fs::remove_file(file)
}

/// Device, number and last change: another file can take the name of this one.
pub type Which = (u64, u64, i64, i64);

pub fn which(_file: &Path, about: &Metadata) -> Which {
    (about.dev(), about.ino(), about.ctime(), about.ctime_nsec())
}

/// A film that is only half there has the size of a whole one.
pub fn on_the_disk(about: &Metadata) -> u64 {
    about.blocks() * 512
}

/// Whole paths in the place of the names: menus often look for programs in a PATH without `~/.local/bin`.
/// <https://specifications.freedesktop.org/desktop-entry-spec/latest/>
fn menu_entry(entry: &str, program: &Path, icon: &Path) -> Result<String, String> {
    let command = escaped(&quoted(text(program)?));
    let (program, icon) = (escaped(text(program)?), escaped(text(icon)?));
    let line = |line: &str| match line.split_once('=') {
        Some(("Exec", words)) => match words.strip_prefix(NAME) {
            Some(rest) => format!("Exec={command}{rest}\n"),
            None => format!("{line}\n"),
        },
        Some(("TryExec", _)) => format!("TryExec={program}\n"),
        Some(("Icon", _)) => format!("Icon={icon}\n"),
        _ => format!("{line}\n"),
    };
    Ok(entry.lines().map(line).collect())
}

fn text(path: &Path) -> Result<&str, String> {
    path.to_str()
        .filter(|path| !path.contains(char::is_control))
        .ok_or_else(|| failed(path, "the menu cannot start a program with such a path"))
}

/// One word of a command line.
fn quoted(word: &str) -> String {
    let mut quoted = String::from("\"");
    for c in word.chars() {
        match c {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted + "\""
}

/// Any value in the file.
fn escaped(value: &str) -> String {
    value.replace('\\', r"\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_odd_characters_can_be_started() {
        let line = |path: &str| {
            let entry = menu_entry("Exec=stremiowt-rs", Path::new(path), Path::new("/i.svg"));
            entry.unwrap().trim_end().to_owned()
        };
        assert_eq!(line("/home/ana/x"), r#"Exec="/home/ana/x""#);
        assert_eq!(line("/home/ana b/x"), r#"Exec="/home/ana b/x""#);
        assert_eq!(line("/100%/x"), r#"Exec="/100%%/x""#);
        assert_eq!(line("/a$b/x"), r#"Exec="/a\\$b/x""#);
        assert_eq!(line(r"/a\b/x"), r#"Exec="/a\\\\b/x""#);
        assert!(menu_entry("", Path::new("/a\nExec=b"), Path::new("/i.svg")).is_err());
    }
}
