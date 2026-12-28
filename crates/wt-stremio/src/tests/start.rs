//! The launcher, with `fake.sh` in the place of `flatpak`.

use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;
use wt_i18n::{LANGUAGES, Texts};
use wt_ports::{Page, PageError};

use super::bus::Desktop;
use super::*;
use crate::start::System;
use crate::{Presence, Stremio, StremioError};

/// Files in the folder say what state it is in.
struct Computer {
    dir: TempDir,
    desktop: Desktop,
}

impl Computer {
    fn new(state: &[&str]) -> Computer {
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
        }
    }

    async fn stremio(&self) -> Stremio {
        Stremio::find_in(self.system()).await.unwrap()
    }

    /// The app starts a moment after `start` has returned.
    async fn until_open(&self) {
        let open = async {
            while !self.path("open").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        timeout(SOON, open).await.unwrap();
    }

    fn close(&self) {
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
async fn from_start_to_start_again() {
    let computer = Computer::new(&["installed"]);
    let stremio = computer.stremio().await;
    let (link, mut events) = Link::open(&Texts::new("en")).await.unwrap();

    stremio.start(&link).await.unwrap();
    computer.until_open().await;
    let hook = &link.shared().hook;
    let calls = computer.read("calls");
    assert_eq!(
        calls.lines().last().unwrap(),
        format!(
            "run com.stremio.Stremio --url \
             http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/?wt={}",
            hook.mark
        )
    );
    assert!(computer.read("environment").contains(&hook.option));
    // Everybody can read a command line.
    let address = script_address(&link);
    let secret = address.split('/').nth(3).unwrap();
    assert_eq!((hook.mark.len(), secret.len()), (32, 32));
    assert_ne!(hook.mark, secret);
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
async fn a_start_that_fails_can_be_tried_again() {
    let computer = Computer::new(&["installed"]);
    let stremio = computer.stremio().await;
    let (link, mut events) = Link::open(&Texts::new("en")).await.unwrap();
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
