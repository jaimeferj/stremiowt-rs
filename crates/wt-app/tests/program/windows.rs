//! Somebody at a Windows computer: folders of their own.

use std::env;
use std::fs::{self, File};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::program;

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
        File::options().read(true).write(true).open(pipe).unwrap()
    }
}
