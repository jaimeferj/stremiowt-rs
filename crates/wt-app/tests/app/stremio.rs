//! Stremio starts, closes, and loads its page again.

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
    assert_eq!((now.starts, now.quits, now.panel_opened), (1, 0, 1));
    let printed = ana.types("").await.unwrap();
    assert_eq!(printed, ["Stremio is already open, with Watch Together."]);
}

#[tokio::test]
async fn an_open_one_is_only_restarted_after_a_yes() {
    // In the terminal.
    let ana = Person::start_with("Ana", "", |setup| {
        setup.stremio.change(|now| now.open = true);
        setup.says_yes = Some(true);
    })
    .await;
    ana.is_at_the_start().await;
    ana.terminal_says("Restart it now?").await;
    let now = ana.stremio.now();
    assert_eq!((now.starts, now.quits), (1, 1));
    assert!(ana.desktop.shown().notifications.is_empty());

    let ana = Person::start_with("Ana", "host", |setup| {
        setup.stremio.change(|now| now.open = true);
        setup.says_yes = Some(false);
    })
    .await;
    let stremio = ana.stremio.clone();
    assert_eq!(ana.ends().await.unwrap_err(), "Stremio was not restarted.");
    let now = stremio.now();
    assert!(now.open && now.starts == 0 && now.quits == 0);

    // On the desktop, when nobody sits at a terminal.
    for (answer, yes) in [
        (Answer::Button(0), true),
        (Answer::Button(1), false),
        (Answer::Dismissed, false),
    ] {
        let ana = Person::start_with("Ana", "", |setup| {
            setup.stremio.change(|now| now.open = true);
        })
        .await;
        let shown = ana
            .desktop
            .until("the question", |shown| shown.question.is_some())
            .await;
        let (_, buttons) = shown.question.unwrap();
        assert_eq!(buttons, ["Restart Stremio", "Cancel"]);
        assert_eq!(ana.stremio.now().quits, 0);
        ana.desktop.answer(answer).await;
        if yes {
            ana.is_at_the_start().await;
        } else {
            let stremio = ana.stremio.clone();
            assert!(ana.ends().await.is_err());
            assert!(stremio.now().open);
        }
    }

    // Nowhere.
    let ana = Person::start_with("Ana", "", |setup| {
        setup.stremio.change(|now| now.open = true);
        setup.desktop.has_notifications = false;
    })
    .await;
    assert_eq!(
        ana.ends().await.unwrap_err(),
        "Stremio is already open: close it, then try again."
    );
}

#[tokio::test]
async fn a_room_asked_for_before_it_is_there() {
    let ana = Person::start("Ana", "host").await;
    let invite = ana.invite().await;
    let bea = Person::start_with("Bea", "", |setup| {
        setup.stremio.change(|now| now.open = true);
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

    let (joined, ()) = tokio::join!(bea.types(&join), bea.desktop.answer(Answer::Button(0)));
    joined.unwrap();
    bea.is_with(2).await;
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
