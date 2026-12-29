//! Somebody at a Windows computer: folders of their own.

use std::env;
use std::fs::{self, File};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::{program, until};

/// How long the program may take to be there for the next command.
const SOON: Duration = Duration::from_secs(2);

pub struct Person {
    dir: tempfile::TempDir,
}

impl Person {
    pub fn new(name: &str) -> Person {
        let person = Person {
            dir: tempfile::tempdir().unwrap(),
        };
        // Everybody would have the name of whoever runs the tests, and its language.
        fs::create_dir_all(person.data()).unwrap();
        let settings = format!(r#"{{"name":"{name}","language":"en"}}"#);
        fs::write(person.data().join("settings.json"), settings).unwrap();
        person
    }

    pub fn home(&self) -> PathBuf {
        self.dir.path().to_owned()
    }

    pub fn data(&self) -> PathBuf {
        self.home().join(r"AppData\Local\stremiowt-rs")
    }

    pub fn command(&self, args: &str) -> Command {
        let mut command = Command::new(program());
        command.args(args.split_whitespace()).env_clear();
        // Without these, Windows has no network and no random numbers.
        for kept in ["SystemRoot", "PATH", "TEMP"] {
            command.envs(env::var_os(kept).map(|value| (kept, value)));
        }
        command
            .env("USERPROFILE", self.home())
            .env("LOCALAPPDATA", self.home().join(r"AppData\Local"))
            .env("APPDATA", self.home().join(r"AppData\Roaming"))
            .env("USERNAME", "12345")
            .stdin(Stdio::null());
        command
    }

    /// What the commands go through.
    pub fn door(&self) -> File {
        let key = fs::read_to_string(self.data().join("stremiowt-rs.pipe")).unwrap();
        let pipe = format!(r"\\.\pipe\stremiowt-rs-{key}");
        let begin = Instant::now();
        loop {
            match File::options().read(true).write(true).open(&pipe) {
                // Between two commands it is busy for a moment. Our own commands try again too.
                Err(e) if e.raw_os_error() == Some(231) && begin.elapsed() < SOON => {
                    sleep(Duration::from_millis(5));
                }
                opened => return opened.unwrap(),
            }
        }
    }
}

/// Somebody else can have a pipe of that name from then on.
#[test]
fn a_killed_one_takes_its_note_along() {
    let ana = Person::new("Ana");
    let mut program = ana.starts("");
    ana.status_when("Stremio", |status| status.str("stremio") == Some("open"));
    let note = ana.data().join("stremiowt-rs.pipe");
    assert!(note.exists());
    program.child.kill().unwrap();
    program.ends();
    assert!(!note.exists());
}

/// Without a folder for temporary files, the program has to get out of its own folder in another way. It is the same when
/// that folder is on another disk.
#[test]
fn it_is_installed_and_removes_itself() {
    let ana = Person::new("ana");
    let programs = ana.home().join(r"AppData\Local\Programs");
    let is_there = |key: &str| {
        let output = Command::new("reg").args(["query", key]).output().unwrap();
        output.status.success()
    };
    let is_listed =
        || is_there(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\stremiowt-rs");
    // These two are the only things here that are not in a folder of our own.
    assert!(
        !is_listed() && !is_there(r"HKCU\Software\Classes\stremiowt-rs"),
        "stremiowt-rs is installed on this computer, and this test would take it out of Windows' list"
    );
    let alone = ana.data().with_extension("installing");
    let other = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .share_mode(0)
        .open(&alone)
        .unwrap();
    assert!(ana.is_refused("install").contains("already"));
    drop(other);
    // Not made by the program, so it would stay.
    fs::remove_file(&alone).unwrap();
    ana.gets("install");
    assert!(is_listed() && !alone.exists());

    let mut uninstall = Command::new(programs.join(r"stremiowt-rs\stremiowt-rs.exe"));
    let like = ana.command("uninstall --yes");
    uninstall.args(like.get_args()).env_clear();
    uninstall.envs(
        like.get_envs()
            .filter_map(|(name, value)| Some((name, value?))),
    );
    let nowhere = ana.home().join("nowhere");
    uninstall.env("TEMP", &nowhere).env("TMP", &nowhere);
    let output = uninstall.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(!is_listed() && !alone.exists());
    until("nothing is left", || {
        (fs::read_dir(&programs).unwrap().count() == 0).then_some(())
    });
    let left: Vec<_> = (fs::read_dir(ana.data()).unwrap())
        .map(|file| file.unwrap().file_name())
        .collect();
    assert_eq!(left, ["settings.json"]);
}
