//! What is particular to Windows, with the same names as in [`crate::linux`]. Everything goes through crates that wrap
//! the functions of Windows, so there is no `unsafe` here either.

mod desktop;
mod paths;
mod pipe;
mod window;

use std::env;
use std::fs::{self, File};
use std::io::{self, IsTerminal, stdout};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, IntoRawHandle};

use filedescriptor::{FileDescriptor, StdioDescriptor};
use tokio::signal::windows::{CtrlBreak, CtrlC, CtrlClose, ctrl_break, ctrl_c, ctrl_close};
use winsafe::{FreeConsole, GetCurrentProcessId, HPROCESSLIST, SysResult, co};
use wt_install::Program;

pub use desktop::{SystemDesktop, open_url};
pub use paths::{Places, account};
pub use pipe::{Listener, connect};

/// Whether anybody reads what is printed. If not, the black window that Windows opens for a program of the terminal
/// goes here. The menu entry says so with `--no-terminal`, always at the end.
pub fn is_read(args: &mut Vec<String>) -> bool {
    let is_told = args.pop_if(|arg| arg == "--no-terminal").is_some();
    let is_read = !is_told && is_somebody_there();
    if !is_read {
        leave_the_terminal();
    }
    is_read
}

fn is_somebody_there() -> bool {
    let out = stdout();
    if out.is_terminal() {
        // If this cannot be told, too much is printed rather than too little.
        return !processes().is_ok_and(|all| is_opened_for(GetCurrentProcessId(), &all));
    }
    // Neither a file nor another program: `consoleAllocationPolicy` in our manifest.
    let out = out.as_raw_handle();
    !out.is_null() && out.addr() != usize::MAX
}

struct Process {
    id: u32,
    parent: u32,
    name: String,
}

fn processes() -> SysResult<Vec<Process>> {
    let mut all = HPROCESSLIST::CreateToolhelp32Snapshot(co::TH32CS::SNAPPROCESS, None)?;
    all.iter_processes()
        .map(|process| {
            process.map(|process| Process {
                id: process.th32ProcessID,
                parent: process.th32ParentProcessID,
                name: process.szExeFile(),
            })
        })
        .collect()
}

/// Whether the terminal was opened for this program alone, by a double click for example. Then Windows started the
/// window for it, and nobody has typed anything there.
fn is_opened_for(us: u32, all: &[Process]) -> bool {
    let is = |process: &Process, names: &[&str]| {
        (names.iter()).any(|name| process.name.eq_ignore_ascii_case(name))
    };
    let parent = all.iter().find(|p| p.id == us).map(|p| p.parent);
    all.iter().any(|p| {
        (p.parent == us && is(p, &["conhost.exe", "openconsole.exe"]))
            || (Some(p.id) == parent && is(p, &["explorer.exe"]))
    })
}

fn leave_the_terminal() {
    // There may be none.
    let _ = FreeConsole();
    // What was open to it is closed now, but still known under the old numbers, which Windows gives to the next files.
    // Nothing that is printed may land in one of those, and the programs that we start get these too.
    let Ok(nothing) = File::options().read(true).write(true).open("NUL") else {
        return;
    };
    for stdio in [
        StdioDescriptor::Stdin,
        StdioDescriptor::Stdout,
        StdioDescriptor::Stderr,
    ] {
        if let Ok(old) = FileDescriptor::redirect_stdio(&nothing, stdio) {
            // Not closed a second time.
            let _ = old.into_raw_handle();
        }
    }
}

/// What `install` puts in its place.
pub fn this_program() -> io::Result<Program> {
    Ok(Program {
        file: env::current_exe()?,
    })
}

/// Windows' list of installed apps starts `uninstall`, and there is no terminal there.
pub const ASK: Option<fn(&str) -> io::Result<bool>> = Some(window::ask);

/// For `install` and `uninstall`. None: another one is at work.
pub fn only_installer(places: &Places) -> io::Result<Option<File>> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        // It goes when we end, however that is: after `uninstall`, nobody would take it away.
        .custom_flags(co::FILE_FLAG::DELETE_ON_CLOSE.raw())
        .open(places.data.with_extension("installing"));
    match file {
        Ok(file) => Ok(Some(file)),
        Err(e) if e.raw_os_error() == Some(co::ERROR::SHARING_VIOLATION.raw() as i32) => Ok(None),
        Err(e) => Err(e),
    }
}

/// After `uninstall`, which cannot take away what we were using.
pub fn leave(places: &Places, lock: File) {
    let _ = fs::remove_file(&places.pipe);
    let _ = fs::remove_file(&places.lock);
    drop(lock);
    let is_folder = (places.data.symlink_metadata()).is_ok_and(|about| about.is_dir());
    if is_folder {
        // Only if nothing else is in it.
        let _ = fs::remove_dir(&places.data);
    }
}

/// Everything below `%LOCALAPPDATA%` is.
pub fn only_for_the_user(_file: &File) -> io::Result<()> {
    Ok(())
}

/// Ctrl+C, Ctrl+Break and a terminal that is closed. That the person logs out is heard by the hidden window.
pub struct Signals {
    c: CtrlC,
    r#break: CtrlBreak,
    close: CtrlClose,
}

impl Signals {
    pub fn new() -> io::Result<Signals> {
        Ok(Signals {
            c: ctrl_c()?,
            r#break: ctrl_break()?,
            close: ctrl_close()?,
        })
    }

    pub async fn next(&mut self) {
        tokio::select! {
            _ = self.c.recv() => {}
            _ = self.r#break.recv() => {}
            _ = self.close.recv() => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_that_was_opened_for_us_is_told_from_one_that_somebody_uses() {
        let us = 40;
        let with = |parent: &str, child: &str| {
            let process = |id, parent, name: &str| Process {
                id,
                parent,
                name: name.to_owned(),
            };
            let all = [
                process(1, 0, "explorer.exe"),
                process(10, 1, parent),
                process(11, 10, "conhost.exe"),
                process(us, 10, "stremiowt-rs.exe"),
                process(41, us, child),
            ];
            is_opened_for(us, &all)
        };
        assert!(!with("cmd.exe", "cloudflared.exe"));
        assert!(!with("WindowsTerminal.exe", "cloudflared.exe"));
        // `start stremiowt-rs`, and a double click.
        assert!(with("cmd.exe", "conhost.exe"));
        assert!(with("Explorer.EXE", "OpenConsole.exe"));
        assert!(with("Explorer.EXE", "cloudflared.exe"));
        assert!(!is_opened_for(us, &[]));
    }

    #[test]
    fn this_program_is_in_the_list() {
        let us = GetCurrentProcessId();
        let all = processes().unwrap();
        let found = all.iter().find(|process| process.id == us).unwrap();
        assert!(found.name.to_ascii_lowercase().ends_with(".exe"));
    }
}
