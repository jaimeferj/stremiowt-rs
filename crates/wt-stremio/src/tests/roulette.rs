//! Where the roulette is in the panel, in the page of `page.mjs`.

use super::page::Room;

const PART: &str = "document.getElementById('wt-panel').querySelector('.wt-quality')";

#[tokio::test]
async fn the_roulette_is_at_the_bottom_and_stays_as_it_was_left() {
    let mut room = Room::new().await;
    room.panel("admin: false").await;
    let click = "document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0";
    room.look(click).await;
    let last = "document.getElementById('wt-panel').querySelectorAll('.wt-sec').at(-1).textContent";
    let last = room.look(last).await;
    assert!(last.starts_with("\"Roulette"), "{last}");
    let is_open = format!("{PART}.open");
    assert_eq!(room.look(&is_open).await, "false");

    for (open, scrolls) in [("true", "1"), ("false", "0")] {
        let turn = format!(
            "globalThis.scrolls = 0; globalThis.part = {PART}; part.parent.scrollIntoView = () => scrolls++; part.open = {open}; part.ontoggle(); scrolls"
        );
        assert_eq!(room.look(&turn).await, scrolls);
        room.panel("admin: true").await;
        assert_eq!(room.look(&format!("{PART} !== part")).await, "true");
        assert_eq!(room.look(&is_open).await, open);
        // A browser says it of a new one that is open, too. Nobody opened it now, so nothing may move.
        room.look(&format!("{PART}.ontoggle?.(); 0")).await;
        room.look(click).await;
        room.look(click).await;
        assert_eq!(room.look(&is_open).await, open);
    }
}
