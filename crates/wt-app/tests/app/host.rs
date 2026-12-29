//! Passing the host to someone else in the room, as the person does it.

use std::time::Duration;

use tokio::time::timeout;
use wt_app::view::StremioIs;
use wt_protocol::Msg;

use crate::{Person, two};

pub fn is_asked(panel: &Msg) -> bool {
    panel.flag("asksMe")
}

/// The panel says that this one is the host, and who else knows it.
pub async fn is_the_host(host: &Person, other: &Person, name: &str) {
    host.stremio
        .panel("the host", |p| {
            p.flag("host") && p.str("hostName") == Some(name)
        })
        .await;
    other
        .stremio
        .panel("a guest", |p| {
            !p.flag("host") && p.str("hostName") == Some(name)
        })
        .await;
}

/// Bea is in Ana's room, and the host.
async fn bea_hosts() -> (Person, Person) {
    let (ana, bea) = two().await;
    ana.clicks(r#""action":"pass-host","to":"Bea""#);
    bea.stremio.panel("the question", is_asked).await;
    bea.clicks(r#""action":"answer-host","yes":true"#);
    is_the_host(&bea, &ana, "Bea").await;
    (ana, bea)
}

#[tokio::test]
async fn there_and_back_again() {
    let (ana, bea) = bea_hosts().await;
    // The room is still Ana's, and so is the invite.
    let panel = ana
        .stremio
        .panel("a word about the room", |p| p.contains("notice"))
        .await;
    assert!(panel.contains("code"));
    assert!(!bea.stremio.now().panel.unwrap().contains("code"));

    let refused = ana.types("controls on").await.unwrap_err();
    assert_eq!(refused, "Only the host can change this.");
    bea.types("controls on").await.unwrap();
    ana.stremio.panel("the switch", |p| p.flag("admin")).await;

    let said = bea.types("pass Ana").await.unwrap();
    assert_eq!(said, ["Waiting for Ana to answer…"]);
    ana.stremio.panel("the question", is_asked).await;
    ana.types("accept").await.unwrap();
    is_the_host(&ana, &bea, "Ana").await;
    let panel = ana.stremio.now().panel.unwrap();
    assert!(panel.flag("admin") && !panel.contains("notice"));
    ana.types("controls off").await.unwrap();
    bea.stremio
        .panel("the switch is off", |p| !p.flag("admin"))
        .await;
}

#[tokio::test]
async fn a_question_can_be_refused_and_taken_back() {
    let (ana, bea) = two().await;
    let nobody_is_asked = |p: &Msg| p.flag("host") && p.str("asked").is_none();
    ana.types("pass Bea").await.unwrap();
    ana.stremio
        .panel("Bea is asked", |p| p.str("asked") == Some("Bea"))
        .await;
    bea.stremio.panel("the question", is_asked).await;
    bea.types("decline").await.unwrap();
    ana.stremio
        .until("the answer", |now| {
            now.was_told("toast", "text", "Bea won't be the host.")
        })
        .await;
    ana.stremio.panel("no question", nobody_is_asked).await;

    ana.types("pass Bea").await.unwrap();
    bea.stremio.panel("the question", is_asked).await;
    ana.types("pass").await.unwrap();
    bea.stremio.panel("no question", |p| !is_asked(p)).await;
    ana.stremio.panel("no question", nobody_is_asked).await;
    let refused = bea.types("accept").await.unwrap_err();
    assert_eq!(refused, "Nobody is asking you to be the host.");
}

/// Without that the room would have no host until the relay notices, after 45 s.
#[tokio::test]
async fn whoever_leaves_gives_it_back_first() {
    for how in ["leave", "quit"] {
        let (ana, bea) = bea_hosts().await;
        bea.types(how).await.unwrap();
        let back = ana
            .stremio
            .panel("the host again", |p| p.flag("host") && p.flag("connected"));
        let back = timeout(Duration::from_secs(5), back).await;
        assert!(back.is_ok(), "{how}");
        assert_eq!(ana.view("open", |_| true).await.stremio, StremioIs::Open);
    }
}

/// The relay is in Ana's program. Bea sees what any guest sees whose host is gone, and does not wait for it when leaving.
#[tokio::test]
async fn the_room_ends_with_whoever_opened_it() {
    let (ana, bea) = bea_hosts().await;
    ana.types("leave").await.unwrap();
    ana.is_at_the_start().await;
    bea.stremio
        .panel("no connection", |p| !p.flag("connected"))
        .await;
    let left = timeout(Duration::from_secs(5), async {
        bea.types("leave").await.unwrap();
        bea.is_at_the_start().await;
    });
    left.await.expect("she waits for a relay that is gone");
}

#[tokio::test]
async fn what_is_refused() {
    let ana = Person::start("Ana", "").await;
    ana.is_at_the_start().await;
    for line in ["pass Bea", "pass", "accept", "decline"] {
        let refused = ana.types(line).await.unwrap_err();
        assert_eq!(refused, "No room at the moment.", "{line}");
    }
    let (ana, bea) = two().await;
    let refused = bea.types("pass Ana").await.unwrap_err();
    assert_eq!(refused, "Only the host can change this.");
    for line in ["pass Carla", "pass Ana"] {
        let refused = ana.types(line).await.unwrap_err();
        assert!(refused.starts_with("To become the host"), "{line}");
    }
    let refused = bea.types("accept").await.unwrap_err();
    assert_eq!(refused, "Nobody is asking you to be the host.");
    // By hand, past the panel.
    bea.clicks(r#""action":"pass-host","to":"Bea""#);
    bea.clicks(r#""action":"answer-host","yes":true"#);
    bea.types("status").await.unwrap();
    assert!(!bea.stremio.now().panel.unwrap().flag("host"));
}
