//! "Host controls": three ways to switch them, and they always agree.

use wt_app::Command;
use wt_protocol::json;

use crate::{Person, two};

/// Everywhere the host can look, and what the guest's page and panel were told.
async fn all_say(on: bool, host: &Person, guest: &Person) {
    let what = format!("host controls {}", if on { "on" } else { "off" });
    host.stremio.panel(&what, |p| p.flag("admin") == on).await;
    // The tray is drawn from it.
    host.view(&what, |view| view.room().unwrap().state.admin == on)
        .await;
    let status = host.types("status --json").await.unwrap();
    let status = json::parse_msg(&status[0]).unwrap().unwrap();
    assert!(status.contains("controls") && status.flag("controls") == on);

    let now = guest
        .stremio
        .until(&what, |now| {
            let last = now.told.iter().rev().find(|m| m.kind() == Some("admin"));
            let panel = now.panel.as_ref();
            panel.is_some_and(|p| p.flag("admin") == on)
                && last.map_or(!on, |last| last.flag("on") == on)
        })
        .await;
    assert!(!now.panel.unwrap().flag("host"));
}

#[tokio::test]
async fn off_at_first_and_switched_in_three_places() {
    let (ana, bea) = two().await;
    all_say(false, &ana, &bea).await;
    let told = |person: &Person| {
        let now = person.stremio.now();
        now.told.iter().any(|m| m.kind() == Some("admin"))
    };
    assert!(!told(&ana) && !told(&bea), "nothing switched them yet");

    for on in [true, false] {
        ana.clicks(&format!(r#""action":"admin","on":{on}"#));
        all_say(on, &ana, &bea).await;

        ana.remote.tell(Command::Controls(!on));
        all_say(!on, &ana, &bea).await;

        let line = if on { "controls on" } else { "controls off" };
        assert_eq!(ana.types(line).await.unwrap().len(), 1);
        all_say(on, &ana, &bea).await;
    }
}

#[tokio::test]
async fn they_hold_guests_back_only_while_on() {
    let (ana, bea) = two().await;
    let opens = |id: &str| format!(r##"{{"type":"open","path":"#/detail/movie/{id}/{id}"}}"##);
    let heard = |id: &'static str| {
        ana.stremio
            .until(id, move |now| now.was_told("open", "path", id))
    };

    bea.stremio.says(&opens("tt01"));
    heard("tt01").await;

    ana.types("controls on").await.unwrap();
    all_say(true, &ana, &bea).await;
    bea.stremio.says(&opens("tt02"));
    bea.stremio
        .says(r#"{"type":"chat","text":"it does not work"}"#);
    ana.stremio
        .until("the chat", |now| now.was_told("chat", "text", "not work"))
        .await;
    assert!(!ana.stremio.now().was_told("open", "path", "tt02"));

    ana.types("controls off").await.unwrap();
    all_say(false, &ana, &bea).await;
    bea.stremio.says(&opens("tt03"));
    heard("tt03").await;
}

#[tokio::test]
async fn every_room_starts_with_them_off() {
    let ana = Person::start("Ana", "host").await;
    ana.is_with(1).await;
    ana.types("controls on").await.unwrap();
    ana.stremio.panel("on", |panel| panel.flag("admin")).await;
    ana.types("leave").await.unwrap();
    ana.is_at_the_start().await;
    ana.types("host").await.unwrap();
    assert!(!ana.is_with(1).await.flag("admin"));
}

#[tokio::test]
async fn only_the_host_has_them() {
    let (ana, bea) = two().await;
    let refused = bea.types("controls on").await.unwrap_err();
    assert_eq!(refused, "Only the host can change this.");
    bea.clicks(r#""action":"admin","on":true"#);
    bea.remote.tell(Command::Controls(true));
    // Answered after those two.
    bea.types("status").await.unwrap();
    all_say(false, &ana, &bea).await;

    bea.types("leave").await.unwrap();
    let refused = bea.types("controls on").await.unwrap_err();
    assert_eq!(refused, "No room at the moment.");
}

#[tokio::test]
async fn the_host_chooses_whom_to_wait_for() {
    let (ana, bea) = two().await;
    let wait = |on| Command::WaitFor {
        who: "Bea".to_owned(),
        on,
    };
    let not_waited = |person: &Person| {
        let view = person.remote.view.borrow().clone();
        view.room().unwrap().state.not_waited.clone()
    };
    // What a menu that is out of date asks for changes nothing.
    ana.remote.tell(wait(true));
    ana.types("status").await.unwrap();
    assert!(not_waited(&ana).is_empty());

    ana.clicks(r#""action":"wait-for","who":"Bea","on":false"#);
    ana.view("Bea is not waited for", |_| not_waited(&ana) == ["Bea"])
        .await;
    ana.remote.tell(wait(true));
    ana.view("Bea is waited for", |_| not_waited(&ana).is_empty())
        .await;

    bea.remote.tell(Command::WaitFor {
        who: "Ana".to_owned(),
        on: false,
    });
    bea.types("status").await.unwrap();
    assert!(not_waited(&bea).is_empty());
}
