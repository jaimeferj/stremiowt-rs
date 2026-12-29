//! Somebody at a Linux computer: a home and a runtime folder of their own, and no session bus but the one a test gives
//! them.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{Running, program, until};

/// Somebody at a computer of their own.
pub struct Person {
    pub dir: tempfile::TempDir,
    /// The address of their session bus.
    bus: String,
}

impl Person {
    pub fn new(name: &str) -> Person {
        Person::on_bus(name, "unix:path=/nonexistent")
    }

    pub fn on_bus(name: &str, bus: &str) -> Person {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["home", "run", "bin"] {
            fs::create_dir(dir.path().join(sub)).unwrap();
        }
        // The list of accounts, or everybody would have the first name of whoever runs the tests.
        let getent = dir.path().join("bin/getent");
        let line = format!("12345:*:1000:1000:{name} Example,,,:/home/12345:/bin/sh");
        fs::write(&getent, format!("#!/bin/sh\necho '{line}'\n")).unwrap();
        fs::set_permissions(&getent, fs::Permissions::from_mode(0o700)).unwrap();
        Person {
            dir,
            bus: bus.to_owned(),
        }
    }

    pub fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    pub fn data(&self) -> PathBuf {
        self.home().join(".local/share/stremiowt-rs")
    }

    pub fn socket(&self) -> PathBuf {
        self.dir.path().join("run/stremiowt-rs.sock")
    }

    pub fn command(&self, args: &str) -> Command {
        let mut path = self.dir.path().join("bin").into_os_string();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap());
        let mut command = Command::new(program());
        command
            .args(args.split_whitespace())
            .env_clear()
            .env("PATH", path)
            .env("HOME", self.home())
            .env("XDG_RUNTIME_DIR", self.dir.path().join("run"))
            .env("DBUS_SESSION_BUS_ADDRESS", &self.bus)
            .env("USER", "12345@corp.example")
            .env("LANG", "en_US.UTF-8")
            // Nobody listens there. The address of the tunnel that is not real must not be looked up for real.
            .env("HTTPS_PROXY", "http://127.0.0.1:1")
            .stdin(Stdio::null());
        command
    }

    /// What the commands go through.
    pub fn door(&self) -> UnixStream {
        UnixStream::connect(self.socket()).unwrap()
    }

    /// Rooms with a tunnel need this.
    pub fn has_cloudflared(&self) {
        fs::create_dir_all(self.data()).unwrap();
        let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/program/cloudflared.sh");
        symlink(fake, self.data().join("cloudflared")).unwrap();
    }

    /// The folder in `/proc` of the `cloudflared` that was started.
    pub fn cloudflared(&self) -> PathBuf {
        let pid = until("cloudflared", || {
            let pid = fs::read_to_string(self.data().join("pid")).ok()?;
            Some(pid.trim().to_owned()).filter(|pid| !pid.is_empty())
        });
        Path::new("/proc").join(pid)
    }
}

impl Running {
    pub fn signal(&self, signal: &str) {
        let pid = self.child.id().to_string();
        let kill = Command::new("kill").args([signal, &pid]).status().unwrap();
        assert!(kill.success());
    }
}
