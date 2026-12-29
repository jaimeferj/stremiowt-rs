//! What is particular to Linux. [`crate::windows`] has the same names, and the rest of the crate does not know which of
//! the two it uses.

mod desktop;
mod paths;
mod socket;
mod tray;

use std::fs::{File, Permissions, TryLockError};
use std::io::{self, IsTerminal, stderr, stdin, stdout};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};

use tokio::signal::unix::{Signal, SignalKind, signal};
use wt_install::Program;

pub use desktop::{SystemDesktop, open_url};
pub use paths::{Places, account};
pub use socket::{Listener, connect};

/// Whether anybody reads what is printed. If not it ends in the system's log, and the invite must not.
pub fn is_read(_args: &mut Vec<String>) -> bool {
    let is_pipe = |fd: BorrowedFd| {
        let file = fd.try_clone_to_owned().map(File::from);
        file.and_then(|file| file.metadata())
            .is_ok_and(|about| about.file_type().is_fifo())
    };
    stdin().is_terminal()
        || stdout().is_terminal()
        || stderr().is_terminal()
        || is_pipe(stdout().as_fd())
}

/// What `install` puts in its place.
pub fn this_program() -> io::Result<Program<'static>> {
    Ok(Program {
        file: "/proc/self/exe".as_ref(),
        icon: include_str!("../../linux/stremiowt-rs.svg"),
        menu: include_str!("../../linux/stremiowt-rs.desktop"),
    })
}

/// Nothing here starts `uninstall` for somebody who has no terminal.
pub const ASK: Option<fn(&str) -> io::Result<bool>> = None;

/// For `install` and `uninstall`. None: another one is at work.
pub fn only_installer(places: &Places) -> io::Result<Option<File>> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(places.lock.with_extension("installing"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// After `uninstall`. The lock and the socket are in a folder that the system empties.
pub fn leave(_places: &Places, lock: File) {
    drop(lock);
}

/// Before anything is written in it.
pub fn only_for_the_user(file: &File) -> io::Result<()> {
    file.set_permissions(Permissions::from_mode(0o600))
}

/// Ctrl+C, the end of the session, and a terminal that is closed.
pub struct Signals([Signal; 3]);

impl Signals {
    pub fn new() -> io::Result<Signals> {
        Ok(Signals([
            signal(SignalKind::interrupt())?,
            signal(SignalKind::terminate())?,
            signal(SignalKind::hangup())?,
        ]))
    }

    pub async fn next(&mut self) {
        let [int, term, hup] = &mut self.0;
        tokio::select! {
            _ = int.recv() => {}
            _ = term.recv() => {}
            _ = hup.recv() => {}
        }
    }
}
