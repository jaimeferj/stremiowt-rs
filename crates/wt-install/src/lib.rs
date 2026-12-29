//! Puts the program in its place on Linux, and takes it away again: only files with our own name, only in the person's
//! home, next to the original StremioWT. Why it is like this is in `docs/adr/uninstall-keeps-films-and-settings.md`.
//!
//! It contacts nobody and starts no other program. Whoever calls [`uninstall`] makes sure before that neither our program nor
//! our Stremio is running, and that they cannot start meanwhile.
//! The texts are for a terminal, in English like the program's help.
#![cfg(target_os = "linux")]

mod install;
mod uninstall;

use std::collections::BTreeSet;
use std::env;
use std::fmt::Display;
use std::io;
use std::path::{Path, PathBuf};

pub use install::{Program, install};
pub use uninstall::{Consent, uninstall};

/// All our files have it, and nothing of the original does.
const NAME: &str = "stremiowt-rs";
/// The program for calls. Ours looks for it next to itself.
pub const CALL: &str = "stremiowt-rs-call";
const USUAL: &str = ".local/share";
const STREMIO: &str = ".var/app/com.stremio.Stremio";
/// The folders of the original and of the person's streaming servers. We only look there for links into ours.
const THEIRS: [&str; 2] = ["StremioWT", "stremiowt"];
const THEIR_SERVER: &str = ".stremio-server";

/// Where our things are in a person's home.
#[derive(Clone, Debug)]
pub struct Places {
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

    fn program(&self) -> PathBuf {
        self.bin.join(NAME)
    }

    fn call(&self) -> PathBuf {
        self.bin.join(CALL)
    }
}

/// A file being written, next to where it will be.
fn unfinished(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".new");
    name.into()
}

fn at(file: &Path) -> impl Fn(io::Error) -> String + '_ {
    move |e: io::Error| failed(file, e)
}

fn failed(file: &Path, why: impl Display) -> String {
    format!("{}: {why}", file.display())
}
