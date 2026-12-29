//! Where things are on Linux.

use std::env;
use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;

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

    /// Only for the user: the log says who watched what with whom.
    pub fn make_data_dir(&self) -> io::Result<()> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.data)
    }
}

/// For someone who has not chosen a name, as in the original.
pub fn user_name() -> Option<String> {
    ["USER", "LOGNAME"]
        .iter()
        .find_map(|name| env::var(name).ok().filter(|name| !name.trim().is_empty()))
}
