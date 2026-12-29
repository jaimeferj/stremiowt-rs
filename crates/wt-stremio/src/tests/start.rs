//! The launcher, with `fake.sh` in the place of `flatpak`.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;
use wt_i18n::{LANGUAGES, Texts};
use wt_ports::{Page, PageError};

use super::bus::Desktop;
use super::*;
use crate::start::{System, is_one_ours, is_ours};
use crate::{Presence, Stremio, StremioError, ours_is_open};

/// Files in the folder say what state it is in.
pub struct Computer {
    dir: TempDir,
    desktop: Desktop,
}

impl Computer {
    pub fn new(state: &[&str]) -> Computer {
        let dir = TempDir::new().unwrap();
        let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tests/fake.sh");
        std::os::unix::fs::symlink(fake, dir.path().join("flatpak")).unwrap();
        let desktop = Desktop::new();
        let computer = Computer { dir, desktop };
        for name in state {
            fs::write(computer.path(name), "").unwrap();
        }
        computer
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap_or_default()
    }

    fn system(&self) -> System {
        System {
            flatpak: self.path("flatpak").into(),
            bus: self.desktop.bus(),
            ends_within: Duration::from_millis(500),
            vars: Some(HashMap::new()),
        }
    }

    pub async fn stremio(&self) -> Stremio {
        Stremio::find_in(self.system()).await.unwrap()
    }

    /// The app starts a moment after `start` has returned.
    pub async fn until_open(&self) {
        let open = async {
            while !self.path("open").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        timeout(SOON, open).await.unwrap();
    }

    /// What the app was started with, by the name of the variable.
    pub fn variable(&self, name: &str) -> Option<String> {
        let environment = self.read("environment");
        let mut lines = environment.lines();
        lines.find_map(|line| Some(line.strip_prefix(name)?.strip_prefix('=')?.to_owned()))
    }

    pub fn close(&self) {
        fs::remove_file(self.path("open")).unwrap();
    }
}

#[tokio::test]
async fn finding_it() {
    let nothing = Computer::new(&[]);
    fs::remove_file(nothing.path("flatpak")).unwrap();
    let found = Stremio::find_in(nothing.system()).await;
    assert!(matches!(found, Err(StremioError::NoFlatpak)));

    let without = Computer::new(&[]);
    let found = Stremio::find_in(without.system()).await;
    assert!(matches!(found, Err(StremioError::NotInstalled)));

    let with = Computer::new(&["installed"]);
    with.stremio().await;
}

#[tokio::test]
async fn is_another_one_open() {
    let computer = Computer::new(&["installed"]);
    let mut system = computer.system();
    let stremio = computer.stremio().await;
    assert_eq!(stremio.presence().await, Presence::Closed);
    let name = "com.stremio.Stremio".to_owned();
    computer.desktop.names.lock().unwrap().insert(name);
    assert_eq!(stremio.presence().await, Presence::Open);
    // Without a session bus there is no way to tell, and nothing depends on it.
    system.bus.0 = Some("unix:path=/nothing/here".to_owned());
    let stremio = Stremio::find_in(system).await.unwrap();
    assert_eq!(stremio.presence().await, Presence::Closed);
}

#[tokio::test]
async fn is_one_of_ours_open() {
    let page = "http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/";
    let us = std::os::unix::fs::MetadataExt::uid(&fs::metadata("/proc/self").unwrap());
    for (address, ours) in [
        (format!("{page}?wt=0123456789abcdef"), true),
        (page.to_owned(), false),
        (format!("{page}#/?wt=0"), false),
        (format!("about {page}?wt=0"), false),
    ] {
        // Not called `stremio`, and it has more arguments. It ends when its input does.
        let mut process = Command::new("sh")
            .args(["-c", "read line; exit 0", "sh", "--url", &address, "-v"])
            .stdin(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let place = PathBuf::from(format!("/proc/{}", process.id().unwrap()));
        // `spawn` is back a moment before the new process has its command line.
        while fs::read(place.join("cmdline")).unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        assert_eq!(is_ours(&place, us).unwrap(), ours, "{address}");
        // The other tests, and whoever runs them, may have one open too, so only this answer is certain.
        if ours {
            assert!(ours_is_open().unwrap());
        }
        assert!(!is_ours(&place, us + 1).unwrap(), "of another user");
        drop(process.stdin.take());
        process.wait().await.unwrap();
        assert!(!is_ours(&place, us).unwrap(), "it has ended");
    }
}

#[test]
fn a_process_that_cannot_be_read() {
    let us = std::os::unix::fs::MetadataExt::uid(&fs::metadata("/proc/self").unwrap());
    let processes = tempfile::tempdir().unwrap();
    for strange in ["1", "3"] {
        fs::create_dir_all(processes.path().join(strange).join("cmdline")).unwrap();
    }
    // Whoever asks before they delete its films must not take this for a no.
    assert!(is_one_ours(processes.path(), us).is_err());

    fs::create_dir(processes.path().join("2")).unwrap();
    let line =
        "stremio\0--url\0http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/?wt=0\0";
    fs::write(processes.path().join("2/cmdline"), line).unwrap();
    assert!(is_one_ours(processes.path(), us).unwrap());
}

#[tokio::test]
async fn from_start_to_start_again() {
    let computer = Computer::new(&["installed"]);
    let stremio = computer.stremio().await;
    let (link, mut events) = link_on(no_desktop()).await;

    stremio.start(&link).await.unwrap();
    computer.until_open().await;
    let calls = computer.read("calls");
    let (run, mark) = calls.lines().last().unwrap().split_once("?wt=").unwrap();
    assert_eq!(
        run,
        "run --no-session-bus --env=DBUS_SESSION_BUS_ADDRESS=disabled: com.stremio.Stremio \
         --url http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/"
    );
    // Everybody can read a command line.
    let address = script_address(&link);
    let secret = address.split('/').nth(3).unwrap();
    assert_eq!((mark.len(), secret.len()), (32, 32));
    assert_ne!(mark, secret);
    let options = computer.variable("NODE_OPTIONS").unwrap();
    assert!(options.contains(mark) && options.contains(secret));
    assert_eq!(link.eval("1").await, Err(PageError::Detached));

    // One is enough.
    stremio.start(&link).await.unwrap();
    assert_eq!(computer.read("calls"), calls);
    assert!(events.try_recv().is_err());

    // Started again at once: the end of the first is told before anything of the second.
    computer.close();
    stremio.start(&link).await.unwrap();
    assert_eq!(events.try_recv(), Ok(CLOSED));
    computer.until_open().await;
    assert!(events.try_recv().is_err());
    computer.close();
    assert_eq!(next(&mut events).await, CLOSED);
}

#[tokio::test]
async fn the_proxy_settings() {
    let computer = Computer::new(&["installed"]);
    for theirs in ["", "https_proxy", "ALL_PROXY"] {
        let mut system = computer.system();
        let vars = system.vars.as_mut().unwrap();
        vars.insert("NODE_OPTIONS", "--no-warnings".to_owned());
        if !theirs.is_empty() {
            vars.insert(theirs, "http://proxy.example:3128".to_owned());
        }
        let stremio = Stremio::find_in(system).await.unwrap();
        let (link, _events) = link_on(no_desktop()).await;
        stremio.start(&link).await.unwrap();
        computer.until_open().await;
        let ours = computer.variable("http_proxy").unwrap();
        let port = ours.strip_prefix("http://127.0.0.1:").unwrap();
        let options = computer.variable("NODE_OPTIONS").unwrap();
        assert!(options.starts_with("--no-warnings --import="));
        assert!(options.contains(&format!("PROXY%20%3D%20{port}%3B")));
        assert_eq!(options.contains("proxy.example"), !theirs.is_empty());
        // Ours decides who goes through the person's own, except where there is nothing to decide.
        let https = computer.variable("https_proxy").unwrap();
        assert_eq!(
            https,
            if theirs.is_empty() {
                "direct://"
            } else {
                &ours
            }
        );
        let resolver = computer.variable("GIO_USE_PROXY_RESOLVER");
        assert_eq!(resolver.as_deref(), Some("libproxy"));
        for name in ["no_proxy", "all_proxy", "HTTP_PROXY", "ALL_PROXY"] {
            assert_eq!(computer.variable(name), None, "{name}");
        }
        computer.close();
    }
}

#[tokio::test]
async fn a_start_that_fails_can_be_tried_again() {
    let computer = Computer::new(&["installed"]);
    let stremio = computer.stremio().await;
    let (link, mut events) = link_on(no_desktop()).await;
    let hidden = computer.path("hidden");
    fs::rename(computer.path("flatpak"), &hidden).unwrap();
    for _ in 0..2 {
        let start = stremio.start(&link).await;
        assert!(matches!(start, Err(StremioError::Start(_))));
    }
    assert!(events.try_recv().is_err());
    fs::rename(hidden, computer.path("flatpak")).unwrap();
    stremio.start(&link).await.unwrap();
    computer.until_open().await;
    computer.close();
    assert_eq!(next(&mut events).await, CLOSED);
}

#[test]
fn every_error_has_its_texts() {
    let errors = [
        StremioError::NoFlatpak,
        StremioError::NotInstalled,
        StremioError::Start(std::io::ErrorKind::Other.into()),
    ];
    for (lang, _) in LANGUAGES {
        let table = Texts::new(lang).for_page();
        for error in &errors {
            assert!(
                table.iter().any(|(french, _)| *french == error.text()),
                "{error}"
            );
        }
    }
}
