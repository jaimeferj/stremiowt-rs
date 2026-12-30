//! Into rooms and out of them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{Notify, watch};
use tokio::time::sleep;
use wt_app::{Command, OpenRoom, Settings};
use wt_invite::{HostedRoom, Invite, InviteError, Step};

use crate::fake::{Web, until};
use crate::{ADDRESS, Person, invite_to, two};

/// Opens rooms when the test says so.
#[derive(Clone, Default)]
pub struct Slowly {
    go: Arc<Notify>,
    /// The port of every relay there was, open or not.
    pub ports: Arc<Mutex<Vec<u16>>>,
    given_up: Arc<AtomicBool>,
    /// Told to the person who hosts.
    steps: Arc<Mutex<Vec<Step>>>,
    /// Whether friends can get in. As with a tunnel, not at first.
    friends: Option<watch::Receiver<bool>>,
}

impl Slowly {
    pub fn open(&self) -> OpenRoom {
        struct GivenUp(Arc<AtomicBool>);
        impl Drop for GivenUp {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let this = self.clone();
        Arc::new(move |_, on_step| {
            let this = this.clone();
            Box::pin(async move {
                let given_up = GivenUp(this.given_up.clone());
                for step in this.steps.lock().unwrap().drain(..) {
                    on_step(step);
                }
                this.go.notified().await;
                std::mem::forget(given_up);
                let mut room: HostedRoom = wt_invite::host_at(ADDRESS, 0).await?;
                this.ports.lock().unwrap().push(room.relay.port());
                if let Some(friends) = &this.friends {
                    room.reachable = friends.clone();
                }
                Ok(room)
            })
        })
    }

    /// The next room opens at once.
    pub fn go(&self) {
        self.go.notify_one();
    }

    /// Since it was last asked.
    pub fn was_given_up(&self) -> bool {
        self.given_up.swap(false, Ordering::SeqCst)
    }

    pub async fn all_closed(&self) {
        let ports = self.ports.lock().unwrap().clone();
        for port in ports {
            for _ in 0..100 {
                if TcpStream::connect(("127.0.0.1", port)).await.is_err() {
                    break;
                }
                sleep(Duration::from_millis(20)).await;
            }
            assert!(!wt_relay::answers(port).await, "a relay is still open");
        }
    }
}

#[tokio::test]
async fn from_the_panel_to_a_chat() {
    let ana = Person::start("someone", "").await;
    let bea = Person::start("someone", "").await;
    let start = ana.is_at_the_start().await;
    assert!(start.flag("open"), "the panel opens by itself");
    assert_eq!(start.str("name"), Some("someone"));

    ana.clicks(r#""action":"host","name":"Ana""#);
    let room = ana.is_with(1).await;
    assert!(room.flag("host") && !room.flag("open"));
    let code = room.str("code").unwrap().to_owned();
    assert!(Invite::parse(&code).is_some());

    bea.is_at_the_start().await;
    bea.clicks(&format!(
        r#""action":"join","name":" Bea ","code":"come in: {code} !""#
    ));
    let room = bea.is_with(2).await;
    assert!(!room.flag("host") && !room.contains("code") && !room.contains("notice"));
    ana.stremio
        .panel("both, with their Stremio", |panel| {
            let members = panel.arr("members").unwrap().iter();
            members
                .filter_map(|who| who.as_str())
                .eq(["Ana  · Stremio 5", "Bea  · Stremio 5"])
        })
        .await;

    ana.stremio.says(r#"{"type":"chat","text":"hello Bea"}"#);
    bea.stremio
        .until("the chat", |now| {
            now.was_told("chat", "text", "hello Bea") && now.was_told("chat", "from", "Ana")
        })
        .await;
    bea.stremio.says(r#"{"type":"chat","text":"hello Ana"}"#);
    ana.stremio
        .until("the answer", |now| {
            now.was_told("chat", "text", "hello Ana")
        })
        .await;

    // For the next time.
    for (person, name) in [(ana, "Ana"), (bea, "Bea")] {
        let settings = Settings::load(&person.data.path().join("settings.json"));
        assert_eq!(settings.name(), Some(name));
    }
}

#[tokio::test]
async fn from_the_terminal() {
    let ana = Person::start("Ana", "").await;
    assert_eq!(
        ana.types("leave").await.unwrap_err(),
        "No room at the moment."
    );
    let printed = ana.types("host --lan --name Zoe").await.unwrap();
    let code = ana.invite().await;
    assert!(
        printed.contains(&format!("Invite code: {code}")),
        "{printed:?}"
    );
    assert!(
        printed.contains(&"Local network only mode.".to_owned()),
        "{printed:?}"
    );
    ana.is_with(1).await;

    let bea = Person::start("Bea", "").await;
    let printed = bea.types(&format!("join {code}")).await.unwrap();
    assert!(
        printed.last().unwrap().ends_with("· connected"),
        "{printed:?}"
    );
    ana.is_with(2).await;
    let status = ana.types("status").await.unwrap();
    assert!(status[0].ends_with("· you are hosting"), "{status:?}");
    assert_eq!(status[1], "Participants: Zoe, Bea");
    for line in ["host", "join WT-abcdefgh"] {
        let refused = bea.types(line).await.unwrap_err();
        assert_eq!(refused, "You are already in a room: leave it first.");
    }
}

#[tokio::test]
async fn opening_takes_time_and_says_what_it_is_doing() {
    let slowly = Slowly::default();
    *slowly.steps.lock().unwrap() = vec![
        Step::Downloading(None),
        Step::Downloading(Some(40)),
        Step::Downloading(Some(41)),
    ];
    let open = slowly.open();
    let ana = Person::start_with("Ana", "host", move |setup| setup.options.open_room = open).await;
    let panel = ana
        .stremio
        .panel("the download", |panel| {
            panel.str("message").is_some_and(|m| m.ends_with(" 41 %"))
        })
        .await;
    assert_eq!(panel.str("mode"), Some("busy"));
    assert_eq!(
        ana.types("host").await.unwrap_err(),
        "A room is already being opened."
    );
    // An impatient click is not a mistake to tell anybody about.
    ana.clicks(r#""action":"host","name":"Ana""#);
    let status = ana.types("status").await.unwrap();
    assert!(status[0].starts_with("First time hosting"), "{status:?}");
    slowly.go();
    ana.is_with(1).await;
    let terminal = ana.terminal.borrow().clone();
    let downloads = terminal.iter().filter(|line| line.contains("cloudflared"));
    assert_eq!(downloads.count(), 1, "{terminal:?}");
}

#[tokio::test]
async fn the_host_is_told_when_friends_can_get_in() {
    let (friends, seen) = watch::channel(false);
    let slowly = Slowly {
        friends: Some(seen),
        ..Slowly::default()
    };
    slowly.go();
    let open = slowly.open();
    let ana = Person::start_with("Ana", "host", move |setup| setup.options.open_room = open).await;

    // The room can be used meanwhile.
    let room = ana.is_with(1).await;
    assert!(room.str("notice").unwrap().contains("can't get in yet"));
    ana.types("controls on").await.unwrap();
    let status = ana.types("status --json").await.unwrap();
    assert!(status[0].contains(r#""friendsCanJoin":false"#));

    friends.send_replace(true);
    ana.stremio
        .panel("no notice", |panel| !panel.contains("notice"))
        .await;
    ana.stremio
        .until("a toast", |now| {
            now.was_told("toast", "text", "Your friends can get in.")
        })
        .await;
    ana.terminal_says("Your friends can get in.").await;

    // `cloudflared` ended.
    friends.send_replace(false);
    ana.stremio
        .panel("the bad news", |panel| {
            panel
                .str("notice")
                .is_some_and(|n| n.contains("has stopped"))
        })
        .await;
}

#[tokio::test]
async fn giving_up_while_a_room_opens() {
    let slowly = Slowly::default();
    let open = slowly.open();
    let ana = Person::start_with("Ana", "", move |setup| setup.options.open_room = open).await;
    ana.is_at_the_start().await;
    ana.clicks(r#""action":"host","name":"Ana""#);
    ana.stremio
        .panel("busy", |panel| panel.str("mode") == Some("busy"))
        .await;
    assert_eq!(
        ana.types("leave").await.unwrap(),
        ["Opening the room was cancelled."]
    );
    assert!(slowly.was_given_up());
    ana.is_at_the_start().await;
    assert_eq!(ana.stremio.now().reloads, 0, "there was no room yet");

    // With the button of the panel.
    ana.clicks(r#""action":"host","name":"Ana""#);
    ana.stremio
        .panel("busy", |panel| panel.str("mode") == Some("busy"))
        .await;
    ana.clicks(r#""action":"leave""#);
    ana.is_at_the_start().await;
    assert!(slowly.was_given_up());

    // At the very moment when it opens: either way no room is left behind.
    for turns in 0..30 {
        ana.remote.tell(Command::Host {
            name: None,
            lan: false,
        });
        slowly.go();
        for _ in 0..turns {
            tokio::task::yield_now().await;
        }
        ana.types("leave").await.unwrap();
        ana.view("no room", |view| view.room().is_none()).await;
    }
    assert!(!slowly.ports.lock().unwrap().is_empty());
    slowly.all_closed().await;
    ana.is_at_the_start().await;
}

#[tokio::test]
async fn it_says_why_no_room_opened() {
    let ana = Person::start_with("Ana", "", |setup| {
        setup.options.open_room =
            Arc::new(|_, _| Box::pin(async { Err(InviteError::Tunnel("no way out".to_owned())) }));
    })
    .await;
    let expected = "Internet access failed (no way out). Check your connection and try again.";
    assert_eq!(ana.types("host").await.unwrap_err(), expected);
    let panel = ana.is_at_the_start().await;
    assert_eq!(panel.str("message"), Some(expected));
    assert!(panel.flag("error"));
}

/// What the page says is for the room it was in when it said it.
#[tokio::test]
async fn nothing_reaches_the_wrong_room() {
    let mut torrents = Web::start("200 OK", "{}").await;
    let address = torrents.url();
    let slowly = Slowly::default();
    let open = slowly.open();
    let ana = Person::start_with("Ana", "", move |setup| {
        setup.options.open_room = open;
        setup.options.streaming_server = address;
    })
    .await;
    ana.is_at_the_start().await;
    let plays = |hash: &str| {
        ana.stremio.says(&format!(
            r#"{{"type":"torrent","hash":"{}","idx":0}}"#,
            hash.repeat(40)
        ));
    };

    // Said while the room opens: its session must know it. It shows by letting go of it for the next one.
    ana.clicks(r#""action":"host","name":"Ana""#);
    plays("a");
    slowly.go();
    ana.is_with(1).await;
    plays("b");
    torrents
        .until_asked(&format!("/{}/remove", "a".repeat(40)))
        .await;

    // The page is still there for a moment after leaving. This one stays there for as long as the test wants.
    ana.stremio.change(|now| now.by_itself = false);
    let first = ana.invite().await;
    let bea = Person::start("Bea", &format!("join {first}")).await;
    bea.is_with(2).await;
    ana.types("leave").await.unwrap();
    plays("c");
    ana.stremio.says(r#"{"type":"chat","text":"too late"}"#);
    ana.clicks(r#""action":"host","name":"Ana""#);
    ana.types("status").await.unwrap();
    assert!(ana.remote.view.borrow().room().is_none());
    assert_eq!(slowly.ports.lock().unwrap().len(), 1);
    ana.stremio.attach();
    ana.is_at_the_start().await;

    // The next room knows nothing of the last.
    ana.clicks(r#""action":"host","name":"Ana""#);
    slowly.go();
    ana.is_with(1).await;
    assert_ne!(ana.invite().await, first);
    plays("d");
    plays("e");
    torrents
        .until_asked(&format!("/{}/remove", "d".repeat(40)))
        .await;
    assert_eq!(torrents.asked().len(), 2, "{:?}", torrents.asked());
    assert!(!bea.stremio.now().was_told("chat", "text", "too late"));
}

#[tokio::test]
async fn leaving_and_joining_again() {
    let (ana, bea) = two().await;
    bea.clicks(r#""action":"leave""#);
    bea.is_at_the_start().await;
    assert_eq!(bea.stremio.now().reloads, 1, "a normal page again");
    bea.types(&format!("join {}", ana.invite().await))
        .await
        .unwrap();
    ana.stremio.says(r#"{"type":"chat","text":"again"}"#);
    bea.stremio
        .until("the chat", |now| now.was_told("chat", "text", "again"))
        .await;
}

#[tokio::test]
async fn another_version() {
    // What the original's relay answers.
    let relay = Web::start("409 Conflict", "3.5").await;
    let bea = Person::start("Bea", "").await;
    let code = invite_to(relay.port);
    let expected = "The host uses StremioWT version 3.5, and this program speaks version 3.6. Both sides need the same one.";
    let refused = bea.types(&format!("join {code}")).await.unwrap_err();
    assert_eq!(refused, expected);
    let panel = bea.is_at_the_start().await;
    assert_eq!(panel.str("message"), Some(expected));
    assert_eq!(panel.str("invite"), Some(code.as_str()), "to try again");
    bea.stremio
        .until("a toast in the page that comes after", |now| {
            now.was_told("toast", "text", expected)
        })
        .await;
}

#[tokio::test]
async fn a_full_room() {
    let ana = Person::start("Ana", "host").await;
    ana.is_with(1).await;
    let invite = ana.invite().await;
    let Invite { server, room, .. } = Invite::parse(&invite).unwrap();
    let server = server.unwrap();
    let port: u16 = server.rsplit(':').next().unwrap().parse().unwrap();
    for id in 1..20 {
        let mut guest = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let ask = format!("GET /r/{room}/poll?id=guest{id}&name=G{id}&v=3.6 HTTP/1.1\r\n\r\n");
        guest.write_all(ask.as_bytes()).await.unwrap();
        let mut answer = String::new();
        guest.read_to_string(&mut answer).await.unwrap();
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    }
    ana.is_with(20).await;
    let bea = Person::start("Bea", "").await;
    let refused = bea.types(&format!("join {invite}")).await.unwrap_err();
    assert_eq!(refused, "This room is full (20 people maximum).");
    bea.is_at_the_start().await;
}

/// Before that the relay keeps nothing for the host, who would not hear what the first friend does.
#[tokio::test]
async fn the_invite_is_given_once_the_host_is_in_the_room() {
    let ana = Person::start_with("Ana", "", |setup| {
        setup.stremio.change(|now| now.by_itself = false);
        setup.options.patience = Duration::from_millis(300);
    })
    .await;
    // Stremio is open, but its page is still loading.
    let printed = ana.types("host").await.unwrap();
    assert!(
        printed.last().unwrap().ends_with("· connecting…"),
        "{printed:?}"
    );
    let has_invite = |lines: &[String]| lines.iter().any(|line| line.contains("WT-"));
    assert!(!has_invite(&printed), "{printed:?}");
    ana.clicks(r#""action":"copy-code""#);
    let status = ana.types("status").await.unwrap();
    assert!(!has_invite(&status), "{status:?}");
    assert!(ana.remote.view.borrow().room().unwrap().hosted.is_none());
    assert!(ana.desktop.shown().copied.is_empty());

    ana.stremio.attach();
    let invite = ana.invite().await;
    ana.terminal_says(&invite).await;
    let bea = Person::start("Bea", &format!("join {invite}")).await;
    bea.is_with(2).await;
    ana.is_with(2).await;
}

#[tokio::test]
async fn nobody_answers() {
    let bea = Person::start_with("Bea", "", |setup| {
        setup.options.patience = Duration::from_millis(300);
    })
    .await;
    let printed = bea.types(&format!("join {}", invite_to(1))).await.unwrap();
    assert_eq!(
        printed.last().unwrap(),
        "Still no answer from the room. We keep trying."
    );
    let status = bea.types("status").await.unwrap();
    assert!(status[0].ends_with("· connecting…"), "{status:?}");
    assert_eq!(bea.types("leave").await.unwrap(), ["You left the room."]);
}

#[tokio::test]
async fn what_is_no_invite() {
    let bea = Person::start("Bea", "").await;
    bea.is_at_the_start().await;
    let refused = bea.types("join hello you").await.unwrap_err();
    let expected =
        "This code is not valid: a short code has 10 characters, and a long code starts with WT-.";
    assert_eq!(refused, expected);
    // Typed in a terminal, so the panel has nothing to do with it.
    assert_eq!(bea.is_at_the_start().await.str("message"), Some(""));

    bea.clicks(r#""action":"join","name":"Bea","code":"K7MQ-2X9F""#);
    let panel = bea
        .stremio
        .panel("an error", |panel| panel.flag("error"))
        .await;
    assert_eq!(panel.str("message"), Some(expected));
    assert_eq!(panel.str("invite"), Some("K7MQ-2X9F"));
    // The page shows nothing of what needs a server unless it is told that there is one.
    assert!(!panel.contains("gifs"));
}

#[tokio::test]
async fn short_codes_and_a_page_for_friends_if_the_settings_say_so() {
    let mut codes = Web::start("200 OK", r#"{"ok":true}"#).await;
    let settings = format!(
        r#"{{"shortCodeServer":"{}","invitePage":"https://page.example/"}}"#,
        codes.url()
    );
    let ana = Person::start_with("Ana", "host", |setup| {
        let file = setup.options.data_dir.join("settings.json");
        std::fs::write(&file, settings).unwrap();
        setup.options.settings = Settings::load(&file);
    })
    .await;
    let room = ana
        .stremio
        .panel("a short code", |panel| {
            panel.str("code").is_some_and(|code| code.len() == 8)
        })
        .await;
    assert!(room.flag("shortCodes") && !room.contains("gifs"));
    codes.until_asked("POST /room").await;
    assert!(codes.asked()[0].contains(room.str("code").unwrap()));
    let long = ana.invite().await;
    assert_eq!(
        room.str("link"),
        Some(format!("https://page.example#{long}").as_str())
    );
    ana.terminal_says(room.str("code").unwrap()).await;

    // And back into an invite.
    let Invite { server, room, .. } = Invite::parse(&long).unwrap();
    let server = server.unwrap();
    let codes = Web::start("200 OK", format!(r#"{{"s":"{server}","r":"{room}"}}"#)).await;
    let unknown = Web::start("404 Not Found", "").await;
    for (server, works) in [(&unknown, false), (&codes, true)] {
        let settings = format!(r#"{{"shortCodeServer":"{}"}}"#, server.url());
        let bea = Person::start_with("Bea", "", |setup| {
            let file = setup.options.data_dir.join("settings.json");
            std::fs::write(&file, settings).unwrap();
            setup.options.settings = Settings::load(&file);
        })
        .await;
        let joined = bea.types("join k7mq-2x9f").await;
        assert_eq!(joined.is_ok(), works, "{joined:?}");
        assert_eq!(server.asked(), ["GET /room/K7MQ2X9F"]);
        if !works {
            let panel = bea.is_at_the_start().await;
            assert_eq!(panel.str("invite"), Some("K7MQ2X9F"));
        }
    }
}

#[tokio::test]
async fn the_invite_on_the_clipboard() {
    let ana = Person::start("Ana", "host").await;
    ana.is_with(1).await;
    let code = ana.invite().await;

    // The page did it, during the click.
    ana.clicks(r#""action":"copy-code","done":true"#);
    ana.types("status").await.unwrap();
    assert!(ana.desktop.shown().copied.is_empty());
    // It could not.
    ana.clicks(r#""action":"copy-code","done":false"#);
    ana.desktop
        .until("a copy", |shown| shown.copied == [code.as_str()])
        .await;
    assert!(!ana.stremio.now().was_told("toast", "text", "copied"));
    // From the tray, where nothing else would show that it worked.
    ana.remote.tell(Command::CopyInvite);
    ana.stremio
        .until("a toast", |now| {
            now.was_told("toast", "text", "Invite code copied")
        })
        .await;
    assert_eq!(ana.desktop.shown().copied.len(), 2);

    let ana = Person::start_with("Ana", "host", |setup| setup.desktop.has_clipboard = false).await;
    ana.is_with(1).await;
    ana.clicks(r#""action":"copy-code""#);
    ana.stremio
        .until("the bad news", |now| {
            now.was_told("toast", "text", "could not be copied")
        })
        .await;
}

/// A host who has just begun.
pub async fn opening(slowly: &Slowly) -> Person {
    let open = slowly.open();
    let ana = Person::start_with("Ana", "host", move |setup| setup.options.open_room = open).await;
    until("opening", &mut ana.remote.view.clone(), |view| {
        matches!(view.place, wt_app::view::Place::Opening(_))
    })
    .await;
    ana
}

/// Through the relay of the one who opened the room, there and back.
#[tokio::test]
async fn each_one_sees_the_ping_to_the_other() {
    let (ana, bea) = two().await;
    for (who, other) in [(&ana, "Bea"), (&bea, "Ana")] {
        who.clicks(r#""action":"ping""#);
        who.stremio
            .until("the ping", |now| now.was_told("ping", "who", other))
            .await;
    }
}
