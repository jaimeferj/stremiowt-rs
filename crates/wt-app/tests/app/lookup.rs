//! Short codes in a lookup on this computer, and links.

#[path = "../../../wt-invite/tests/stand_in/mod.rs"]
mod stand_in;

use std::time::Duration;

use stand_in::StandIn;
use tokio::time::{sleep, timeout};
use wt_app::Settings;
use wt_invite::lookup::{RoomCode, look_up};
use wt_invite::{Invite, InviteError};

use crate::{Person, Setup, invite_to};

impl Person {
    async fn with(lookup: &StandIn, name: &str, first: &str) -> Person {
        let address = lookup.address.clone();
        Person::start_with(name, first, |setup| setup.options.lookup = address).await
    }

    /// Hosts, and gives the short code once it leads here.
    async fn short_code(&self) -> String {
        let panel = self
            .stremio
            .panel("a short code", |panel| {
                panel.contains("code") && panel.str("code") != panel.str("longCode")
            })
            .await;
        let code = panel.str("code").unwrap().to_owned();
        let link = format!("stremiowt-rs://join/{code}");
        assert_eq!(panel.str("link"), Some(link.as_str()));
        assert!(!panel.contains("codeNote"), "{panel:?}");
        self.terminal_says(&format!("Invite code: {code}")).await;
        self.terminal_says(&link).await;
        code
    }

    async fn is_asked(&self, invite: &str) {
        let panel = self
            .stremio
            .panel("the question", |panel| {
                panel.flag("asks") && panel.str("invite") == Some(invite)
            })
            .await;
        assert!(panel.flag("open"), "the panel opens for it");
    }
}

fn without_short_codes(setup: &mut Setup) {
    let file = setup.options.data_dir.join("settings.json");
    std::fs::write(&file, r#"{"shortCodes":false}"#).unwrap();
    setup.options.settings = Settings::load(&file);
}

#[tokio::test]
async fn a_short_code_leads_to_the_room_until_it_closes() {
    let lookup = StandIn::start().await;
    let ana = Person::with(&lookup, "Ana", "host").await;
    let code = ana.short_code().await;
    let status = ana.types("status --json").await.unwrap();
    assert!(status[0].contains(&format!(r#""shortCode":"{code}""#)));

    let typed = code.to_lowercase().replace('-', " ");
    let bea = Person::with(&lookup, "Bea", &format!("join {typed}")).await;
    bea.is_with(2).await;
    let cleo = Person::with(&lookup, "Cleo", "").await;
    cleo.is_at_the_start().await;
    cleo.clicks(&format!(
        r#""action":"join","name":"Cleo","code":"here: stremiowt-rs://join/{code}""#
    ));
    cleo.is_with(3).await;

    // What it takes to come back is the code, which leads to the newest invite.
    bea.types("leave").await.unwrap();
    bea.is_at_the_start().await;

    ana.types("leave").await.unwrap();
    ana.is_at_the_start().await;
    let refused = bea.types(&format!("join {code}")).await.unwrap_err();
    assert!(
        refused.starts_with(&format!("No room matches the code {code}.")),
        "{refused}"
    );

    ana.types("host").await.unwrap();
    let next = ana.short_code().await;
    assert_ne!(next, code);
    let records = lookup.state().records.clone();
    // The lookup takes longer than leaving does.
    lookup.state().is_silent = true;
    ana.types("leave").await.unwrap();
    sleep(Duration::from_millis(1500)).await;
    lookup.state().is_silent = false;
    let is_written = async {
        while lookup.state().records == records {
            sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(Duration::from_secs(5), is_written).await.unwrap();
    // Outside the time limit: on a busy computer the keys of a code take seconds.
    let next = RoomCode::read(&next).unwrap();
    let found = look_up(&lookup.address, &next).await;
    assert!(matches!(found, Err(InviteError::Unknown)), "{found:?}");
}

#[tokio::test]
async fn no_short_code_but_a_room() {
    let lookup = StandIn::start().await;
    lookup.state().fails = Some(503);
    let ana = Person::with(&lookup, "Ana", "host").await;
    let panel = ana
        .stremio
        .panel("a plain word about it", |panel| {
            panel.flag("connected") && panel.contains("codeNote")
        })
        .await;
    let long = ana.invite().await;
    assert_eq!(panel.str("code"), Some(long.as_str()));
    assert_eq!(panel.str("longCode"), Some(long.as_str()));
    let link = format!("stremiowt-rs://join/{long}");
    assert_eq!(panel.str("link"), Some(link.as_str()));

    let bea = Person::with(&lookup, "Bea", "").await;
    bea.is_at_the_start().await;
    let refused = bea.types("join K7MQ2-X9F01").await.unwrap_err();
    assert!(
        refused.starts_with("Can't check this code right now."),
        "{refused}"
    );
    // The link with the long code needs no lookup.
    bea.types(&format!("join {link}")).await.unwrap();
    ana.is_with(2).await;

    // It does not even say no.
    lookup.state().is_silent = true;
    for person in [&ana, &bea] {
        let left = timeout(Duration::from_secs(5), person.types("leave")).await;
        left.expect("the lookup keeps nobody here").unwrap();
    }
    let ana = Person::with(&lookup, "Ana", "host").await;
    ana.is_with(1).await;
    bea.clicks(r#""action":"join","name":"Bea","code":"K7MQ2-X9F01""#);
    bea.stremio
        .panel("busy", |panel| panel.str("mode") == Some("busy"))
        .await;
    bea.types("leave").await.unwrap();
    bea.is_at_the_start().await;
}

#[tokio::test]
async fn nothing_is_asked_if_the_settings_say_so() {
    let lookup = StandIn::start().await;
    let address = lookup.address.clone();
    let ana = Person::start_with("Ana", "host", |setup| {
        without_short_codes(setup);
        setup.options.lookup = address.clone();
    })
    .await;
    let panel = ana.is_with(1).await;
    assert!(!panel.contains("codeNote") && !panel.contains("shortCodes"));
    assert_eq!(panel.str("code"), panel.str("longCode"));

    let bea = Person::start_with("Bea", "", |setup| {
        without_short_codes(setup);
        setup.options.lookup = address;
    })
    .await;
    bea.is_at_the_start().await;
    let refused = bea.types("join K7MQ2-X9F01").await.unwrap_err();
    assert!(
        refused.starts_with("Short codes don't work here"),
        "{refused}"
    );
    bea.types(&format!("join {}", ana.invite().await))
        .await
        .unwrap();
    ana.is_with(2).await;
    for person in [ana, bea] {
        person.types("quit").await.unwrap();
        person.ends().await.unwrap();
    }
    assert!(lookup.state().asked.is_empty());
}

#[tokio::test]
async fn a_link_asks_first() {
    let lookup = StandIn::start().await;
    let ana = Person::with(&lookup, "Ana", "host").await;
    let code = ana.short_code().await;
    let asked = lookup.state().asked.len();

    // It starts the program too.
    let bea = Person::with(&lookup, "Bea", &format!("stremiowt-rs://join/{code}")).await;
    bea.is_asked(&code).await;
    let told = bea
        .desktop
        .until("a word on the desktop", |shown| {
            !shown.notifications.is_empty()
        })
        .await;
    assert!(told.notifications[0].contains("answer in the Watch Together panel"));
    bea.clicks(r#""action":"dismiss""#);
    let start = bea
        .stremio
        .panel("no question", |panel| !panel.flag("asks"))
        .await;
    assert_eq!(start.str("invite"), Some(""));
    assert!(!start.flag("open"));

    // The next one opens the panel again.
    let long = ana.invite().await;
    bea.types(&format!("STREMIOWT-RS://join/{long}/?name=Zoe"))
        .await
        .unwrap();
    bea.is_asked(&long).await;
    // A page that opens another one just before the yes gets nothing.
    let refused = bea.types("stremiowt-rs://join/K7MQ2-X9F01").await;
    assert!(
        refused
            .unwrap_err()
            .contains("answer in the Watch Together panel")
    );
    bea.is_asked(&long).await;
    // Whoever clicks twice is not told off.
    let again = format!("stremiowt-rs://join/{long}");
    bea.types(&again).await.unwrap();
    assert_eq!(lookup.state().asked.len(), asked, "nobody has said yes");
    ana.is_with(1).await;

    bea.clicks(&format!(r#""action":"join","name":"Bea","code":"{long}""#));
    bea.is_with(2).await;
    let refused = bea.types("stremiowt-rs://join/K7MQ2-X9F01").await;
    assert_eq!(
        refused.unwrap_err(),
        "You are already in a room: leave it first."
    );
    bea.is_with(2).await;
}

#[tokio::test]
async fn a_link_that_leads_nowhere() {
    let bea = Person::start("Bea", "").await;
    bea.is_at_the_start().await;
    // Only what an invite may contain, and no other thing our program can do.
    let elsewhere = Invite {
        server: Some("https://example.com".to_owned()),
        room: "A1B2C3".to_owned(),
        direct: None,
    };
    let long = invite_to(1);
    for link in [
        "stremiowt-rs:".to_owned(),
        "stremiowt-rs://join/".to_owned(),
        "stremiowt-rs://join/hello".to_owned(),
        "stremiowt-rs://quit".to_owned(),
        format!("stremiowt-rs://join/{}", elsewhere.code()),
        format!("stremiowt-rs://host/{long}"),
    ] {
        let refused = bea.types(&link).await;
        assert_eq!(
            refused.unwrap_err(),
            "This link does not lead to a room.",
            "{link}"
        );
    }
    assert!(!bea.is_at_the_start().await.flag("asks"));
}
