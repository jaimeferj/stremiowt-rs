//! `host.js` in the page of `page.mjs`: who the host is, and how that changes hands. The program's part is played here.

use wt_ports::PageEvent;

use super::page::Room;

impl Room {
    /// What the program tells the panel. The names in the room are Ana and "Bea · Work".
    pub(super) async fn panel(&mut self, more: &str) {
        let names = "members: ['Ana  · Stremio 5', 'Bea · Work  · Stremio 5'], names: ['Ana', 'Bea · Work']";
        let state = "{mode: 'room', room: 'ABC123', name: 'Ana', connected: true, host: false,";
        self.look(&format!("window.__wt.panel({state} {names}, {more}}}); 0"))
            .await;
    }

    pub(super) async fn look(&mut self, js: &str) -> String {
        let answer = self.page.run(js).await;
        assert!(!answer.starts_with("\"threw"), "{js}: {answer}");
        answer
    }

    pub(super) async fn shows(&mut self, id: &str, text: &str) -> bool {
        let js = format!("!!document.getElementById('{id}')?.textContent.includes({text:?})");
        self.look(&js).await == "true"
    }

    /// Clicks it, and gives what the program is told.
    async fn clicked(&mut self, text: &str) -> String {
        self.look(&format!("button({text:?}); 0")).await;
        self.panel_asks().await
    }

    /// What the panel asks the program to do.
    async fn panel_asks(&mut self) -> String {
        loop {
            match self.next_event().await {
                PageEvent::Message(msg) if msg.kind() == Some("panel") => {
                    let action = msg.str("action").unwrap().to_owned();
                    if matches!(&*action, "ready" | "ping") {
                        continue;
                    }
                    if let Some(who) = msg.str("who") {
                        return format!("{action} {who} {}", msg.flag("on"));
                    }
                    let to = msg.str("to").map(|to| format!(" to '{to}'"));
                    let key = if action == "admin" { "on" } else { "yes" };
                    let yes = msg.contains(key).then(|| format!(" {}", msg.flag(key)));
                    return action + &to.unwrap_or_default() + &yes.unwrap_or_default();
                }
                _ => {}
            }
        }
    }
}

const PANEL: &str = "wt-panel";
const CARD: &str = "wt-host";

#[tokio::test]
async fn the_host_asks_someone() {
    let mut room = Room::new().await;
    let ana = "host: true, hostName: 'Ana', asksMe: false, canHost: ['Bea · Work']";
    room.panel(&format!("{ana}, asked: null, yes: false")).await;
    room.look("document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0")
        .await;
    assert!(room.shows(PANEL, "The host").await);
    assert!(!room.shows(PANEL, "To become the host").await);
    assert_eq!(room.clicked("Make host").await, "pass-host to 'Bea · Work'");

    room.panel(&format!("{ana}, asked: 'Bea · Work', yes: false"))
        .await;
    assert!(room.shows(PANEL, "Waiting for Bea · Work to answer…").await);
    assert!(!room.shows(PANEL, "Make host").await);
    assert_eq!(room.clicked("Cancel").await, "pass-host to ''");

    room.panel(&format!("{ana}, asked: 'Bea · Work', yes: true"))
        .await;
    assert!(room.shows(PANEL, "Bea · Work said yes").await);
    assert!(!room.shows(CARD, "").await);

    // Someone with the original, or whose name is there twice.
    room.panel("host: true, hostName: 'Ana', asksMe: false, canHost: [], asked: null, yes: false")
        .await;
    assert!(!room.shows(PANEL, "Make host").await);
    assert!(room.shows(PANEL, "To become the host").await);
}

#[tokio::test]
async fn whoever_is_asked_answers() {
    let mut room = Room::new().await;
    let asked = "hostName: 'Bea', canHost: [], asked: null, asksMe: true";
    room.panel(&format!("{asked}, yes: false")).await;
    // Also with the panel closed, over a film.
    assert!(room.shows(CARD, "Bea asks you to be the host.").await);
    assert_eq!(room.clicked("Accept").await, "answer-host true");
    assert_eq!(room.clicked("Decline").await, "answer-host false");

    room.panel(&format!("{asked}, yes: true")).await;
    assert!(room.shows(CARD, "You become the host as soon as").await);
    assert!(!room.shows(CARD, "Accept").await);
    assert_eq!(room.clicked("Cancel").await, "answer-host false");

    room.panel(
        "host: true, hostName: 'Ana', asksMe: false, canHost: ['Bea'], asked: null, yes: false",
    )
    .await;
    assert!(!room.shows(CARD, "").await);
}

/// With an original at the other end nothing of it is there.
#[tokio::test]
async fn nothing_without_a_relay_that_knows_of_it() {
    let mut room = Room::new().await;
    room.panel("host: true, code: 'WT-x'").await;
    room.look("document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0")
        .await;
    assert!(room.shows(PANEL, "Bea").await);
    for text in ["The host", "Make host", "To become the host"] {
        assert!(!room.shows(PANEL, text).await, "{text}");
    }
    assert!(!room.shows(CARD, "").await);
}

/// The switch in the panel. A guest sees how it is, and cannot move it.
#[tokio::test]
async fn only_the_host_can_switch_the_host_controls() {
    let mut room = Room::new().await;
    room.panel("host: true, admin: false").await;
    room.look("document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0")
        .await;
    let switch = "document.getElementById('wt-panel').querySelector('.wt-sw')";
    let shown = format!("[{switch}.checked, {switch}.disabled]");
    for on in [true, false] {
        assert_eq!(room.look(&shown).await, format!("[{},false]", !on));
        room.look(&format!("{switch}.checked = {on}; {switch}.onchange(); 0"))
            .await;
        assert_eq!(room.panel_asks().await, format!("admin {on}"));
        room.panel(&format!("host: true, admin: {on}")).await;
    }
    room.panel("host: false, admin: true").await;
    assert_eq!(room.look(&shown).await, "[true,true]");
}

/// Waiting works with an original relay too. Whoever is not host cannot change it.
#[tokio::test]
async fn only_the_host_can_stop_waiting() {
    let mut room = Room::new().await;
    room.panel("host: true, loading: ['Ana', 'Bea · Work']")
        .await;
    room.look("document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0")
        .await;
    assert!(room.shows(PANEL, "loading…").await);
    assert_eq!(
        room.clicked("Stop waiting").await,
        "wait-for Bea · Work false"
    );
    room.panel("host: true, notWaited: ['Bea · Work']").await;
    assert_eq!(room.clicked("Wait again").await, "wait-for Bea · Work true");
    room.panel("host: false, loading: ['Bea · Work']").await;
    assert!(room.shows(PANEL, "loading…").await);
    assert!(!room.shows(PANEL, "Stop waiting").await);
}

#[tokio::test]
async fn the_hint_survives_progress_and_only_appears_after_half_a_minute() {
    let mut room = Room::new().await;
    room.panel("host: true, loading: ['Bea']").await;
    let wait = "{type:'wait', names:['Bea'], mine:false, progress:{Bea:42}}";
    room.guest_does(wait).await;
    assert!(room.shows("wt-overlay", "Bea 42 %").await);
    assert!(!room.shows("wt-overlay", "stop waiting").await);
    room.look("const start = Date.now(); Date.now = () => start + 31000; 0")
        .await;
    room.guest_does(wait).await;
    assert!(room.shows("wt-overlay", "stop waiting").await);
    assert!(room.shows("wt-overlay", "Bea 42 %").await);
}
