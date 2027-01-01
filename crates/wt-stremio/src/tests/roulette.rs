//! Where the roulette is in the panel, in the page of `page.mjs`.

use super::page::Room;

const PAGE: &str = "document.getElementById('wt-panel').querySelector('.wt-body').dataset.page";

#[tokio::test]
async fn the_roulette_has_a_page_of_its_own_that_stays_open() {
    let mut room = Room::new().await;
    room.panel("admin: false").await;
    let click = "document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0";
    room.look(click).await;
    assert_eq!(room.look(PAGE).await, "\"home\"");
    let tab = "document.getElementById('wt-panel').querySelector('[data-key=\"tab-roulette\"]').onclick({ stopPropagation() {} }); 0";
    room.look(tab).await;
    assert_eq!(room.look(PAGE).await, "\"roulette\"");
    // What the program tells does not take anybody back.
    room.panel("admin: true").await;
    assert_eq!(room.look(PAGE).await, "\"roulette\"");
}
