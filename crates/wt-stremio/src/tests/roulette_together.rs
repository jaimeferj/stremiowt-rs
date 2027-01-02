//! What a guest can do with the roulette, in the page of `page.mjs`: `docs/adr/roulette-together.md`.

use super::page::Room;

const FAB: &str = "document.getElementById('wt-fab').onclick({ stopPropagation() {} }); 0";
const LIST: &str = "roulette-list', host: false, max: 49, films: [{ id: 'tt1', name: 'A film' }]";
const SERIES: &str = "[{ id: 'tt7', name: 'Les Voisins', by: 'Bea' }]";
/// Of the picker: is it there, and may it be pressed?
const LAUNCH: &str = "(b => b.style.display + b.disabled)(roulette('.wt-pick-go')[0])";

impl Room {
    /// The panel of a guest, open.
    async fn guest(&mut self) {
        self.panel("admin: false").await;
        self.look(FAB).await;
        self.look("globalThis.roulette = what => document.getElementById('wt-roulette').querySelectorAll(what); 0")
            .await;
    }

    async fn hears(&mut self, msg: &str) {
        self.look(&format!("window.__wt.onNode({{ type: '{msg} }}); 0"))
            .await;
    }

    async fn we_can(&mut self, start: bool, series: bool) {
        let items = if series { SERIES } else { "[]" };
        self.hears(&format!(
            "rs-roulette', start: {start}, series: {series}, items: {items}"
        ))
        .await;
    }

    async fn press(&mut self, text: &str) {
        self.look(&format!("button({text:?}); 0")).await;
    }
}

#[tokio::test]
async fn a_guest_starts_it_only_when_the_hosts_program_can() {
    let mut room = Room::new().await;
    room.guest().await;
    const START: &str = "Spin the roulette";
    const HOST_ONLY: &str = "Only the host can spin";
    const EVERYONE: &str = "Everyone in the room can spin";
    let offers = async |room: &mut Room| {
        let mut all = [false; 3];
        for (shown, text) in all.iter_mut().zip([START, EVERYONE, HOST_ONLY]) {
            *shown = room.shows("wt-panel", text).await;
        }
        all
    };
    assert_eq!(offers(&mut room).await, [false, false, true]);
    room.we_can(true, true).await;
    assert_eq!(offers(&mut room).await, [true, true, false]);
    // Somebody has another program.
    room.we_can(true, false).await;
    assert_eq!(offers(&mut room).await, [true, false, false]);
    room.we_can(true, true).await;
    room.panel("admin: true").await;
    assert_eq!(offers(&mut room).await, [false, false, true]);

    // What one room can do says nothing of the next.
    room.panel("admin: false").await;
    assert_eq!(offers(&mut room).await, [true, true, false]);
    room.panel("room: 'OTHER1', admin: false").await;
    assert_eq!(offers(&mut room).await, [false, false, true]);
}

#[tokio::test]
async fn a_guest_chooses_and_starts() {
    let mut room = Room::new().await;
    room.guest().await;
    room.we_can(true, true).await;
    room.press("Spin the roulette").await;
    room.says("roulette-list-get").await;
    room.look("{ const later = setTimeout; setTimeout = (f, ms) => ms === 5000 ? (globalThis.late ??= f, 1) : later(f, ms); } 0")
        .await;
    // Twice is once: the host's program is asked already.
    room.press("Spin!").await;
    room.press("Spin!").await;
    room.says("roulette").await;
    room.silence().await;
    // It has a wheel of somebody else, and says nothing.
    room.look("late(); 0").await;
    room.press("Spin!").await;
    room.says("roulette").await;
    room.hears("roulette-wait', by: 'toi'").await;
    assert!(room.shows("wt-roulette", "Roulette spun by toi").await);

    // The host keeps it for themselves while somebody has the choices open.
    room.panel("admin: false").await;
    room.press("Spin the roulette").await;
    room.says("roulette-list-get").await;
    assert_eq!(room.look(LAUNCH).await, "\"false\"");
    room.panel("admin: true").await;
    assert_eq!(room.look(LAUNCH).await, "\"nonetrue\"");
}

#[tokio::test]
async fn series_are_in_the_list_while_everyone_can() {
    let mut room = Room::new().await;
    room.guest().await;
    room.we_can(true, true).await;
    room.hears(LIST).await;
    assert!(room.shows("wt-panel", "Our list (2)").await);
    room.press("Our list (2)").await;
    room.says("roulette-list-get").await;
    let tiles = "roulette('.wt-tile').map(t => t.textContent).join('|')";
    let shown = room.look(tiles).await;
    assert!(shown.contains("A film|Series"), "{shown}");
    assert!(shown.contains("Les Voisinsby Bea"), "{shown}");
    assert!(room.shows("wt-roulette", "Our list (2/50)").await);
    assert_eq!(room.look(LAUNCH).await, "\"false\"");

    // The search asks for both, and each is added in its own way.
    room.look(concat!(
        "globalThis.asked = []; fetch = async a => { asked.push(new URL(a).pathname); const kind = /series/.test(a) ? 'series' : 'movie';",
        " const meta = { id: kind === 'series' ? 'tt8' : 'tt2', name: 'Found ' + kind }; return { ok: true, json: async () => ({ metas: [meta], meta }) }; };",
        " { const s = roulette('.wt-search')[0]; s.value = 'found'; s.oninput(); } 0"
    ))
    .await;
    room.page.until("roulette('.wt-res').length === 2").await;
    for (name, asked, message) in [
        (
            "Found series",
            "/meta/series/tt8.json",
            "rs-roulette-list-add",
        ),
        ("Found movie", "/meta/movie/tt2.json", "roulette-list-add"),
    ] {
        room.press(name).await;
        assert_eq!(room.look("asked.at(-1)").await, format!("{asked:?}"));
        room.press("+ Add to list").await;
        room.says(message).await;
    }
    room.look("roulette('.wt-tile-x')[1].onclick({ stopPropagation() {} }); 0")
        .await;
    let gone = room.says("rs-roulette-list-remove").await;
    assert_eq!(gone.str("id"), Some("tt7"));

    room.press("Found series").await;
    room.we_can(true, false).await;
    assert!(!room.shows("wt-roulette", "Les Voisins").await);
    assert!(!room.shows("wt-roulette", "Found series").await);
    assert!(room.shows("wt-roulette", "Our list (1/49)").await);
    assert_eq!(room.look(LAUNCH).await, "\"true\"", "one film is no draw");
}

#[tokio::test]
async fn what_the_wheel_chose_opens_where_it_belongs() {
    let mut room = Room::new().await;
    for (msg, hash) in [
        ("id: 'tt7', series: true", "#/detail/series/tt7"),
        ("id: 'tt2'", "#/detail/movie/tt2/tt2"),
    ] {
        room.hears(&format!("roulette-open', {msg}")).await;
        assert_eq!(room.look("location.hash").await, format!("{hash:?}"));
    }
}
