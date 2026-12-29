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

use wt_install::{Consent, Places, Program, install, uninstall};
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
        "quiet-fake-name.trycloudflare.com",
        "v3-cinemeta.strem.io",
    ];
    assert_eq!(reached, BTreeSet::from(expected.map(str::to_owned)));
}

fn an_evening() {
    let home = PathBuf::from(std::env::var("HOME").unwrap());
    let person = Person::new(&home);
    let places = Places::of_the_user().unwrap();
    let built = Program {
        file: &built(),
        icon: "<svg/>",
    };
    install(&places, &built, &mut Vec::new()).unwrap();

    person.gets("--help");
    person.gets("--version");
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
    person.gets("status --json");
    person.gets("controls on");
    let opened = || fs::read_to_string(home.join("opened")).unwrap_or_default();
    program.page_says(r#"{"type":"roulette"}"#);
    program.page_says(r#"{"type":"roulette-trailer","yt":"abcdefghijk"}"#);
    until("the trailer", || !opened().is_empty());
    // Time for the wheel, and for anything unexpected.
    sleep(Duration::from_secs(5));
    person.gets("leave");

    person.is_refused("host --lan");
    person.is_refused("join WT-K7MQ-2X9F");
    let invite = Invite {
        server: "https://quiet-fake-name.trycloudflare.com".to_owned(),
        room: "A1B2C3".to_owned(),
    };
    person.gets(&format!("join {}", invite.code()));
    person.gets("quit");
    until("its end", || program.child.try_wait().unwrap().is_some());
    assert!(program.child.wait().unwrap().success());
    assert_eq!(opened().trim(), TRAILER, "one link, and no other");

    uninstall(&places, true, Consent::Given, &mut Vec::new()).unwrap();
    let mut left = Vec::new();
    list(&home, &mut left);
    left.retain(|file| !file.ends_with("opened") && !file.starts_with(&person.runtime));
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
            program: home.join(".local/bin/stremiowt-rs"),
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

    fn gets(&self, args: &str) {
        let output = self.types(args);
        assert!(output.status.success(), "{args}: {output:?}");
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

fn built() -> PathBuf {
    let test = std::env::current_exe().unwrap();
    let program = test.ancestors().nth(2).unwrap().join("examples/program");
    assert!(
        program.exists(),
        "`cargo test --test` does not build the examples: cargo build -p wt-privacy --examples"
    );
    program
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
