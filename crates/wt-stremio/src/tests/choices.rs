//! The lists in the panel's part for the call, in the page of `page.mjs`. The program's part is played here.

use wt_ports::PageEvent;

use super::page::Room;

/// Somebody came.
const LATER: &str = "[{name: 'Bea', lost: false, talks: false, camera: false}]";

async fn in_call(room: &mut Room, people: &str, fps: u32) {
    let quality = format!(
        "{{upload: 256, download: 256, height: 240, fps: {fps}, bitrate: 0, hevc: false, adaptive: true, receive: true, \
         budgets: [128, 256], heights: [0, 144, 240], frameRates: [10, 15, 30], videoRates: [0, 48, 75]}}"
    );
    room.panel(&format!(
        "call: {{joined: 'yes', mic: true, camera: false, preview: true, people: {people}, \
         microphones: ['Default', 'Desk Mic'], selectedMic: 0, quality: {quality}}}"
    ))
    .await;
}

/// The text of the button for this list, then of each choice.
async fn list(room: &mut Room, key: &str) -> String {
    let at = |key: String| format!("document.body.querySelector('[data-key=\"{key}\"]')?.text");
    let choices = at(format!("{key}-' + i + '"));
    let js = format!(
        "[{}, ...[0, 1, 2].map(i => {choices})].filter(Boolean).join(', ')",
        at(key.to_owned())
    );
    room.look(&js).await
}

async fn press(room: &mut Room, key: &str) {
    let js = format!("document.body.querySelector('[data-key=\"{key}\"]').onclick(); 0");
    room.look(&js).await;
}

async fn told(room: &mut Room, action: &str, key: &str) -> String {
    loop {
        if let PageEvent::Message(msg) = room.next_event().await
            && msg.str("action") == Some(action)
        {
            return format!("{:?}", msg.get(key).unwrap());
        }
    }
}

/// The panel is drawn again whenever somebody comes or goes.
#[tokio::test]
async fn a_list_stays_open_until_something_is_chosen() {
    let mut room = Room::new().await;
    in_call(&mut room, "[]", 15).await;
    room.look("document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0")
        .await;
    assert_eq!(list(&mut room, "call-fps").await, r#""15 fps ▾""#);

    press(&mut room, "call-fps").await;
    let open = r#""15 fps ▴, 10 fps, ✓ 15 fps, 30 fps""#;
    assert_eq!(list(&mut room, "call-fps").await, open);
    in_call(&mut room, LATER, 15).await;
    assert!(room.shows("wt-panel", "Bea").await);
    assert_eq!(list(&mut room, "call-fps").await, open);

    press(&mut room, "call-fps-2").await;
    assert_eq!(told(&mut room, "camera-quality", "value").await, "Int(30)");
    in_call(&mut room, LATER, 30).await;
    assert_eq!(list(&mut room, "call-fps").await, r#""30 fps ▾""#);

    // One at a time. The words are for the 0.
    press(&mut room, "call-height").await;
    let sizes = r#""240p ▴, Off, 144p, ✓ 240p""#;
    assert_eq!(list(&mut room, "call-height").await, sizes);
    press(&mut room, "call-mic").await;
    assert_eq!(list(&mut room, "call-height").await, r#""240p ▾""#);
    let mics = r#""Default ▴, ✓ Default, Desk Mic""#;
    assert_eq!(list(&mut room, "call-mic").await, mics);
    press(&mut room, "call-mic-1").await;
    assert_eq!(
        told(&mut room, "use-mic", "name").await,
        r#"Str("Desk Mic")"#
    );
}
