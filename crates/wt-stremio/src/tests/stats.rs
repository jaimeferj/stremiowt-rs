//! `stats.js` in the page of `page.mjs`: what the call sends and receives. The program's part is played here.

use wt_ports::PageEvent;

use super::page::Room;

const PANEL: &str = "wt-panel";
const REPORT: &str = "{on: true, up: 118, down: null, camera: [
    {width: 430, height: 242, fps: 15, hevc: false, kbps: 71}, {width: 256, height: 144, fps: 15, hevc: true, kbps: null}],
    people: [{name: 'Bea', way: 'direct', camera: true, down: 95, rtt: 23, picture: {width: 320, height: 240, fps: 14, hevc: true}},
        {name: 'Carla', way: 'relay', camera: false, down: 0, rtt: null, picture: null},
        {name: 'Dani', way: null, camera: true, down: null, rtt: null, picture: null}]}";

impl Room {
    /// The panel open, in a call.
    async fn calls(can_measure: bool) -> Room {
        let mut room = Room::new().await;
        room.draws(can_measure, "").await;
        room.look("document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0")
            .await;
        // This clock moves only when it is told to, and a second is a tenth of one.
        room.look("globalThis.now = Date.now(); Date.now = () => now; const every = setInterval; globalThis.setInterval = (what, ms) => every(what, ms / 10); globalThis.advanced = () => document.body.querySelectorAll('.wt-quality').find(part => part.children[0].textContent === 'Advanced'); 0")
            .await;
        room
    }

    /// The panel as the program has it now. Drawn again if `people` are others.
    async fn draws(&mut self, can_measure: bool, people: &str) {
        let numbers = if can_measure { ", numbers: true" } else { "" };
        let switches = "mic: true, camera: true, preview: true";
        let call = format!("{{joined: 'yes', {switches}{numbers}, people: [{people}]}}");
        self.panel(&format!("call: {call}")).await;
    }

    async fn turns(&mut self, open: bool) {
        self.look(&format!(
            "advanced().open = {open}; advanced().ontoggle(); 0"
        ))
        .await;
    }

    async fn reports(&mut self, report: &str) {
        let report = report.replace('\n', "");
        self.look(&format!("__wt.stats.show({report})")).await;
    }

    /// Waits for the page's question.
    async fn asks(&mut self) {
        loop {
            if let PageEvent::Message(msg) = self.next_event().await
                && msg.str("action") == Some("numbers")
            {
                return;
            }
        }
    }

    /// Whether it asks in the time of more than one question.
    async fn is_quiet(&mut self) -> bool {
        let time = std::time::Duration::from_millis(300);
        tokio::time::timeout(time, self.asks()).await.is_err()
    }

    /// Each line with its numbers.
    async fn lines(&mut self) -> Vec<String> {
        let js = "advanced().children[1].children.map(line => line.children.map(part => part.textContent).join(': ')).join('; ')";
        let text = self.look(js).await;
        let text = text.trim_matches('"').replace("\\n", " / ");
        text.split("; ").map(str::to_owned).collect()
    }
}

const NOTHING: [&str; 2] = ["Whole call: ↑ — · ↓ —", "My camera: —"];

#[tokio::test]
async fn shows_what_is_measured() {
    let mut room = Room::calls(true).await;
    assert!(room.shows(PANEL, "Advanced").await);
    assert_eq!(room.lines().await, NOTHING);
    room.turns(true).await;
    room.asks().await;
    room.reports(REPORT).await;
    let all = [
        "Whole call: ↑ 118 kbit/s · ↓ —",
        "My camera: 430×242 · 15 fps · 71 kbit/s · H.264 / 256×144 · 15 fps · — · H.265",
        "Bea: ↓ 95 kbit/s · 23 ms · direct / 320×240 · 14 fps · H.265",
        "Carla: ↓ 0 kbit/s · via relay",
        "Dani: ↓ — / —",
    ];
    assert_eq!(room.lines().await, all);

    // The elements stay, so nothing under the mouse goes away.
    room.look("globalThis.bea = advanced().children[1].children[2]; 0")
        .await;
    room.reports("{on: false, up: 60, down: 50, camera: [], people: [{name: 'Bea', way: 'direct', camera: false, down: 50, rtt: 24, picture: null}]}")
        .await;
    let fewer = [
        "Whole call: ↑ 60 kbit/s · ↓ 50 kbit/s",
        "My camera: Off",
        "Bea: ↓ 50 kbit/s · 24 ms · direct",
    ];
    assert_eq!(room.lines().await, fewer);
    let is_same = "bea === advanced().children[1].children[2]";
    assert_eq!(room.look(is_same).await, "true");

    // A new panel has them too.
    room.draws(
        true,
        "{name: 'Bea', lost: false, talks: false, camera: false}",
    )
    .await;
    assert_eq!(room.look(is_same).await, "false");
    assert_eq!(room.look("advanced().open").await, "true");
    assert_eq!(room.lines().await, fewer);

    // No answer comes any more.
    room.look("now += 3001; 0").await;
    room.asks().await;
    room.asks().await;
    assert_eq!(room.lines().await, NOTHING);
}

#[tokio::test]
async fn asks_only_while_somebody_looks() {
    let mut room = Room::calls(true).await;
    assert!(room.is_quiet().await, "closed");
    room.turns(true).await;
    room.asks().await;
    room.asks().await;
    room.turns(false).await;
    assert!(room.is_quiet().await, "closed again");

    room.turns(true).await;
    room.asks().await;
    let click = "document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0";
    room.look(click).await;
    assert!(room.is_quiet().await, "the panel is closed");
    room.look(click).await;
    room.asks().await;
    room.panel("call: {joined: 'no', hint: '', people: []}")
        .await;
    assert!(room.is_quiet().await, "not in the call");
}

/// An older `stremiowt-rs-call` cannot say it.
#[tokio::test]
async fn nothing_to_open_without_the_numbers() {
    let mut room = Room::calls(false).await;
    assert!(!room.shows(PANEL, "Advanced").await);
    // It starts again as a newer one.
    room.draws(true, "").await;
    assert!(room.shows(PANEL, "Advanced").await);
}
