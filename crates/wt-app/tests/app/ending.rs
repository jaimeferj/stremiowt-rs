//! The program ends, whatever it is doing.

use wt_app::view::StremioIs;

use crate::fake::FakeStremio;
use crate::rooms::{Slowly, opening};
use crate::{Person, invite_to, two};

/// Quits, and is answered after everything is over.
async fn quits(person: Person) -> FakeStremio {
    let stremio = person.stremio.clone();
    person.types("quit").await.unwrap();
    assert!(stremio.now().released, "Stremio still has our page");
    assert_eq!(person.ends().await, Ok(()));
    stremio
}

#[tokio::test]
async fn while_it_asks_about_an_open_stremio() {
    let ana = Person::start_with("Ana", "host", |setup| {
        setup.stremio.change(|now| now.open = true);
    })
    .await;
    let desktop = ana.desktop.clone();
    desktop
        .until("the question", |shown| shown.question.is_some())
        .await;
    let stremio = quits(ana).await;
    assert!(stremio.now().open && stremio.now().quits == 0);
    assert!(desktop.shown().question.is_none());
}

#[tokio::test]
async fn while_stremio_starts() {
    let ana = Person::start_with("Ana", "", |setup| {
        setup.stremio.change(|now| now.by_itself = false);
    })
    .await;
    ana.stremio.until("started", |now| now.open).await;
    quits(ana).await;
}

#[tokio::test]
async fn without_a_room() {
    let ana = Person::start("Ana", "").await;
    ana.is_at_the_start().await;
    assert!(quits(ana).await.now().open, "Stremio stays open");
}

#[tokio::test]
async fn while_a_room_opens() {
    let slowly = Slowly::default();
    let ana = opening(&slowly).await;
    quits(ana).await;
    assert!(slowly.was_given_up());
}

#[tokio::test]
async fn while_somebody_waits_for_a_room() {
    let bea = Person::start_with("Bea", "", |setup| {
        setup.options.patience = std::time::Duration::from_secs(60);
    })
    .await;
    let join = format!("join {}", invite_to(1));
    let (joined, stremio) = tokio::join!(bea.types(&join), async {
        bea.view("a room", |view| view.room().is_some()).await;
        bea.types("quit").await.unwrap();
        bea.stremio.clone()
    });
    assert!(joined.is_err());
    assert!(stremio.now().released);
    assert_eq!(bea.ends().await, Ok(()));
}

#[tokio::test]
async fn as_the_host_and_as_a_guest() {
    let slowly = Slowly::default();
    slowly.go();
    let ana = opening(&slowly).await;
    let bea = Person::start("Bea", &format!("join {}", ana.invite().await)).await;
    ana.is_with(2).await;
    bea.is_with(2).await;
    quits(bea).await;
    quits(ana).await;
    slowly.all_closed().await;
}

#[tokio::test]
async fn in_a_room_while_stremio_is_closed() {
    let (ana, _bea) = two().await;
    ana.stremio.close();
    ana.view("closed", |view| view.stremio == StremioIs::Closed)
        .await;
    let desktop = ana.desktop.clone();
    desktop
        .until("the offer", |shown| shown.question.is_some())
        .await;
    quits(ana).await;
    assert!(desktop.shown().question.is_none());
}
