//! The room's line at the top of Stremio, in the page of `page.mjs`: a small tab that a click opens.

use super::page::Room;

const PEOPLE: &str = "2 connected: Ana, Bea";
const TAB: &str = "document.getElementById('wt-overlay').children[0].children[0]";
const SHOWN: &str = "document.getElementById('wt-overlay').style.opacity";

impl Room {
    async fn line(&mut self, connected: bool) {
        self.guest_does(&format!(
            "{{type: 'status', room: 'ABC123', connected: {connected}, members: ['Ana', 'Bea'], me: 'Ana', host: false, admin: true}}"
        ))
        .await;
    }

    async fn tab(&mut self, js: &str) -> String {
        self.look(&format!("(tab => {js})({TAB})")).await
    }
}

#[tokio::test]
async fn a_click_opens_the_line_and_another_one_closes_it() {
    let mut room = Room::new().await;
    room.line(true).await;
    assert_eq!(room.tab("tab.textContent").await, r#""""#);
    assert!(room.tab("tab.title").await.contains(PEOPLE));

    room.tab("tab.onclick()").await;
    assert!(room.shows("wt-overlay", PEOPLE).await);
    assert!(room.shows("wt-overlay", " · host controls").await);
    // It stays open when something changes.
    room.line(false).await;
    assert!(room.shows("wt-overlay", "disconnected").await);

    room.tab("tab.onclick()").await;
    assert_eq!(room.tab("tab.textContent").await, r#""""#);
}

#[tokio::test]
async fn during_a_film_only_a_lost_connection_stays() {
    let mut room = Room::new().await;
    // A second is a hundredth of one.
    room.look(
        "const later = setTimeout; globalThis.setTimeout = (what, ms) => later(what, ms / 100); 0",
    )
    .await;
    room.play_film().await;
    let wait = || tokio::time::sleep(std::time::Duration::from_millis(300));
    room.line(true).await;
    wait().await;
    assert_eq!(room.look(SHOWN).await, r#""0""#);

    // Not while the mouse is on it.
    room.tab("tab.onmouseenter()").await;
    room.look("window.tell('mousemove'); 0").await;
    wait().await;
    assert_eq!(room.look(SHOWN).await, r#""1""#);
    room.tab("tab.onmouseleave()").await;
    wait().await;
    assert_eq!(room.look(SHOWN).await, r#""0""#);

    room.line(false).await;
    wait().await;
    assert_eq!(room.look(SHOWN).await, r#""0.8""#);
}
