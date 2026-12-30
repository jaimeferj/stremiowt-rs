//! `volume.js` in the page of `page.mjs`: how loud each person in the call is. The program's part is played here.

use wt_ports::PageEvent;

use super::page::Room;

const PANEL: &str = "wt-panel";

/// Somebody in the call.
fn who(n: i64, name: &str, talks: bool, volume: Option<u8>) -> String {
    let volume = volume.map(|volume| format!(", n: {n}, volume: {volume}"));
    let volume = volume.unwrap_or_default();
    format!("{{name: '{name}', lost: false, talks: {talks}, camera: false{volume}}}")
}

impl Room {
    async fn in_call(&mut self, people: &[String]) {
        let people = people.join(", ");
        let switches = "mic: true, camera: false, preview: true";
        let call = format!("{{joined: 'yes', {switches}, people: [{people}]}}");
        self.panel(&format!("call: {call}")).await;
    }

    /// The panel open, with these in the call.
    async fn with_callers(people: &[String]) -> Room {
        let mut room = Room::new().await;
        room.in_call(people).await;
        room.look("document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0")
            .await;
        room.look("globalThis.slider = n => document.body.querySelector(`[data-key=\"call-volume-${n}\"]`); 0")
            .await;
        room
    }

    /// The value of a slider, and what is written beside it.
    async fn volume(&mut self, n: i64) -> String {
        let js = format!("slider({n}).value + ', ' + slider({n}).parent.children.at(-1).text");
        self.look(&js).await
    }

    /// Moves it, and gives what the program is told.
    async fn set(&mut self, n: i64, volume: u8) -> String {
        self.look(&format!(
            "slider({n}).value = '{volume}'; slider({n}).oninput(); 0"
        ))
        .await;
        self.volume_told().await
    }

    /// The next thing the program is told of a volume.
    async fn volume_told(&mut self) -> String {
        loop {
            if let PageEvent::Message(msg) = self.next_event().await
                && msg.str("action") == Some("volume")
            {
                let [n, volume] = ["n", "volume"].map(|key| msg.get(key).unwrap());
                let ended = if msg.flag("ended") { ", ended" } else { "" };
                return format!("{n:?} {volume:?}{ended}");
            }
        }
    }

    /// Whether the slider is the same one as at the last `mark`: it is not if the panel was drawn again.
    async fn is_marked(&mut self, n: i64) -> bool {
        self.look(&format!("!!slider({n})?.marked")).await == "true"
    }

    async fn mark(&mut self, n: i64) {
        self.look(&format!("slider({n}).marked = true; 0")).await;
    }
}

#[tokio::test]
async fn each_has_a_slider() {
    let people = [
        who(1, "Bea", false, Some(100)),
        who(2, "Bea", false, Some(40)),
    ];
    let mut room = Room::with_callers(&people).await;
    assert_eq!(room.volume(1).await, r#""100, 100 %""#);
    assert_eq!(room.volume(2).await, r#""40, 40 %""#);
    assert_eq!(room.look("slider(2).title").await, r#""Volume of Bea""#);

    assert_eq!(room.set(2, 0).await, "Int(2) Int(0)");
    assert_eq!(room.volume(2).await, r#""0, 0 %""#);
    assert_eq!(room.volume(1).await, r#""100, 100 %""#);
}

/// An older `stremiowt-rs-call` cannot change it.
#[tokio::test]
async fn no_slider_without_a_volume() {
    let mut room = Room::with_callers(&[who(1, "Carla", false, None)]).await;
    assert!(room.shows(PANEL, "Carla").await);
    assert_eq!(room.look("slider(1)").await, "null");
    // It starts again as a newer one.
    room.in_call(&[who(1, "Carla", false, Some(100))]).await;
    assert_eq!(room.volume(1).await, r#""100, 100 %""#);
}

/// What the program says of one change may come after the next.
#[tokio::test]
async fn the_slider_stays_where_it_was_put() {
    let mut room = Room::with_callers(&[who(1, "Bea", false, Some(100))]).await;
    room.mark(1).await;
    room.set(1, 50).await;
    room.set(1, 45).await;
    room.in_call(&[who(1, "Bea", true, Some(50))]).await;
    assert_eq!(room.volume(1).await, r#""45, 45 %""#);
    room.in_call(&[who(1, "Bea", true, Some(45))]).await;

    // From the terminal.
    room.in_call(&[who(1, "Bea", false, Some(72))]).await;
    assert_eq!(room.volume(1).await, r#""72, 72 %""#);
    assert!(room.is_marked(1).await, "none of it needs a new panel");

    // The program did not take it, and says so for long enough.
    room.set(1, 10).await;
    room.look("const start = Date.now(); Date.now = () => start + 3000; 0")
        .await;
    room.in_call(&[who(1, "Bea", true, Some(72))]).await;
    assert_eq!(room.volume(1).await, r#""72, 72 %""#);
}

/// Taking the slider off the page would end the drag.
#[tokio::test]
async fn the_panel_waits_for_the_mouse() {
    let bea = || who(1, "Bea", false, Some(100));
    let mut room = Room::with_callers(&[bea()]).await;
    room.mark(1).await;
    room.look("slider(1).onpointerdown({ button: 0 }); 0").await;
    let two = [who(2, "Carla", false, Some(30)), bea()];
    room.in_call(&two).await;
    assert!(room.is_marked(1).await);
    assert!(!room.shows(PANEL, "Carla").await);
    // Carla is first now, but not on the page.
    room.in_call(&[who(2, "Carla", true, Some(30)), bea()])
        .await;
    assert_eq!(room.volume(1).await, r#""100, 100 %""#);

    room.look("tell('pointerup'); 0").await;
    assert!(!room.is_marked(1).await);
    assert!(room.shows(PANEL, "Carla").await);
    assert_eq!(room.volume(1).await, r#""100, 100 %""#);
    assert_eq!(room.volume(2).await, r#""30, 30 %""#);
}

/// The program's log has a line for each change, not for each step of it.
#[tokio::test]
async fn a_change_ends_once() {
    let bea = || who(1, "Bea", false, Some(100));
    let mut room = Room::with_callers(&[bea()]).await;
    room.look("slider(1).onpointerdown({ button: 0 }); 0").await;
    assert_eq!(room.set(1, 60).await, "Int(1) Int(60)");
    assert_eq!(room.set(1, 50).await, "Int(1) Int(50)");
    // Letting go draws the panel again, and `change` comes to a slider that is gone, or not at all.
    room.in_call(&[bea(), who(2, "Carla", false, Some(100))])
        .await;
    room.look("globalThis.old = slider(1); tell('pointerup'); old.onchange(); 0")
        .await;
    assert_eq!(room.volume_told().await, "Int(1) Int(50), ended");

    // The arrow keys. Had the first change ended twice, this would come later.
    assert_eq!(room.set(1, 51).await, "Int(1) Int(51)");
    room.look("slider(1).onchange(); 0").await;
    assert_eq!(room.volume_told().await, "Int(1) Int(51), ended");
}

/// With the arrow keys there is nothing to hold, but the next key must find it too.
#[tokio::test]
async fn a_new_panel_keeps_the_slider_in_use() {
    let mut room = Room::with_callers(&[who(1, "Bea", false, Some(100))]).await;
    // As a browser has it: it is there for every kind of field, and only some allow it.
    room.look(
        "Object.getPrototypeOf(document.body).setSelectionRange = function () { if (this.type === 'range') throw 'InvalidStateError'; }; 0",
    )
    .await;
    room.mark(1).await;
    room.look("slider(1).focus(); 0").await;
    room.in_call(&[
        who(1, "Bea", false, Some(100)),
        who(2, "Carla", false, Some(100)),
    ])
    .await;
    assert!(!room.is_marked(1).await);
    assert_eq!(
        room.look("document.activeElement === slider(1)").await,
        "true"
    );
}
