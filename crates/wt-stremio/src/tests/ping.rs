//! `ping.js` in the page of `page.mjs`: how far away each person in the room is. The program's part is played here.

use wt_ports::PageEvent;

use super::page::Room;

const TWO: &str = "hostName: 'Ana'";
const CLICK: &str = "document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0";

impl Room {
    /// Whether the page asks in the time of more than one question.
    async fn pings(&mut self) -> bool {
        let asked = async {
            loop {
                if let PageEvent::Message(msg) = self.next_event().await
                    && msg.str("action") == Some("ping")
                {
                    return;
                }
            }
        };
        let time = std::time::Duration::from_millis(500);
        tokio::time::timeout(time, asked).await.is_ok()
    }

    /// The numbers in the list, for those who have one.
    async fn pinged(&mut self) -> String {
        self.look("document.getElementById('wt-panel').querySelectorAll('.wt-member').map(row => row.children.filter(e => e.title === 'Ping').map(e => e.textContent).join()).join('/')")
            .await
    }
}

#[tokio::test]
async fn the_ping_is_next_to_the_name_while_the_panel_is_open() {
    let mut room = Room::new().await;
    // This clock moves only when it is told to, and a second is a tenth of one.
    room.look("globalThis.now = Date.now(); Date.now = () => now; const every = setInterval; globalThis.setInterval = (what, ms) => every(what, ms / 10); 0")
        .await;
    room.panel(TWO).await;
    assert!(!room.pings().await, "closed");
    room.look(CLICK).await;
    assert!(room.pings().await && room.pings().await);
    assert_eq!(room.pinged().await, r#""/""#);
    let answer = "__wt.ping.show({who: 'Bea · Work', ms: 23}); __wt.ping.show({who: 'Ana', ms: 1})";
    room.look(answer).await;
    assert_eq!(room.pinged().await, r#""/23 ms""#);
    // Drawn again, it is still there.
    room.panel(&format!("{TWO}, admin: true")).await;
    assert_eq!(room.pinged().await, r#""/23 ms""#);

    // No answer comes any more.
    room.look("now += 7001; 0").await;
    assert!(room.pings().await && room.pings().await);
    assert_eq!(room.pinged().await, r#""/""#);

    // Two with the same name: nobody could tell whose it is.
    room.look(answer).await;
    room.panel("names: ['Bea · Work', 'Bea · Work']").await;
    assert_eq!(room.pinged().await, r#""/""#);
    assert!(!room.pings().await, "nobody to ask about");
    room.look(answer).await;
    room.panel(TWO).await;
    assert_eq!(room.pinged().await, r#""/""#, "one of them left");
    assert!(room.pings().await);

    // Another room, where somebody has the same name.
    room.look(answer).await;
    assert_eq!(room.pinged().await, r#""/23 ms""#);
    room.panel(&format!("{TWO}, room: 'another'")).await;
    assert_eq!(room.pinged().await, r#""/""#);
    room.look(CLICK).await;
    assert!(!room.pings().await, "closed again");
}
