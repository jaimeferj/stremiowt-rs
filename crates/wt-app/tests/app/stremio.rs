//! Stremio starts, closes, and loads its page again.

use std::time::Duration;

use tokio::time::sleep;
use wt_app::view::StremioIs;
use wt_app::{Answer, Problem};

use crate::{Person, two};

#[tokio::test]
async fn it_is_started_and_the_panel_opens_once() {
    let ana = Person::start("Ana", "").await;
    ana.is_at_the_start().await;
    ana.stremio.load_again();
    ana.is_at_the_start().await;
    ana.types("status").await.unwrap();
    let now = ana.stremio.now();
    assert_eq!((now.starts, now.panel_opened), (1, 1));
    let printed = ana.types("").await.unwrap();
    assert_eq!(printed, ["Stremio is already open, with Watch Together."]);
}

#[tokio::test]
async fn a_room_asked_for_before_it_is_there() {
    let ana = Person::start("Ana", "host").await;
    let invite = ana.invite().await;
    let bea = Person::start_with("Bea", "", |setup| {
        setup.stremio.change(|now| now.slow = true);
    })
    .await;
    let status = bea.types("status").await.unwrap();
    assert_eq!(status[0], "No room at the moment.");
    let join = format!("join {invite}");
    let (first, ()) = tokio::join!(bea.types(&join), async {
        // It is behind the first one.
        let second = bea.types("host").await.unwrap_err();
        assert_eq!(second, "A room is already being opened.");
        assert_eq!(
            bea.types("leave").await.unwrap(),
            ["Opening the room was cancelled."]
        );
    });
    assert_eq!(first.unwrap_err(), "Opening the room was cancelled.");

    let (joined, ()) = tokio::join!(bea.types(&join), async {
        // Behind the other one, so the room is asked for by then.
        assert!(bea.types("host").await.is_err());
        bea.stremio.change(|now| now.slow = false);
    });
    joined.unwrap();
    bea.is_with(2).await;
}

const STILL_OPEN: &str =
    "The Stremio from last time is still open. This goes on by itself once it is closed.";

async fn with_the_old_one(name: &str, first: &str) -> Person {
    let person = Person::start_with(name, first, |setup| {
        setup.stremio.change(|now| now.old = true);
    })
    .await;
    person
        .view("the old one", |view| view.stremio == StremioIs::Waiting)
        .await;
    person
        .desktop
        .until("the notice", |shown| shown.notifications == [STILL_OPEN])
        .await;
    person
}

#[tokio::test]
async fn ours_from_last_time_is_waited_for() {
    let ana = Person::start("Ana", "host").await;
    let bea = with_the_old_one("Bea", &format!("join {}", ana.invite().await)).await;
    assert_eq!(bea.types("").await.unwrap(), [STILL_OPEN]);
    let status = bea.types("status").await.unwrap();
    assert_eq!(status, ["No room at the moment.", STILL_OPEN]);
    // The invite is still in front.
    let second = bea.types("host").await.unwrap_err();
    assert_eq!(second, "A room is already being opened.");
    // It has looked again meanwhile, and says it once.
    sleep(Duration::from_millis(1500)).await;
    assert_eq!(bea.stremio.now().starts, 0);
    let said = bea.terminal.borrow().clone();
    assert_eq!(said.iter().filter(|line| *line == STILL_OPEN).count(), 1);
    assert_eq!(bea.desktop.shown().notifications.len(), 1);

    bea.stremio.change(|now| now.old = false);
    bea.is_with(2).await;
    assert_eq!(bea.stremio.now().starts, 1);

    // Later it is our own that was closed, whatever is still ending of it.
    bea.stremio.close();
    bea.view("closed", |view| view.stremio == StremioIs::Closed)
        .await;
    bea.stremio.change(|now| now.old = true);
    bea.types("").await.unwrap();
    bea.is_with(2).await;
    assert_eq!(bea.stremio.now().starts, 2);
}

#[tokio::test]
async fn an_invite_given_while_waiting_for_it() {
    let ana = Person::start("Ana", "host").await;
    let bea = with_the_old_one("Bea", "").await;
    let join = format!("join {}", ana.invite().await);
    let (joined, ()) = tokio::join!(bea.types(&join), async {
        // Behind the other one, so the room is asked for by then.
        assert!(bea.types("host").await.is_err());
        assert_eq!(bea.stremio.now().starts, 0);
        bea.stremio.change(|now| now.old = false);
    });
    let said = joined.unwrap();
    assert_eq!(said[0], STILL_OPEN);
    assert_eq!(said[1], "Starting Stremio in Watch Together mode…");
    bea.is_with(2).await;
}

/// Else a Stremio would open by itself later, for nobody.
#[tokio::test]
async fn giving_up_while_waiting_for_it() {
    let bea = with_the_old_one("Bea", "").await;
    let nothing = bea.types("leave").await.unwrap_err();
    assert_eq!(nothing, "No room at the moment.");
    let (host, ()) = tokio::join!(bea.types("host"), async {
        assert!(bea.types("host").await.is_err());
        let given_up = ["Opening the room was cancelled."];
        assert_eq!(bea.types("leave").await.unwrap(), given_up);
    });
    assert_eq!(host.unwrap_err(), "Opening the room was cancelled.");
    let stremio = bea.stremio.clone();
    assert_eq!(bea.ends().await, Ok(()));
    stremio.change(|now| now.old = false);
    assert_eq!(stremio.now().starts, 0);
}

#[tokio::test]
async fn quitting_while_waiting_for_it() {
    let bea = with_the_old_one("Bea", "host").await;
    let stremio = bea.stremio.clone();
    bea.types("quit").await.unwrap();
    assert_eq!(bea.ends().await, Ok(()));
    assert_eq!(stremio.now().starts, 0);
}

#[tokio::test]
async fn nobody_can_tell_whether_it_is_open() {
    let ana = Person::start_with("Ana", "", |setup| {
        setup.stremio.change(|now| now.unclear = true);
    })
    .await;
    ana.is_at_the_start().await;
    assert_eq!(ana.desktop.shown().notifications, [""; 0]);
}

#[tokio::test]
async fn next_to_another_one() {
    let notice = "Another Stremio is already open.";
    let ana = Person::start_with("Ana", "host", |setup| {
        setup.stremio.change(|now| now.another = true);
    })
    .await;
    ana.desktop
        .until("the notice", |shown| {
            shown.notifications.iter().any(|n| n.starts_with(notice))
        })
        .await;
    ana.invite().await;
    // Only at the start of the program.
    ana.stremio.close();
    ana.view("closed", |view| view.stremio == StremioIs::Closed)
        .await;
    ana.types("").await.unwrap();
    ana.stremio.until("open again", |now| now.starts == 2).await;
    let times = |lines: &[String]| lines.iter().filter(|l| l.starts_with(notice)).count();
    assert_eq!(times(&ana.terminal.borrow()), 1);
    assert_eq!(times(&ana.desktop.shown().notifications), 1);
}

#[tokio::test]
async fn it_does_not_start() {
    let ana = Person::start_with("Ana", "host", |setup| {
        let problem = Problem("Stremio ne répond pas.");
        setup.stremio.change(|now| now.problem = Some(problem));
    })
    .await;
    let desktop = ana.desktop.clone();
    assert_eq!(ana.ends().await.unwrap_err(), "Stremio is not responding.");
    assert!(desktop.shown().question.is_none());

    // It ends before its page is there.
    let ana = Person::start_with("Ana", "", |setup| {
        setup.stremio.change(|now| now.by_itself = false);
    })
    .await;
    ana.stremio.until("started", |now| now.open).await;
    ana.stremio.close();
    assert_eq!(ana.ends().await.unwrap_err(), "Stremio is not responding.");
}

#[tokio::test]
async fn it_is_closed_without_a_room() {
    let ana = Person::start("Ana", "").await;
    ana.is_at_the_start().await;
    ana.stremio.close();
    let desktop = ana.desktop.clone();
    assert_eq!(ana.ends().await, Ok(()));
    assert!(desktop.shown().question.is_none());
}

#[tokio::test]
async fn it_is_closed_in_a_room() {
    let (ana, bea) = two().await;
    ana.types("controls on").await.unwrap();
    ana.stremio.close();
    let shown = ana
        .desktop
        .until("the offer", |shown| shown.question.is_some())
        .await;
    let (text, buttons) = shown.question.unwrap();
    assert!(text.contains("The room stays open"), "{text}");
    assert_eq!(buttons, ["Restart Stremio"]);
    let view = ana
        .view("Stremio closed", |view| {
            view.stremio == StremioIs::Closed && view.room().unwrap().state.stremio_down
        })
        .await;
    assert_eq!(view.room().unwrap().state.members.len(), 2);
    let status = ana.types("status").await.unwrap();
    assert!(status[0].ends_with("· Stremio closed"), "{status:?}");

    ana.desktop.answer(Answer::Button(0)).await;
    let panel = ana.is_with(2).await;
    assert!(panel.flag("host") && panel.flag("admin") && !panel.flag("open"));
    assert!(ana.desktop.shown().question.is_none());
    bea.stremio
        .says(r#"{"type":"chat","text":"are you back?"}"#);
    ana.stremio
        .until("the chat", |now| now.was_told("chat", "text", "back"))
        .await;

    // Again, and now from the tray or a terminal.
    ana.stremio.close();
    ana.desktop
        .until("the offer", |shown| shown.question.is_some())
        .await;
    ana.types("").await.unwrap();
    ana.is_with(2).await;
    ana.desktop
        .until("no offer", |shown| shown.question.is_none())
        .await;
    assert_eq!(ana.stremio.now().starts, 3);
}

#[tokio::test]
async fn it_cannot_be_opened_again() {
    let (ana, _bea) = two().await;
    ana.stremio.close();
    let problem = Problem("Stremio ne répond pas.");
    ana.stremio.change(|now| now.problem = Some(problem));
    ana.view("closed", |view| view.stremio == StremioIs::Closed)
        .await;
    assert_eq!(
        ana.types("").await.unwrap_err(),
        "Stremio is not responding."
    );
    // The room does not depend on it.
    assert!(ana.types("status").await.unwrap()[0].contains("Stremio closed"));
    ana.stremio.change(|now| now.problem = None);
    ana.types("").await.unwrap();
    ana.is_with(2).await;
}

#[tokio::test]
async fn leaving_the_room_without_it_ends_the_program() {
    let (ana, _bea) = two().await;
    ana.stremio.close();
    ana.view("closed", |view| view.stremio == StremioIs::Closed)
        .await;
    assert_eq!(ana.types("leave").await.unwrap(), ["You left the room."]);
    assert_eq!(ana.ends().await, Ok(()));
}

#[tokio::test]
async fn its_page_is_loaded_again_in_a_room() {
    let (ana, bea) = two().await;
    ana.types("controls on").await.unwrap();
    bea.stremio.panel("on", |panel| panel.flag("admin")).await;
    for person in [&ana, &bea] {
        person.stremio.load_again();
        let panel = person.is_with(2).await;
        assert!(panel.flag("admin") && !panel.flag("open"));
    }
    ana.stremio.says(r#"{"type":"chat","text":"still here"}"#);
    bea.stremio
        .until("the chat", |now| now.was_told("chat", "text", "still here"))
        .await;
}
