//! What the tunnel needs from Linux.

use std::fs::{File, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};

pub const PROGRAM: &str = "cloudflared";

/// Cloudflare's name for what runs here.
pub const BUILD: Option<&str> = match std::env::consts::ARCH.as_bytes() {
    b"x86_64" => Some("linux-amd64"),
    b"aarch64" => Some("linux-arm64"),
    _ => None,
};

pub fn make_runnable(file: &File) -> io::Result<()> {
    file.set_permissions(Permissions::from_mode(0o700))
}

/// `setpriv`, from `util-linux`: starts a program that the kernel kills when we die. It does so when the *thread*
/// that started it ends.
#[derive(Clone, Copy)]
pub struct Guard(pub &'static str);

impl Guard {
    pub const USUAL: Self = Self("setpriv");

    pub fn spawn(self, program: &Path, set_up: impl FnOnce(&mut Command)) -> io::Result<Child> {
        let guard = ["--pdeathsig", "KILL", "--"];
        let has_guard = Command::new(self.0)
            .args(guard)
            .arg("true")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        let mut command = if has_guard {
            let mut command = Command::new(self.0);
            command.args(guard).arg(program);
            command
        } else {
            tracing::warn!("no setpriv here: cloudflared will go on running if this app is killed");
            Command::new(program)
        };
        set_up(&mut command);
        command.spawn()
    }
}
