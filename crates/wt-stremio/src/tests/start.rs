//! The launcher, with `fake.sh` in the place of the computer's programs.

use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;
use tokio::net::{TcpListener, TcpSocket};
use wt_i18n::{LANGUAGES, Texts};
use wt_ports::{Page, PageError};

use super::*;
use crate::start::System;
use crate::{Presence, Stremio, StremioError};

/// A computer with the three programs and a port of its own. Files in the folder say what state it is in.
struct Computer {
    dir: TempDir,
    port: TcpSocket,
}

impl Computer {
    fn new(state: &[&str]) -> Computer {
        let dir = TempDir::new().unwrap();
        let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tests/fake.sh");
        for program in ["flatpak", "gdbus", "busctl"] {
            std::os::unix::fs::symlink(fake, dir.path().join(program)).unwrap();
        }
        // It refuses connections until somebody listens on it, and nobody else can take it.
        let port = TcpSocket::new_v4().unwrap();
        port.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let computer = Computer { dir, port };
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
            gdbus: self.path("gdbus").into(),
            busctl: self.path("busctl").into(),
            port: self.port.local_addr().unwrap().port(),
            quits_within: Duration::from_millis(500),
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
    assert_eq!(with.stremio().await.presence().await, Presence::Closed);
}

#[tokio::test]
async fn busctl_does_if_there_is_no_gdbus() {
    let computer = Computer::new(&["installed", "open"]);
    fs::remove_file(computer.path("gdbus")).unwrap();
    let stremio = computer.stremio().await;
    assert_eq!(stremio.presence().await, Presence::Open);
    stremio.ask_to_quit().await.unwrap();
    assert_eq!(stremio.presence().await, Presence::Closed);
}

#[tokio::test]
async fn somebody_else_has_the_port() {
    let computer = Computer::new(&["installed"]);
    let stremio = computer.stremio().await;
    let (link, mut events) = Link::open(&Texts::new("en")).await.unwrap();
    let _other: TcpListener = computer.port.listen(64).unwrap();
    assert_eq!(stremio.presence().await, Presence::PortTaken);
    let quit = stremio.ask_to_quit().await;
    assert!(matches!(quit, Err(StremioError::PortTaken)));
    let start = stremio.start(&link).await;
    assert!(matches!(start, Err(StremioError::PortTaken)));
    assert!(events.try_recv().is_err());
    let calls = fs::read_to_string(computer.dir.path().join("calls")).unwrap();
    assert!(!calls.contains("Activate") && !calls.contains("run"));
}

#[tokio::test]
async fn it_does_not_want_to_close() {
    let computer = Computer::new(&["installed", "open", "stuck"]);
    let stremio = computer.stremio().await;
    let quit = stremio.ask_to_quit().await;
    assert!(matches!(quit, Err(StremioError::StillOpen)));
    let calls = computer.read("calls");
    assert_eq!(calls.matches("Activate").count(), 1);
    assert!(calls.contains("org.gtk.Actions.Activate quit [] {}\n"));
}

#[tokio::test]
async fn from_start_to_start_again() {
    let computer = Computer::new(&["installed"]);
    let stremio = computer.stremio().await;
    let (link, mut events) = Link::open(&Texts::new("en")).await.unwrap();

    stremio.start(&link).await.unwrap();
    computer.until_open().await;
    let calls = computer.read("calls");
    let run = calls
        .lines()
        .find(|l| l.starts_with("flatpak run"))
        .unwrap();
    let hook = &link.shared().hook;
    assert_eq!(
        run,
        format!(
            "flatpak run com.stremio.Stremio --url \
             http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/?wt={}",
            hook.mark
        )
    );
    assert!(
        computer
            .read("node_options")
            .trim_end()
            .ends_with(&hook.option)
    );
    // Everybody can read a command line.
    let address = script_address(&link);
    let secret = address.split('/').nth(3).unwrap();
    assert_eq!((hook.mark.len(), secret.len()), (32, 32));
    assert_ne!(hook.mark, secret);

    assert_eq!(stremio.presence().await, Presence::Open);
    let second = stremio.start(&link).await;
    assert!(matches!(second, Err(StremioError::AlreadyOpen)));
    assert_eq!(link.eval("1").await, Err(PageError::Detached));
    assert!(events.try_recv().is_err());

    // Started again at once: the end of the first is told before anything of the second.
    stremio.ask_to_quit().await.unwrap();
    stremio.start(&link).await.unwrap();
    assert_eq!(events.try_recv(), Ok(CLOSED));
    computer.until_open().await;
    assert!(events.try_recv().is_err());
    stremio.ask_to_quit().await.unwrap();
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
    stremio.ask_to_quit().await.unwrap();
    assert_eq!(next(&mut events).await, CLOSED);
}

#[test]
fn every_error_has_its_texts() {
    let errors = [
        StremioError::NoFlatpak,
        StremioError::NotInstalled,
        StremioError::AlreadyOpen,
        StremioError::PortTaken,
        StremioError::StillOpen,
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
