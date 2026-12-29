//! Where things are on Linux.

use std::env;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::timeout;

use crate::settings::not_the_originals;

pub struct Places {
    /// Settings, log, `cloudflared` and the roulette's files.
    pub data: PathBuf,
    /// Whoever holds the lock on this file is the program. The others are its clients.
    pub lock: PathBuf,
    pub socket: PathBuf,
}

impl Places {
    /// The error is for the person, in English like everything about a system that is not as it should be.
    pub fn of_the_user() -> Result<Places, String> {
        let dir = |name| {
            // The rule for these variables: a path that is not absolute does not count.
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let data = dir("XDG_DATA_HOME")
            .or_else(|| Some(dir("HOME")?.join(".local/share")))
            .ok_or("HOME is not set")?;
        let runtime = dir("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set")?;
        Ok(Places {
            data: data.join("stremiowt-rs"),
            lock: runtime.join("stremiowt-rs.lock"),
            socket: runtime.join("stremiowt-rs.sock"),
        })
    }

    /// The system has made it.
    pub fn make_lock_dir(&self) -> io::Result<()> {
        Ok(())
    }

    /// Only for the user: the log says who watched what with whom.
    pub fn make_data_dir(&self) -> io::Result<()> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.data)?;
        self.is_ours()
    }

    /// Before anything in the folder is read or written.
    pub fn is_ours(&self) -> io::Result<()> {
        // Theirs can also be in the usual place, whatever `XDG_DATA_HOME` says to us.
        let usual = env::var_os("HOME").map(|home| Path::new(&home).join(".local/share"));
        not_the_originals(&self.data, usual.as_deref())
    }
}

#[cfg(test)]
impl Places {
    pub fn in_folder(dir: &Path) -> Places {
        Places {
            data: dir.join("share/stremiowt-rs"),
            lock: dir.join("lock"),
            socket: dir.join("socket"),
        }
    }
}

/// The person's full name and their login.
pub async fn account() -> (Option<String>, Option<String>) {
    let login = ["USER", "LOGNAME"]
        .iter()
        .find_map(|name| env::var(name).ok().filter(|login| !login.is_empty()));
    let line = account_line().await;
    (
        line.as_deref().and_then(full_name).map(str::to_owned),
        login,
    )
}

/// Our line of the list of accounts. The system is asked, because `/etc/passwd` does not have those of a company.
async fn account_line() -> Option<String> {
    let us = fs::metadata("/proc/self").ok()?.uid();
    let getent = Command::new("getent")
        .args(["passwd", &us.to_string()])
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    // A company's server may have to be asked, and may not be there. The evening does not wait for that.
    let output = timeout(Duration::from_secs(2), getent).await.ok()?.ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// After it there can be a room and telephones: `Ana Example,12,555-0100`.
fn full_name(line: &str) -> Option<&str> {
    line.split(':').nth(4)?.split(',').next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_folder_is_for_the_user_only() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::in_folder(dir.path());
        for _ in 0..2 {
            places.make_data_dir().unwrap();
            assert_eq!(places.data.metadata().unwrap().mode() & 0o777, 0o700);
        }
    }

    #[test]
    fn the_full_name_is_a_part_of_the_line() {
        let with = |full: &str| {
            full_name(&format!("ana:*:1000:1000:{full}:/home/ana:/bin/sh\n")).map(str::to_owned)
        };
        assert_eq!(with("Zoé Example,12,,").unwrap(), "Zoé Example");
        assert_eq!(with("Zoé").unwrap(), "Zoé");
        assert_eq!(with(",,,").unwrap(), "");
        for nothing in ["", "not a line of it\n"] {
            assert_eq!(full_name(nothing), None);
        }
    }
}
