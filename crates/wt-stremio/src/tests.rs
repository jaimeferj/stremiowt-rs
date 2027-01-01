//! Neither Stremio, its ports nor the Internet. The two scripts run in Node, which these tests need.
#![cfg(target_os = "linux")]

mod bus;
mod choices;
mod close;
mod hook;
mod host;
mod line;
mod link;
mod own_action;
mod page;
mod ping;
mod reserve;
mod roulette;
mod roulette_together;
mod size;
mod start;
mod stats;
mod streaming;
mod subtitles;
mod volume;
mod windows;

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc;
use tokio::time::timeout;
use wt_ports::PageEvent;

use wt_i18n::Texts;

use crate::Link;
use crate::desktop::{Bus, Desktop};
use crate::flathub;

const SOON: Duration = Duration::from_secs(20);

/// One of the `.mjs` files here. It ends with the test.
struct Node {
    child: Child,
    input: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Node {
    fn start(file: &str, arg: &str, options: &str) -> Node {
        Self::start_in(None, file, arg, options)
    }

    /// `home` has the person's folders, as an app from Flathub sees them. Without it there is no place for a folder of ours.
    fn start_in(home: Option<&Path>, file: &str, arg: &str, options: &str) -> Node {
        let mut node = Command::new("node");
        node.env_remove("XDG_DATA_HOME").env_remove("APP_PATH");
        if let Some(home) = home {
            // `guard.cjs` makes it the home. `node` itself may be a script that needs the real one.
            node.env("WT_HOME", home);
        }
        let mut child = node
            .arg(format!("{}/src/tests/{file}", env!("CARGO_MANIFEST_DIR")))
            .arg(arg)
            .env("NODE_OPTIONS", options)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("these tests need `node`");
        Node {
            input: child.stdin.take().unwrap(),
            lines: BufReader::new(child.stdout.take().unwrap()).lines(),
            child,
        }
    }

    async fn line(&mut self) -> String {
        let line = timeout(SOON, self.lines.next_line()).await;
        line.expect("no line in time").unwrap().expect("Node ended")
    }

    /// Runs one line in the page of `page.mjs`; its value as JSON.
    async fn run(&mut self, js: &str) -> String {
        self.input
            .write_all(format!("{js}\n").as_bytes())
            .await
            .unwrap();
        self.line().await
    }
}

async fn next(events: &mut mpsc::UnboundedReceiver<PageEvent>) -> PageEvent {
    let event = timeout(SOON, events.recv()).await;
    event.expect("no event in time").expect("the link is gone")
}

/// The tests must not reach the desktop of whoever runs them.
fn no_desktop() -> Desktop {
    Desktop {
        bus: Bus(Some("unix:path=/dev/null".into())),
        opener: "false".into(),
        on_after: Duration::from_secs(60),
    }
}

async fn link_on(desktop: Desktop) -> (Link, mpsc::UnboundedReceiver<PageEvent>) {
    flathub::open_on(desktop, &Texts::new("en")).await.unwrap()
}

const GONE: PageEvent = PageEvent::Detached { closed: false };
const CLOSED: PageEvent = PageEvent::Detached { closed: true };

/// What only Stremio's server is told.
fn script_address(link: &Link) -> String {
    link.shared().extras.script_address.clone()
}
