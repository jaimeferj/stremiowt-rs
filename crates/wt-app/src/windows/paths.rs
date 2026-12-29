//! Where things are on Windows.

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use tokio::task::spawn_blocking;
use tokio::time::timeout;

use crate::settings::not_the_originals;

pub struct Places {
    /// Everything, also the two below. The original has its own folder next to it.
    pub data: PathBuf,
    /// Whoever holds the lock on this file is the program. The others are its clients.
    pub lock: PathBuf,
    /// What the pipe is called this time.
    pub pipe: PathBuf,
}

impl Places {
    pub fn data_dir() -> Result<PathBuf, String> {
        let local = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or("LOCALAPPDATA is not set")?;
        Ok(local.join("stremiowt-rs"))
    }

    /// The error is for the person, in English like everything about a system that is not as it should be.
    pub fn of_the_user() -> Result<Places, String> {
        Ok(Places::at(Self::data_dir()?))
    }

    fn at(data: PathBuf) -> Places {
        Places {
            lock: data.join("stremiowt-rs.lock"),
            pipe: data.join("stremiowt-rs.pipe"),
            data,
        }
    }

    pub fn make_lock_dir(&self) -> io::Result<()> {
        self.make_data_dir()
    }

    /// What is in the person's own part of Windows can only be opened by them and by administrators.
    pub fn make_data_dir(&self) -> io::Result<()> {
        fs::create_dir_all(&self.data)?;
        self.is_ours()
    }

    /// Before anything in the folder is read or written.
    pub fn is_ours(&self) -> io::Result<()> {
        not_the_originals(&self.data, None)
    }
}

/// The person's full name and their login.
pub async fn account() -> (Option<String>, Option<String>) {
    let login = env::var("USERNAME").ok().filter(|login| !login.is_empty());
    // A company's server may have to be asked, and may not be there. The evening does not wait for that.
    let full = timeout(
        Duration::from_secs(2),
        spawn_blocking(|| whoami::realname().ok()),
    );
    let full = full.await.ok().and_then(Result::ok).flatten();
    (full, login)
}

#[cfg(test)]
impl Places {
    pub fn in_folder(dir: &std::path::Path) -> Places {
        Places::at(dir.join("stremiowt-rs"))
    }
}
