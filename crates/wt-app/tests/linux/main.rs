//! The program as a process, with a Stremio that is not real: `examples/without-stremio.rs`. Every person has a home
//! and a runtime folder of their own, no screen, and no session bus but the one a test gives them.
#![cfg(target_os = "linux")]

mod commands;
mod desktop;
mod ending;
mod installing;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Output, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

use wt_protocol::{Msg, json};

const PATIENCE: Duration = Duration::from_secs(20);

/// Somebody at a computer of their own.
struct Person {
    dir: tempfile::TempDir,
    /// The address of their session bus.
    bus: String,
}

impl Person {
    fn new(name: &str) -> Person {
        Person::on_bus(name, "unix:path=/nonexistent")
    }

    fn on_bus(name: &str, bus: &str) -> Person {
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

    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn data(&self) -> PathBuf {
        self.home().join(".local/share/stremiowt-rs")
    }

    fn socket(&self) -> PathBuf {
        self.dir.path().join("run/stremiowt-rs.sock")
    }

    fn command(&self, args: &str) -> Command {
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

    /// Runs a command to its end.
    fn types(&self, args: &str) -> Output {
        self.command(args).output().unwrap()
    }

    /// Runs a command that has to work, and gives what it printed.
    fn gets(&self, args: &str) -> String {
        let output = self.types(args);
        assert!(output.status.success(), "{args}: {output:?}");
        assert_eq!(text(&output.stderr), "");
        text(&output.stdout)
    }

    /// Runs a command that must not work, and gives its complaint.
    fn is_refused(&self, args: &str) -> String {
        let output = self.types(args);
        assert_eq!(output.status.code(), Some(1), "{args}: {output:?}");
        text(&output.stderr).trim().to_owned()
    }

    /// Starts the program.
    fn starts(&self, args: &str) -> Running {
        Running::new(self.command(args))
    }

    fn status(&self) -> Msg {
        json::parse_msg(&self.gets("status --json"))
            .unwrap()
            .unwrap()
    }

    /// Also for a program that was only just started, and that nobody finds yet.
    fn status_when(&self, what: &str, is_so: impl Fn(&Msg) -> bool) -> Msg {
        until(what, || {
            let answer = text(&self.types("status --json").stdout);
            json::parse_msg(&answer).ok().flatten().filter(&is_so)
        })
    }

    /// Hosts in the local network, and gives the program and the invite.
    fn hosts(&self) -> (Running, String) {
        let running = self.starts("host --lan");
        let status = self.status_when("an invite", |status| status.str("invite").is_some());
        (running, status.str("invite").unwrap().to_owned())
    }

    /// Rooms with a tunnel need this.
    fn has_cloudflared(&self) {
        fs::create_dir_all(self.data()).unwrap();
        let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/linux/cloudflared.sh");
        symlink(fake, self.data().join("cloudflared")).unwrap();
    }

    /// The folder in `/proc` of the `cloudflared` that was started.
    fn cloudflared(&self) -> PathBuf {
        let pid = until("cloudflared", || {
            let pid = fs::read_to_string(self.data().join("pid")).ok()?;
            Some(pid.trim().to_owned()).filter(|pid| !pid.is_empty())
        });
        Path::new("/proc").join(pid)
    }
}

/// The program in the foreground of a terminal. Killed with the test.
struct Running {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    printed: Vec<String>,
}

impl Running {
    fn new(mut command: Command) -> Running {
        let mut child = (command.stdin(Stdio::piped()).stdout(Stdio::piped()))
            .spawn()
            .unwrap();
        let (print, lines) = channel();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                let _ = print.send(line);
            }
        });
        Running {
            stdin: child.stdin.take().unwrap(),
            child,
            lines,
            printed: Vec::new(),
        }
    }

    /// Something happens in Stremio.
    fn stremio(&mut self, line: &str) {
        writeln!(self.stdin, "{line}").unwrap();
    }

    fn says(&mut self, what: &str) {
        let begin = Instant::now();
        while !self.printed.iter().any(|line| line.contains(what)) {
            assert!(
                begin.elapsed() < PATIENCE,
                "never said: {what}\n{:#?}",
                self.printed
            );
            self.printed
                .extend(self.lines.recv_timeout(Duration::from_millis(20)));
        }
    }

    fn signal(&self, signal: &str) {
        let pid = self.child.id().to_string();
        let kill = Command::new("kill").args([signal, &pid]).status().unwrap();
        assert!(kill.success());
    }

    fn ends(mut self) -> ExitStatus {
        until("its end", || self.child.try_wait().unwrap())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn program() -> PathBuf {
    let test = std::env::current_exe().unwrap();
    let program = test.ancestors().nth(2).unwrap();
    let program = program.join("examples/without-stremio");
    assert!(
        program.exists(),
        "`cargo test --test` does not build the examples: cargo build -p wt-app --examples"
    );
    program
}

fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let begin = Instant::now();
    loop {
        if let Some(seen) = look() {
            return seen;
        }
        assert!(begin.elapsed() < PATIENCE, "never came: {what}");
        sleep(Duration::from_millis(20));
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}
