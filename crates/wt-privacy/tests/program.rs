//! The program as people have it: installed, started, told what to do from other terminals, and removed again. Recorded
//! like `network.rs`, which has more of what happens in a room.
#![cfg(target_os = "linux")]

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use wt_invite::Invite;
use wt_privacy::record;

const TRAILER: &str = "https://www.youtube.com/watch?v=abcdefghijk";

#[test]
fn the_program_reaches_only_known_services() {
    let Some(reached) = record("the_program_reaches_only_known_services", an_evening) else {
        return;
    };
    // The browser gets the trailer's address, so www.youtube.com is not here.
    let expected = [
        // For cloudflared.
        "github.com",
        // The room of somebody else, and our own.
        "guest-fake-name.trycloudflare.com",
        "quiet-fake-name.trycloudflare.com",
        "v3-cinemeta.strem.io",
        // Its short code.
        "dns.iroh.link",
        // Nothing is sent to these two, see `NOT_SENT` in network.rs. Without a network there is no address for a direct
        // connection, so the program stops there, and only network.rs sees it ask iroh's servers.
        "192.0.2.1:9",
        "2001:db8::1:9",
    ];
    assert_eq!(reached, BTreeSet::from(expected.map(str::to_owned)));
}

fn an_evening() {
    let home = PathBuf::from(std::env::var("HOME").unwrap());
    let mut person = Person::new(&home);
    // The one that was downloaded installs itself, and from there on it is the installed one.
    assert!(person.gets("install").contains("Installed."));
    person.program = home.join(".local/bin/stremiowt-rs");

    assert!(person.gets("--help").contains("controls on|off"));
    assert!(person.gets("--version").contains("StremioWT 3.6"));
    person.is_refused("status");
    let mut program = Running {
        child: person.command("").stdin(Stdio::piped()).spawn().unwrap(),
        log: home.join("data/stremiowt-rs/stremiowt-rs.log"),
    };
    until("it runs", || person.types("status").status.success());

    // The first room downloads cloudflared, and the next one finds it there.
    person.is_refused("host");
    let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-cloudflared.sh");
    symlink(fake, home.join("data/stremiowt-rs/cloudflared")).unwrap();
    person.gets("host --name Ana");
    person.sees(&[r#""place":"room""#, r#""host":true"#, r#""controls":false"#]);
    person.gets("controls on");
    person.sees(&[r#""controls":true"#]);
    let opened = || fs::read_to_string(home.join("opened")).unwrap_or_default();
    program.page_says(r#"{"type":"roulette"}"#);
    program.page_says(r#"{"type":"roulette-trailer","yt":"abcdefghijk"}"#);
    until("the trailer", || !opened().is_empty());
    // Time for the wheel, and for anything unexpected.
    sleep(Duration::from_secs(5));
    person.gets("leave");
    person.sees(&[r#""place":"start""#]);
    // Leaving loads the page again, and a room only connects once it is back.
    program.page_says(r#"{"type":"need-sync"}"#);

    person.is_refused("host --lan");
    person.is_refused("join WT-K7MQ-2X9F");
    person.is_refused("join K7MQ2-X9F01");
    let invite = Invite {
        server: Some("https://guest-fake-name.trycloudflare.com".to_owned()),
        room: "A1B2C3".to_owned(),
        direct: None,
    };
    person.gets(&format!("join {}", invite.code()));
    person.sees(&[r#""place":"room""#, r#""host":false"#]);
    person.gets("quit");
    until("its end", || program.child.try_wait().unwrap().is_some());
    assert!(program.child.wait().unwrap().success());
    assert_eq!(opened().trim(), TRAILER, "one link, and no other");

    person.gets("uninstall --yes --everything");
    let mut left = Vec::new();
    list(&home, &mut left);
    // What the stand-in for the browser wrote, the desktop's own list of what opens what, and the lock, which goes away
    // when the person logs out.
    let known = [
        home.join("opened"),
        home.join(".local/share/applications/mimeinfo.cache"),
        person.runtime.join("stremiowt-rs.lock"),
    ];
    left.retain(|file| !known.contains(file));
    assert!(left.is_empty(), "still there: {left:?}");
}

/// Somebody at a terminal, with the program in its place.
struct Person {
    program: PathBuf,
    runtime: PathBuf,
}

impl Person {
    fn new(home: &Path) -> Person {
        let runtime = home.join("run");
        fs::create_dir(&runtime).unwrap();
        Person {
            program: env!("CARGO_BIN_EXE_program").into(),
            runtime,
        }
    }

    fn command(&self, args: &str) -> Command {
        let mut command = Command::new(&self.program);
        command
            .args(args.split_whitespace())
            .env("XDG_RUNTIME_DIR", &self.runtime)
            // The person's own screen, with their clipboard.
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::null());
        command
    }

    fn types(&self, args: &str) -> Output {
        self.command(args).output().unwrap()
    }

    fn gets(&self, args: &str) -> String {
        let output = self.types(args);
        assert!(output.status.success(), "{args}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// The status has all of it, at once or soon.
    fn sees(&self, parts: &[&str]) {
        until(&format!("{parts:?} in the status"), || {
            let status = self.gets("status --json");
            parts.iter().all(|part| status.contains(part))
        });
    }

    fn is_refused(&self, args: &str) {
        let output = self.types(args);
        assert_eq!(output.status.code(), Some(1), "{args}: {output:?}");
    }
}

/// The program in its terminal. It ends with the test, which could not end without it.
struct Running {
    child: Child,
    log: PathBuf,
}

impl Running {
    fn page_says(&mut self, message: &str) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{message}").unwrap();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if std::thread::panicking() {
            println!("{}", fs::read_to_string(&self.log).unwrap_or_default());
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn list(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            list(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let begin = Instant::now();
    while !done() {
        assert!(begin.elapsed() < Duration::from_secs(20), "never: {what}");
        sleep(Duration::from_millis(50));
    }
}
