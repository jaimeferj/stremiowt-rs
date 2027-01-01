//! The page script and the program together, in the page of `page.mjs`.

use wt_i18n::{LANGUAGES, Texts};
use wt_ports::{Page, PageError};
use wt_protocol::{Msg, json, page as to_page};

use super::windows::Place;
use super::*;
use crate::desktop::Desktop;
use crate::devtools::Script;

type Awake = tokio::sync::watch::Receiver<Vec<(u32, String)>>;

pub const FILM: &str = "#/player/source/addon/addon/series/tt0000009/tt0000009%3A1%3A1";

pub struct Room {
    pub link: Link,
    pub events: mpsc::UnboundedReceiver<PageEvent>,
    pub page: Node,
    /// Where Stremio is, if it is the one for Windows.
    pub place: Option<Place>,
}

impl Room {
    pub async fn new() -> Room {
        Self::on(no_desktop()).await
    }

    /// The script does the same in Stremio for Windows.
    pub async fn both() -> [Room; 2] {
        [Self::new().await, Self::on_windows().await]
    }

    async fn on(desktop: Desktop) -> Room {
        let (link, events) = link_on(desktop).await;
        let page = Node::start("page.mjs", &script_address(&link), "");
        let mut room = Room {
            link,
            events,
            page,
            place: None,
        };
        assert_eq!(room.event().await, "attached");
        room
    }

    /// The next one, in short. Only the film: not the log, the question for the panel's state, how loading goes.
    pub async fn event(&mut self) -> String {
        match self.whole_event().await {
            PageEvent::Attached => "attached".into(),
            PageEvent::Detached { closed } => format!("detached {closed}"),
            PageEvent::Message(msg) => {
                let what = ["time", "paused"].map(|key| msg.get(key).cloned());
                let mut text = msg.kind().unwrap_or_default().to_owned();
                for value in what.into_iter().flatten() {
                    text += " ";
                    text += &json::write(&value).unwrap();
                }
                text
            }
        }
    }

    async fn whole_event(&mut self) -> PageEvent {
        loop {
            match self.next_event().await {
                PageEvent::Message(msg)
                    if matches!(
                        msg.kind(),
                        Some("debug" | "torrent" | "panel" | "buffer" | "rs-roulette-get")
                    ) || msg.str("what") == Some("new") => {}
                event => return event,
            }
        }
    }

    /// Whatever it is.
    pub(super) async fn next_event(&mut self) -> PageEvent {
        next(&mut self.events).await
    }

    /// The next message, which has to be of this kind.
    pub async fn says(&mut self, kind: &str) -> Msg {
        let PageEvent::Message(msg) = self.whole_event().await else {
            panic!("not a message, wanted {kind}");
        };
        assert_eq!(msg.kind(), Some(kind));
        msg
    }

    /// Nothing more comes: what the page says to a question is behind all it said before.
    pub async fn silence(&mut self) {
        let asked = "window.__wtSend('{\"type\":\"asked\"}')";
        self.link.eval(asked).await.unwrap();
        assert_eq!(self.event().await, "asked");
    }

    pub async fn eval(&self, js: &str) -> String {
        json::write(&self.link.eval(js).await.unwrap()).unwrap()
    }

    /// As the session gives it to the page.
    pub async fn guest_does(&self, msg: &str) {
        self.eval(&format!(
            "window.__wt.onNode({{...{msg}, receivedAt: Date.now()}})"
        ))
        .await;
    }

    pub async fn play_film(&mut self) {
        self.play(FILM).await;
        assert_eq!(self.event().await, "open");
        self.page.until("window.__wt.state()").await;
    }

    /// As Stremio does it, whoever chose the film.
    pub async fn play(&mut self, film: &str) {
        let load = "person('mpv-command', 'loadfile', 'http://127.0.0.1:11470/x')";
        let play = format!("location.hash = '{film}'; {load}");
        self.page.run(&play).await;
    }

    /// The address of the page without our script that comes after ours.
    async fn clean(&mut self) -> String {
        self.page.until("page.clean").await;
        let clean = self.page.run("page.clean").await;
        let path = match self.place {
            None => "\"/proxy/d=https%3A%2F%2Fweb.stremio.com/#",
            Some(_) => "\"/#",
        };
        assert!(clean.starts_with(path), "{clean}");
        clean
    }

    /// What the player was told since the last time.
    pub async fn told(&mut self) -> String {
        self.page.run("player.log.splice(0)").await
    }
}

impl Node {
    pub async fn until(&mut self, js: &str) {
        let wait = async {
            while matches!(&*self.run(js).await, "null" | "false" | "0") {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        timeout(SOON, wait).await.expect(js);
    }
}

#[tokio::test]
async fn evaluating() {
    for room in Room::both().await {
        assert_eq!(room.eval("1 + 1").await, "2");
        assert_eq!(room.eval("undefined").await, "null");
        let promise = "new Promise(done => setTimeout(done, 20, {a: 'é\\n'}))";
        let value = json::parse(r#"{"a":"é\n"}"#).unwrap();
        assert_eq!(room.link.eval(promise).await, Ok(value));
        for js in [
            "nothing.here",
            "Promise.reject(new Error('nothing here'))",
            "(",
        ] {
            let answer = room.link.eval(js).await;
            assert!(matches!(answer, Err(PageError::Script(_))), "{answer:?}");
        }
        let version = concat!("\"", env!("CARGO_PKG_VERSION"), "/en\"");
        assert_eq!(room.eval("window.__wt.version").await, version);
        assert_eq!(room.eval("String(window.__wt.shell)").await, "\"5\"");
        assert_eq!(room.eval("window.__wt.needsReload").await, "false");
    }
}

#[tokio::test]
async fn every_action_goes_one_way_once() {
    for mut room in Room::both().await {
        room.play_film().await;
        for (what, message) in [
            ("'pause', true", "pause 0"),
            ("'pause', false", "play 0"),
            ("'time-pos', 30", "seek 30000 false"),
            // Not an action on the film.
            ("'volume', 50", ""),
        ] {
            room.page
                .run(&format!("person('mpv-set-prop', {what})"))
                .await;
            if !message.is_empty() {
                assert_eq!(room.event().await, message);
            }
            room.silence().await;
        }

        room.told().await;
        for (message, told) in [
            (
                "{type: 'pause', time: 30000}",
                r#"[["mpv-set-prop","pause",true]]"#,
            ),
            (
                "{type: 'seek', time: 60000, paused: true}",
                r#"[["mpv-set-prop","time-pos",60]]"#,
            ),
            // Asked for, so it counts however short the person's own action is ago.
            (
                "{type: 'sync', time: 60040, paused: true, force: true}",
                "[]",
            ),
            (
                "{type: 'sync', time: 90000, paused: true, force: true}",
                r#"[["mpv-set-prop","time-pos",90]]"#,
            ),
        ] {
            room.guest_does(message).await;
            assert_eq!(room.told().await, told, "{message}");
            room.silence().await;
        }
        room.guest_does("{type: 'play', time: 90000}").await;
        assert_eq!(room.told().await, r#"[["mpv-set-prop","pause",false]]"#);
        room.silence().await;
    }
}

/// Stremio's core drops a note with any other number, and the film later goes on from its furthest point.
#[tokio::test]
async fn stremio_notes_a_step_back_in_whole_milliseconds() {
    for mut room in Room::both().await {
        room.play_film().await;
        room.page
            .run("page.notes = []; window.core = { dispatch: a => page.notes.push(a.args) }; player.tell('duration', 120.036583)")
            .await;
        for time in ["60000", "24560.000000000004"] {
            room.guest_does(&format!("{{type: 'seek', time: {time}, paused: true}}"))
                .await;
        }
        assert_eq!(
            room.page.run("page.notes").await,
            r#"[{"action":"Seek","args":{"time":24560,"duration":120037,"device":"ShellVideo"}}]"#
        );
    }
}

/// Else anybody in the room could open any page of Stremio, such as the one that installs an addon.
#[tokio::test]
async fn the_room_opens_nothing_but_films() {
    let mut room = Room::new().await;
    for (episode, wrong) in [
        "'#/addons?addon=https%3A%2F%2Fevil.example%2Fmanifest.json'",
        "'https://evil.example/'",
        // Another one than it says.
        "'#/player/source/addon/addon/series/tt0000009/tt0000009%3A9%3A9'",
        "{}",
        "7",
    ]
    .into_iter()
    .enumerate()
    {
        room.page.run("location.hash = '#/'").await;
        let hash = format!("#/player/series/tt0000009/tt0000009:2:{episode}");
        room.guest_does(&format!("{{type: 'open', hash: '{hash}', v5: {wrong}}}"))
            .await;
        // As with somebody who has a source that is not to be shared.
        let choose = format!("\"#/detail/series/tt0000009/tt0000009%3A2%3A{episode}\"");
        assert_eq!(room.page.run("location.hash").await, choose, "{wrong}");
    }
    let hash = "#/player/series/tt0000009/tt0000009:1:1";
    room.guest_does(&format!("{{type: 'open', hash: '{hash}', v5: '{FILM}'}}"))
        .await;
    assert_eq!(room.page.run("location.hash").await, format!("\"{FILM}\""));
}

/// It may come late, to a page that was away.
#[tokio::test]
async fn a_go_is_only_for_the_film_it_came_to() {
    let go = "{type: 'go', time: 70, paused: false, exact: true}";
    let film = |episode| FILM.replace("%3A1%3A1", &format!("%3A1%3A{episode}"));
    let jumped = async |room: &mut Room| {
        tokio::time::sleep(Duration::from_secs(2)).await;
        room.told().await.contains("time-pos")
    };
    let mut room = Room::new().await;
    // Nothing open, in both ways Stremio has for that.
    for (nothing, episode) in [("''", 1), ("'#/'", 5)] {
        room.page.run(&format!("location.hash = {nothing}")).await;
        room.guest_does(go).await;
        room.play(&film(episode)).await;
        assert!(!jumped(&mut room).await, "{nothing}");
    }

    room.play(&film(2)).await;
    room.guest_does(go).await;
    assert!(jumped(&mut room).await);

    // Another one is chosen before this one has begun.
    room.play(&film(3)).await;
    room.guest_does(go).await;
    room.play(&film(4)).await;
    assert!(!jumped(&mut room).await);
}

/// The program says it again when it got no answer in time, and the page was only slow.
#[tokio::test]
async fn what_is_said_twice_is_done_once() {
    let mut room = Room::new().await;
    room.play_film().await;
    let paused = async |room: &mut Room| room.told().await.contains(r#""pause",true"#);
    paused(&mut room).await;
    for (said, does) in [(7, true), (7, false), (8, true)] {
        room.eval("window.__wt.onNode({type: 'play'})").await;
        paused(&mut room).await;
        room.guest_does(&format!(
            "{{type: 'go', paused: true, time: 1, said: {said}}}"
        ))
        .await;
        assert_eq!(paused(&mut room).await, does, "{said}");
    }
    // The program puts a number only on those that are done once. Here it is from somebody in the room: it counts for nothing.
    for (said, theirs) in [
        (9, "type: 'pause', time: 1"),
        (10, "type: ['go']"),
        (11, "__proto__: {type: 'go'}"),
    ] {
        room.eval(&format!(
            "window.__wt.onNode({{{theirs}, said: {said}, receivedAt: Date.now()}})"
        ))
        .await;
        room.eval("window.__wt.onNode({type: 'play'})").await;
        paused(&mut room).await;
        room.guest_does(&format!(
            "{{type: 'go', paused: true, time: 1, said: {said}}}"
        ))
        .await;
        assert!(paused(&mut room).await, "{theirs}");
    }
    room.eval("window.__wt.onNode({type: 'play'})").await;
    paused(&mut room).await;
    room.guest_does("{type: 'pause', time: 1, said: 11}").await;
    assert!(paused(&mut room).await);
}

#[tokio::test]
async fn what_happens_without_a_connection_is_told_later() {
    // Not on Windows: there the page finds out only by the silence, and what it says until then is lost.
    let mut room = Room::new().await;
    room.play_film().await;
    for (pause, message) in [("true", "pause 0"), ("false", "play 0")] {
        room.page
            .run(&format!("drop(); person('mpv-set-prop', 'pause', {pause})"))
            .await;
        assert_eq!(room.event().await, "detached false");
        assert_eq!(room.event().await, "attached");
        assert_eq!(room.event().await, message);
        room.silence().await;
    }
}

#[tokio::test]
async fn leaving_a_room_and_leaving_for_good() {
    for mut room in Room::both().await {
        room.eval("window.ours = 1").await;
        room.link.reload();
        assert_eq!(room.event().await, "detached false");
        assert_eq!(room.event().await, "attached");
        assert_eq!(room.eval("typeof window.ours").await, "\"undefined\"");
        assert_eq!(room.page.run("[page.loads, page.clean]").await, "[2,null]");

        room.link.release().await;
        assert_eq!(room.event().await, "detached false");
        assert!(room.clean().await.ends_with("/#/\""));
    }
}

/// What the page before said of loading is over then. Not when only the connection was away: that page may still load.
#[tokio::test]
async fn only_a_page_that_was_loaded_says_that_it_is_new() {
    for mut room in Room::both().await {
        for (away, times) in [("0", 1), ("drop()", 0), ("location.reload()", 1)] {
            room.page.run(away).await;
            if away != "0" {
                while room.next_event().await != PageEvent::Attached {}
            }
            let asked = "window.__wtSend('{\"type\":\"asked\"}')";
            room.link.eval(asked).await.unwrap();
            let mut new = 0;
            while let PageEvent::Message(msg) = room.next_event().await
                && msg.kind() != Some("asked")
            {
                new += i32::from(msg.str("what") == Some("new"));
            }
            assert_eq!(new, times, "{away}");
        }
    }
}

/// Its page is on its way back when the room is left: it must load again all the same.
#[tokio::test]
async fn leaving_while_the_page_is_away() {
    for mut room in Room::both().await {
        room.eval("window.ours = 1").await;
        room.page.run("drop()").await;
        assert_eq!(room.event().await, "detached false");
        room.link.reload();
        assert_eq!(room.event().await, "attached");
        assert_eq!(room.eval("typeof window.ours").await, "\"undefined\"");
        assert_eq!(room.page.run("[page.loads, page.clean]").await, "[2,null]");
    }
}

/// The player has nothing open when the page goes, else the next page cannot open the film again.
#[tokio::test]
async fn leaving_with_a_film_open() {
    for mut room in Room::both().await {
        let stopped = r#"[["mpv-set-prop","pause",true],["mpv-command","stop"]]"#;
        room.play_film().await;
        room.told().await;
        room.link.reload();
        assert_eq!(room.event().await, "detached false");
        assert_eq!(room.event().await, "attached");
        assert_eq!(room.told().await, stopped);
        assert_eq!(room.page.run("location.hash").await, format!("\"{FILM}\""));

        // Stremio opens it again by itself. That is not for the room that the person may be in by now.
        room.play(FILM).await;
        assert_eq!(room.event().await, "need-sync");
        room.silence().await;
        room.play(&format!("{FILM}2")).await;
        assert_eq!(room.event().await, "open");
        room.play_film().await;
        room.told().await;
        room.link.release().await;
        assert_eq!(room.event().await, "detached false");
        assert_eq!(room.told().await, stopped);
        let clean = room.clean().await;
        assert!(clean.ends_with(&format!("{FILM}\"")), "{clean}");
    }
}

#[tokio::test]
async fn another_film_right_after_leaving() {
    for mut room in Room::both().await {
        room.play_film().await;
        for before in [String::new(), "location.hash = '#/'".to_owned()] {
            room.link.reload();
            assert_eq!(room.event().await, "detached false");
            assert_eq!(room.event().await, "attached");
            room.page.run(&before).await;
            // The person is faster than Stremio, and may even choose the same one again.
            let film = if before.is_empty() {
                &format!("{FILM}2")
            } else {
                FILM
            };
            // For the `hashchange`.
            tokio::time::sleep(Duration::from_millis(50)).await;
            room.play(film).await;
            assert_eq!(room.event().await, "open", "{film}");
            room.page.until("window.__wt.state()").await;
        }
    }
}

/// The end of a film makes the app forget what the player of the next one has just asked for.
#[tokio::test]
async fn the_next_film_gets_its_answers() {
    for mut room in Room::both().await {
        let ask = "person('mpv-observe-prop', 'pause')";
        let asked = r#"["mpv-observe-prop","pause"]"#;
        let end = "person('mpv-command', 'stop')";
        let ended = r#"["mpv-command","stop"]"#;
        room.page.run(&format!("{ask}; {end}")).await;
        assert_eq!(room.told().await, format!("[{asked},{ended},{asked}]"));
        room.page.run(end).await;
        assert_eq!(room.told().await, format!("[{ended}]"));
    }
}

#[tokio::test]
async fn a_lost_link_does_not_stop_the_film() {
    let Room {
        link,
        mut events,
        mut page,
        ..
    } = {
        let mut room = Room::new().await;
        room.play_film().await;
        // Held for a guest who loads, and only the host may act.
        let names = ["A".to_owned(), "B".to_owned()];
        for msg in [
            to_page::status("R", true, &names, true, false),
            to_page::admin(true, false),
            to_page::wait(&names[1..], false, Msg::new()),
        ] {
            let msg = json::write_msg(&msg).unwrap();
            room.eval(&format!("window.__wt.onNode({msg})")).await;
        }
        room
    };
    page.until("player.props.pause").await;
    page.run("window.style = () => document.head.children.some(c => c.textContent.includes('none !important'))").await;

    // A connection that breaks is not the end.
    page.run("drop()").await;
    for wanted in [GONE, PageEvent::Attached] {
        while next(&mut events).await != wanted {}
    }
    assert_eq!(page.run("style()").await, "false");

    // As if the program had crashed.
    drop(link);
    page.until("style()").await;
    page.until("player.props.pause === false").await;
    page.run("player.log.length = 0").await;
    page.run(
        "person('mpv-set-prop', 'pause', true); window.__wt.onNode({type: 'play', time: 50000})",
    )
    .await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(page.run("[page.loads, page.clean]").await, "[1,null]");

    page.run("location.hash = '#/'").await;
    page.until("page.clean").await;
    assert_eq!(page.run("page.loads").await, "1");
}

#[tokio::test]
async fn the_screen_stays_on_while_a_film_plays() {
    let real = bus::Desktop::new();
    let desktop = Desktop {
        bus: real.bus(),
        on_after: Duration::from_secs(5),
        ..no_desktop()
    };
    let mut awake = real.awake.clone();
    let lit = async |awake: &mut Awake, wanted: bool| {
        let lit = awake.wait_for(|wishes| wishes.is_empty() != wanted);
        timeout(SOON, lit).await.unwrap().unwrap().clone()
    };
    let mut room = Room::on(desktop).await;
    room.play_film().await;
    // As the app does while it plays.
    let plays = "timer = setInterval(() => player.tell('time-pos', (player.props['time-pos'] || 0) + 0.1), 100); 0";
    room.page.run(plays).await;
    let wishes = lit(&mut awake, true).await;
    assert_eq!(wishes.len(), 1);
    assert!(wishes[0].1.starts_with("stremiowt-rs: "));

    // Somebody pauses for a moment.
    awake.mark_unchanged();
    room.page.run("clearInterval(timer)").await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    room.page.run(plays).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(!awake.has_changed().unwrap());

    // The film stands: paused, at its end, or its page is gone.
    room.page.run("clearInterval(timer)").await;
    lit(&mut awake, false).await;
    room.page.run(plays).await;
    lit(&mut awake, true).await;
    room.link.release().await;
    lit(&mut awake, false).await;
}

#[tokio::test]
async fn nobody_keeps_the_screen_on_any_more() {
    let real = bus::Desktop::new();
    let mut awake = real.awake.clone();
    for our_end in [true, false] {
        let desktop = Desktop {
            bus: real.bus(),
            ..no_desktop()
        };
        let mut room = Room::on(desktop).await;
        room.play_film().await;
        room.page.run("setInterval(() => player.tell('time-pos', (player.props['time-pos'] || 0) + 0.1), 100); 0").await;
        let lit = awake.wait_for(|wishes| !wishes.is_empty());
        timeout(SOON, lit).await.unwrap().unwrap();
        if our_end {
            drop(room.link);
        } else {
            room.link.shared().closed();
        }
        // Long before `on_after`.
        let dark = awake.wait_for(Vec::is_empty);
        timeout(SOON, dark).await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn links_to_other_sites() {
    let dir = tempfile::tempdir().unwrap();
    let opener = dir.path().join("opener");
    std::os::unix::fs::symlink(
        concat!(env!("CARGO_MANIFEST_DIR"), "/src/tests/fake.sh"),
        &opener,
    )
    .unwrap();
    let desktop = Desktop {
        opener: opener.into(),
        ..no_desktop()
    };
    // Whatever the page says.
    for address in [
        "file:///etc/passwd",
        "--help",
        "https://a b",
        "https://a\nb",
        "",
    ] {
        desktop.open_in_browser(address);
    }
    let mut room = Room::on(desktop).await;
    let opened = "null";
    for (js, answer) in [
        ("open('https://example.org/a b?c=é')", opened),
        ("click('http://example.org/$(x)')", "false"),
        // For Stremio itself, or for nobody.
        ("open('#/x')", "\"the app opens #/x\""),
        ("click('http://127.0.0.1:11470/x')", "true"),
        ("click('https://example.org/film.m3u', true)", "true"),
        ("click('stremio:///board')", "true"),
        ("click('file:///etc/passwd')", "true"),
        ("click('javascript:0')", "true"),
    ] {
        assert_eq!(room.page.run(js).await, answer, "{js}");
    }
    let opened = "https://example.org/a%20b?c=%C3%A9\nhttp://example.org/$(x)\n";
    let calls = || std::fs::read_to_string(dir.path().join("calls")).unwrap_or_default();
    let all = async {
        while calls().lines().count() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(SOON, all).await.unwrap();
    let mut seen = calls().lines().map(str::to_owned).collect::<Vec<_>>();
    seen.sort_by_key(|line| std::cmp::Reverse(line.len()));
    assert_eq!(seen.join("\n") + "\n", opened);
}

#[test]
fn the_script_in_every_language() {
    for (lang, _) in LANGUAGES {
        let texts = Texts::new(lang);
        for script in [flathub::script(&texts), Script::new(&texts).text] {
            assert!(script.contains(&format!("{}/{lang}", env!("CARGO_PKG_VERSION"))));
            assert!(!script.contains("__WT_"), "{lang}");
        }
    }
}

/// For `interop/ui.sh`, which shows them in Stremio's real page.
#[test]
#[ignore = "only writes a file, for interop/ui.sh"]
fn writes_the_scripts() {
    let texts = Texts::new(&std::env::var("UI_LANG").unwrap());
    let windows = Script::new(&texts);
    let scripts = Msg::new()
        .with("linux", flathub::script(&texts))
        .with("windows", &windows.text)
        .with("say", &windows.say)
        .with("hear", &windows.hear);
    let scripts = json::write_msg(&scripts).unwrap();
    std::fs::write(std::env::var("UI_SCRIPTS").unwrap(), scripts).unwrap();
}
