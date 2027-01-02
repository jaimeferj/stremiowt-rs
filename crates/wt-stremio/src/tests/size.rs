//! How large somebody makes the panel, in the page of `page.mjs`.

use super::page::Room;

const OPEN: &str = "document.getElementById('wt-fab').onclick({ stopPropagation() {} }); \
    { const panel = document.getElementById('wt-panel'); Object.defineProperty(panel, 'offsetWidth', { get: () => parseFloat(panel.style.width) }); } 0";

impl Room {
    /// The width of the panel and the size of its text.
    async fn size(&mut self) -> String {
        self.look("(p => p.style.width + ' ' + p.style['--wt-zoom'])(document.getElementById('wt-panel'))")
            .await
    }

    async fn text_size(&mut self, step: &str) {
        self.look(&format!("document.getElementById('wt-panel').querySelector('[data-key=\"text{step}\"]').onclick({{ stopPropagation() {{}} }}); 0"))
            .await;
    }

    /// What the mouse does on the edge of the panel.
    async fn edge(&mut self, what: &str, x: i32) {
        self.look(&format!(
            "(grip => {{ const e = {{ button: 0, clientX: {x}, stopPropagation() {{}}, preventDefault() {{}} }}; \
             '{what}' === 'pointermove' ? grip.onpointermove?.(e) : grip.tell('{what}', e); }})(document.getElementById('wt-grip')); 0"
        ))
        .await;
    }
}

#[tokio::test]
async fn the_panel_stays_as_large_as_somebody_made_it() {
    let mut room = Room::new().await;
    room.panel("").await;
    room.look(OPEN).await;
    assert_eq!(room.size().await, r#""380px 1""#);
    room.text_size("1").await;
    assert_eq!(
        room.size().await,
        r#""437px 1.15""#,
        "wider with larger text"
    );

    // The panel is on the right, so its free edge is the left one. It is drawn again in the middle of the drag.
    room.edge("pointerdown", 800).await;
    room.edge("pointermove", 750).await;
    assert_eq!(room.size().await, r#""487px 1.15""#);
    room.panel("admin: true").await;
    room.edge("pointermove", 700).await;
    room.edge("pointerup", 700).await;
    room.edge("pointermove", 100).await;
    assert_eq!(room.size().await, r#""537px 1.15""#);

    // Another start of the app.
    room.look("location.reload(); 0").await;
    room.page
        .until("!document.getElementById('wt-panel') && !!window.__wt")
        .await;
    room.panel("").await;
    room.look(OPEN).await;
    assert_eq!(room.size().await, r#""537px 1.15""#);
    room.text_size("-1").await;
    room.edge("dblclick", 0).await;
    assert_eq!(room.size().await, r#""380px 1""#, "the usual one again");
}

#[tokio::test]
async fn the_panel_is_never_wider_than_the_window() {
    let mut room = Room::new().await;
    room.look("innerWidth = 400; localStorage.setItem('wt-panel-size', '{\"text\": 1.75, \"width\": 900}'); location.reload(); 0")
        .await;
    room.page
        .until("!document.getElementById('wt-panel') && !!window.__wt")
        .await;
    room.look("innerWidth = 400; 0").await;
    room.panel("").await;
    room.look(OPEN).await;
    // The text is only as large as leaves room for a line.
    assert_eq!(room.size().await, r#""376px 1.342""#);
}
