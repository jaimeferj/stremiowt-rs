//! The program with a Stremio, a desktop and terminals that are not real. Rooms, relays, sessions and invites are, and
//! two copies of the program talk to each other through them.

mod controls;
mod ending;
mod fake;
mod rooms;
mod stremio;

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use fake::{FakeDesktop, FakeStremio, until};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use wt_app::command::Typed;
use wt_app::{App, Command, Line, Options, Remote, Settings, Talk, View};
use wt_i18n::Texts;
use wt_invite::Invite;
use wt_protocol::Msg;

/// Somebody with the program running.
struct Person {
    stremio: FakeStremio,
    desktop: Arc<FakeDesktop>,
    remote: Remote,
    /// The terminal it runs in.
    terminal: watch::Receiver<Vec<String>>,
    running: JoinHandle<Result<(), String>>,
    data: tempfile::TempDir,
}

/// What a test can change before it starts.
struct Setup {
    stremio: FakeStremio,
    desktop: FakeDesktop,
    options: Options,
    /// What is answered in the terminal it runs in. `None`: nobody is there.
    says_yes: Option<bool>,
}

/// Rooms are for a local network that does not exist: see `reach`.
const ADDRESS: Ipv4Addr = Ipv4Addr::new(10, 77, 0, 1);

fn invite_to(port: u16) -> String {
    let invite = Invite {
        server: format!("http://{ADDRESS}:{port}"),
        room: "A1B2C3".to_owned(),
    };
    invite.code()
}

impl Person {
    async fn start(name: &str, first: &str) -> Person {
        Self::start_with(name, first, |_| {}).await
    }

    async fn start_with(name: &str, first: &str, change: impl FnOnce(&mut Setup)) -> Person {
        let data = tempfile::tempdir().unwrap();
        let (stremio, events) = FakeStremio::new(false);
        let mut setup = Setup {
            stremio,
            desktop: FakeDesktop::new(),
            options: Options {
                settings: Settings::load(&data.path().join("settings.json")),
                texts: Texts::new("en"),
                user_name: Some(name.to_owned()),
                data_dir: data.path().to_owned(),
                port: 0,
                // Nobody listens there.
                streaming_server: "http://127.0.0.1:1".to_owned(),
                catalog: "http://127.0.0.1:1".to_owned(),
                open_url: Arc::new(|url| panic!("no browser here: {url}")),
                open_room: Arc::new(|_, _| Box::pin(wt_invite::host_at(ADDRESS, 0))),
                reach: |invite| invite.server.replace(&ADDRESS.to_string(), "127.0.0.1"),
                patience: Duration::from_millis(300),
            },
            says_yes: None,
        };
        change(&mut setup);
        let Setup {
            stremio,
            desktop,
            options,
            says_yes,
        } = setup;
        let desktop = Arc::new(desktop);
        let (home, lines) = Talk::home();
        let terminal = read(lines, says_yes);
        let (app, remote) = App::new(
            options,
            Arc::new(stremio.clone()),
            events,
            desktop.clone(),
            home,
        );
        let running = tokio::spawn(app.run(command(first)));
        Person {
            stremio,
            desktop,
            remote,
            terminal,
            running,
            data,
        }
    }

    /// Types `stremiowt-rs …` in another terminal, and gives what it printed.
    async fn types(&self, line: &str) -> Result<Vec<String>, String> {
        let (talk, mut lines) = Talk::client();
        self.remote.ask(command(line), talk);
        let mut printed = Vec::new();
        let answer = async {
            loop {
                match lines.recv().await {
                    Some(Line::Say(text)) => printed.extend(text.lines().map(str::to_owned)),
                    Some(Line::Ask(_, reply)) => drop(reply),
                    Some(Line::Done(result)) => break result,
                    None => panic!("no answer to {line}"),
                }
            }
        };
        timeout(Duration::from_secs(20), answer)
            .await
            .unwrap_or_else(|_| panic!("no end to {line}"))?;
        Ok(printed)
    }

    /// Clicks something in the panel.
    fn clicks(&self, msg: &str) {
        self.stremio.says(&format!(r#"{{"type":"panel",{msg}}}"#));
    }

    async fn view(&self, what: &str, is_so: impl FnMut(&View) -> bool) -> View {
        until(what, &mut self.remote.view.clone(), is_so).await
    }

    async fn terminal_says(&self, what: &str) {
        until(what, &mut self.terminal.clone(), |lines| {
            lines.iter().any(|line| line.contains(what))
        })
        .await;
    }

    /// In a room, connected, with this many people.
    async fn is_with(&self, people: usize) -> Msg {
        self.stremio
            .panel(&format!("{people} people"), |panel| {
                panel.flag("connected") && panel.arr("members").is_some_and(|m| m.len() == people)
            })
            .await
    }

    async fn is_at_the_start(&self) -> Msg {
        self.stremio
            .panel("the start", |panel| panel.str("mode") == Some("idle"))
            .await
    }

    /// What `status` gives as the invite.
    async fn invite(&self) -> String {
        let view = self
            .view("an invite", |view| {
                view.room().is_some_and(|room| room.hosted.is_some())
            })
            .await;
        view.room().unwrap().hosted.clone().unwrap().invite
    }

    async fn ends(self) -> Result<(), String> {
        timeout(Duration::from_secs(20), self.running)
            .await
            .expect("it does not end")
            .unwrap()
    }
}

/// Ana hosts, Bea is in her room.
async fn two() -> (Person, Person) {
    let ana = Person::start("Ana", "host").await;
    let bea = Person::start("Bea", &format!("join {}", ana.invite().await)).await;
    ana.is_with(2).await;
    bea.is_with(2).await;
    (ana, bea)
}

fn command(line: &str) -> Command {
    let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
    match Command::parse(&args).unwrap() {
        Typed::Command(command) => command,
        other => panic!("not a command: {other:?}"),
    }
}

fn read(
    mut lines: mpsc::UnboundedReceiver<Line>,
    says_yes: Option<bool>,
) -> watch::Receiver<Vec<String>> {
    let (print, terminal) = watch::channel(Vec::new());
    tokio::spawn(async move {
        while let Some(line) = lines.recv().await {
            let text = match line {
                Line::Say(text) => text,
                Line::Ask(text, reply) => {
                    let _ = reply.send(says_yes);
                    text
                }
                Line::Done(Ok(())) => continue,
                Line::Done(Err(text)) => format!("failed: {text}"),
            };
            print.send_modify(|lines| lines.push(text));
        }
    });
    terminal
}
