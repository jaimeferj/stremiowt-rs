//! `install` and `uninstall`. What they do to each file is tested in `wt-install`.

use std::fs::{self, File};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::{Command, Stdio};

use crate::{Person, Running, text};

const FILES: [&str; 3] = [
    ".local/bin/stremiowt-rs",
    ".local/share/applications/stremiowt-rs.desktop",
    ".local/share/icons/hicolor/scalable/apps/stremiowt-rs.svg",
];

impl Person {
    /// Whether the Stremio app is there. Nobody asks the real `flatpak`.
    fn has_stremio(&self, has: bool) {
        let flatpak = self.dir.path().join("bin/flatpak");
        let answer = if has {
            "echo com.stremio.Stremio"
        } else {
            "exit 1"
        };
        fs::write(&flatpak, format!("#!/bin/sh\n{answer}\n")).unwrap();
        fs::set_permissions(&flatpak, fs::Permissions::from_mode(0o700)).unwrap();
    }

    /// What there is in the home, folders left out.
    fn files(&self) -> Vec<String> {
        let mut files = Vec::new();
        let mut folders = vec![self.home()];
        while let Some(folder) = folders.pop() {
            for file in fs::read_dir(folder).unwrap() {
                let file = file.unwrap();
                if file.file_type().unwrap().is_dir() {
                    folders.push(file.path());
                } else {
                    let path = file.path();
                    files.push(
                        path.strip_prefix(self.home())
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .into(),
                    );
                }
            }
        }
        files.sort();
        files
    }

    /// Runs a command with the program that was installed.
    fn installed(&self, args: &str) -> Command {
        let mut command = self.command(args);
        let mut installed = Command::new(self.home().join(FILES[0]));
        installed
            .args(command.get_args())
            .env_clear()
            .stdin(Stdio::null());
        for (name, value) in command.get_envs() {
            installed.env(name, value.unwrap());
        }
        command = installed;
        command
    }
}

#[test]
fn it_is_installed_used_and_removed() {
    let ana = Person::new("ana");
    ana.has_stremio(true);
    ana.has_cloudflared();
    let said = ana.gets("install");
    assert!(
        said.contains("Installed.") && !said.contains("flatpak"),
        "{said}"
    );
    for file in FILES {
        assert!(ana.home().join(file).exists(), "{file}");
    }

    // The one that was installed is the whole program.
    let running = Running::new(ana.installed("host --name Zoé"));
    ana.status_when("an invite", |status| status.str("invite").is_some());
    let before = ana.files();
    let why = ana.is_refused("uninstall --yes");
    assert!(why.contains("stremiowt-rs quit"), "{why}");
    assert_eq!(ana.files(), before);
    ana.gets("quit");
    assert!(running.ends().success());

    // Our Stremio can still be there after the program.
    let open = ana.dir.path().join("run/stremio-is-open");
    fs::write(&open, "").unwrap();
    let why = ana.is_refused("uninstall --yes");
    assert!(why.contains("Close it first"), "{why}");
    fs::remove_file(&open).unwrap();
    // Nobody knows.
    symlink(&open, &open).unwrap();
    let why = ana.is_refused("uninstall --yes");
    assert!(why.contains("cannot tell"), "{why}");
    fs::remove_file(&open).unwrap();

    // Nobody answers here.
    let why = ana.is_refused("uninstall");
    assert!(why.contains("--yes"), "{why}");
    assert_eq!(ana.files(), before);
    // Nothing that a command would wait for.
    assert!(!ana.socket().exists());

    let output = ana.installed("uninstall --yes").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(text(&output.stdout).ends_with("Removed.\n"), "{output:?}");
    // It wrote these, and not the program. `pid` is of the `cloudflared` that is not real.
    assert_eq!(
        ana.files(),
        [
            ".local/share/stremiowt-rs/pid",
            ".local/share/stremiowt-rs/settings.json"
        ]
    );
    ana.gets("uninstall --yes --everything");
    assert_eq!(ana.files(), [""; 0]);
    assert!(!ana.data().exists() && !ana.socket().exists());
}

#[test]
fn only_one_installs_or_removes() {
    let ana = Person::new("ana");
    ana.has_stremio(true);
    let other = File::open(ana.home()).unwrap();
    other.lock().unwrap();
    for command in ["install", "uninstall --yes"] {
        let why = ana.is_refused(command);
        assert!(why.contains("already"), "{why}");
    }
    // Not by closing it: a program that another test starts right now has it open too, for a moment.
    other.unlock().unwrap();
    // Over ssh, for example, there may be no login session.
    let output = (ana.command("install").env_remove("XDG_RUNTIME_DIR"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    ana.gets("uninstall --yes");
    assert_eq!(ana.files(), [""; 0]);
}

#[test]
fn it_says_that_stremio_is_missing() {
    let ana = Person::new("ana");
    ana.has_stremio(false);
    let said = ana.gets("install");
    assert!(said.contains("Installed."), "{said}");
    assert!(
        said.contains("flatpak install flathub com.stremio.Stremio"),
        "{said}"
    );
}
