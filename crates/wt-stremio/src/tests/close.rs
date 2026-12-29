//! Two of our own programs stay close together (`docs/adr/stay-close.md`).

use super::page::{FILM, Room};

impl Room {
    /// A film plays and is at one minute. The clock of the page can be moved with `skip`.
    async fn at_one_minute(&mut self) {
        self.play_film().await;
        self.goes_there().await;
    }

    async fn goes_there(&mut self) {
        self.page
            .run(
                "person('mpv-set-prop', 'speed', 1); player.tell('time-pos', 60); \
                 window.skip = (real => { let ms = 0; Date.now = () => real() + ms; return by => { ms += by; }; })(Date.now)",
            )
            .await;
        self.told().await;
    }

    /// The host's regular message: its film is so many ms before ours.
    async fn host_is(&mut self, before: i32) -> String {
        self.host_says(before, "timed: true").await
    }

    async fn host_says(&mut self, before: i32, more: &str) -> String {
        self.page
            .run(&format!(
                "window.__wt.onNode({{type: 'sync', paused: false, time: player.props['time-pos'] * 1000 + {before}, receivedAt: Date.now(), {more}}})"
            ))
            .await;
        self.told().await
    }

    /// So many ms later our film is so much further.
    async fn plays_on(&mut self, ms: u32, film_ms: u32) -> String {
        self.page
            .run(&format!(
                "skip({ms}); player.tell('time-pos', player.props['time-pos'] + {film_ms} / 1000)"
            ))
            .await;
        self.told().await
    }
}

fn speed(speed: &str) -> String {
    format!(r#"[["mpv-set-prop","speed",{speed}]]"#)
}

const NOTHING: &str = "[]";

#[tokio::test]
async fn a_film_that_stands_is_lined_up() {
    let paused = r#"["mpv-set-prop","pause",true]"#;
    for mut room in Room::both().await {
        room.at_one_minute().await;
        room.guest_does("{type: 'pause', time: 60200}").await;
        let both = format!(r#"[["mpv-set-prop","time-pos",60.2],{paused}]"#);
        assert_eq!(room.told().await, both);
        // From somebody with the original too, at its regular message too.
        for (what, told) in [
            ("time: 60240", NOTHING),
            ("time: 61159", r#"[["mpv-set-prop","time-pos",61.159]]"#),
        ] {
            room.guest_does(&format!("{{type: 'sync', paused: true, {what}}}"))
                .await;
            assert_eq!(room.told().await, told, "{what}");
        }
        // This film has no picture there: asked once, not every five seconds.
        room.page.run("player.tell('time-pos', 61.02)").await;
        for (time, told) in [
            (61159, NOTHING),
            (61160, r#"[["mpv-set-prop","time-pos",61.16]]"#),
        ] {
            room.guest_does(&format!("{{type: 'sync', paused: true, time: {time}}}"))
                .await;
            assert_eq!(room.told().await, told, "{time}");
        }
    }
}

#[tokio::test]
async fn a_small_gap_is_closed_with_the_speed() {
    for mut room in Room::both().await {
        room.at_one_minute().await;
        for (gap, ours, ms) in [
            (200, "1.02", 10_000),
            (-200, "0.98", 10_000),
            (1000, "1.05", 20_000),
            (-2000, "0.95", 40_000),
        ] {
            assert_eq!(room.host_is(gap).await, speed(ours), "{gap}");
            assert_eq!(room.plays_on(ms - 100, ms).await, NOTHING, "{gap}");
            assert_eq!(room.plays_on(200, 200).await, speed("1"), "{gap}");
            // So the host's next message is from another line.
            room.guest_does("{type: 'seek', time: 60000, paused: false}")
                .await;
            room.told().await;
        }
        for gap in [70, -70] {
            assert_eq!(room.host_is(gap).await, NOTHING, "{gap}");
        }
        // It does not say when it was said, so the gap may be the way it came.
        assert_eq!(room.host_says(900, "timed: false").await, NOTHING);
        assert_eq!(room.host_says(900, "a: 1").await, NOTHING);
        // As before.
        let jumped = room.host_is(2600).await;
        assert!(jumped.starts_with(r#"[["mpv-set-prop","time-pos","#));
        assert!(!jumped.contains("speed"), "{jumped}");
    }
}

/// The host hears of a guest's action, and waits for nobody.
#[tokio::test]
async fn only_the_host_is_followed() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    for kind in ["play", "seek"] {
        room.guest_does(&format!(
            "{{type: '{kind}', time: 60500, paused: false, timed: true}}"
        ))
        .await;
        assert_eq!(room.told().await, NOTHING, "{kind}");
    }
}

#[tokio::test]
async fn a_plan_that_works_is_not_changed() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    assert_eq!(room.host_is(500).await, speed("1.05"));
    // A quarter of a second is closed after five seconds, as measured by somebody who is not exact.
    room.plays_on(5000, 5250).await;
    assert_eq!(room.host_is(250 - 60).await, NOTHING);
    // It lost time on the way.
    room.plays_on(2000, 1800).await;
    assert_eq!(room.host_is(190 + 200).await, speed("1.039"));
    // All of it at once.
    room.plays_on(1000, 1400).await;
    assert_eq!(room.host_is(390 - 400).await, speed("1"));
}

#[tokio::test]
async fn the_speed_that_the_person_chose_wins() {
    for mut room in Room::both().await {
        room.page
            .run("window.heard = []; window.listener = e => heard.push(e.data); chrome.webview.addEventListener('message', listener)")
            .await;
        room.at_one_minute().await;
        let choose = async |room: &mut Room, chosen: &str| {
            room.page
                .run(&format!("person('mpv-set-prop', 'speed', {chosen})"))
                .await;
            assert_eq!(room.told().await, speed(chosen));
        };
        choose(&mut room, "1.5").await;
        // The host has chosen the same.
        assert_eq!(room.host_is(200).await, speed("1.52"));
        room.plays_on(5000, 7600).await;
        assert_eq!(room.host_is(100).await, NOTHING);
        assert_eq!(room.plays_on(5100, 7750).await, speed("1.5"));

        assert_eq!(room.host_is(500).await, speed("1.55"));
        choose(&mut room, "1.25").await;
        assert_eq!(room.plays_on(60_000, 75_000).await, NOTHING);

        // Stremio knows of its own only.
        let heard = "heard.map(JSON.parse).map(m => m.args[1]).filter(p => p.name === 'speed').map(p => p.data)";
        assert_eq!(room.page.run(heard).await, "[1,1.5,1.5,1.25]");
        room.page
            .run("heard = []; chrome.webview.removeEventListener('message', listener); player.tell('volume', 1)")
            .await;
        assert_eq!(room.page.run("heard").await, "[]");
    }
}

#[tokio::test]
async fn a_host_at_another_speed_is_left_alone() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    // At the first message nobody can know.
    assert_eq!(room.host_is(200).await, speed("1.02"));
    room.plays_on(5000, 5100).await;
    assert_eq!(room.host_is(100 + 1250).await, speed("1"));
    room.plays_on(5000, 5000).await;
    assert_eq!(room.host_is(100 + 2400).await, NOTHING);
    // Now it has chosen ours.
    room.plays_on(5000, 5000).await;
    assert_eq!(room.host_is(100 + 2400).await, speed("1.05"));
}

#[tokio::test]
async fn nothing_goes_on_at_a_speed_of_ours() {
    for mut room in Room::both().await {
        room.at_one_minute().await;
        for (end, others) in [
            ("person('mpv-set-prop', 'pause', true)", 1),
            ("person('mpv-set-prop', 'time-pos', 70)", 1),
            ("window.__wt.onNode({type: 'pause', time: 60000})", 2),
            ("window.__wt.onNode({type: 'seek', time: 90000})", 1),
            (
                "window.__wt.onNode({type: 'wait', names: ['A'], mine: false})",
                1,
            ),
            ("player.tell('paused-for-cache', true)", 0),
            ("player.tell('seeking', true)", 0),
            ("location.hash = '#/'; player.tell('time-pos', 61)", 0),
            (
                "person('mpv-command', 'loadfile', 'http://127.0.0.1:11470/x')",
                1,
            ),
            ("location.reload()", 0),
            ("window.__wt.quiet()", 0),
        ] {
            assert_eq!(room.host_is(500).await, speed("1.05"), "{end}");
            room.page.run(end).await;
            let told = room.told().await;
            assert!(told.contains(r#"["mpv-set-prop","speed",1]"#), "{end}");
            assert!(told.matches("mpv-").count() <= others + 1, "{end}: {told}");
            // As it was.
            if !end.contains("reload") && !end.contains("quiet") {
                room.page
                    .run(&format!(
                        "location.hash = '{FILM}'; person('mpv-set-prop', 'time-pos', 60)"
                    ))
                    .await;
                room.page
                    .run("for (const p of ['pause', 'seeking', 'paused-for-cache']) player.tell(p, false)")
                    .await;
                room.page.until("window.__wt.state()").await;
                room.page.run("skip(60000)").await;
                room.guest_does("{type: 'go', time: 60000, paused: false}")
                    .await;
            } else if end.contains("reload") {
                while room.event().await != "attached" {}
                // Stremio opens it again by itself.
                room.play(FILM).await;
                assert_eq!(room.event().await, "need-sync");
                room.goes_there().await;
            }
            room.told().await;
        }
    }
}

/// The host may have said it before it heard of what the person did.
#[tokio::test]
async fn the_persons_own_action_comes_first() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    room.page
        .run("person('mpv-set-prop', 'time-pos', 60)")
        .await;
    room.told().await;
    assert_eq!(room.host_is(500).await, NOTHING);
    room.plays_on(1600, 1600).await;
    assert_eq!(room.host_is(500).await, speed("1.05"));

    room.page.run("person('mpv-set-prop', 'pause', true)").await;
    room.told().await;
    let paused = "{type: 'sync', paused: true, time: player.props['time-pos'] * 1000 + 900}";
    room.guest_does(paused).await;
    assert_eq!(room.told().await, NOTHING);
    room.page.run("skip(1600)").await;
    room.guest_does(paused).await;
    assert!(room.told().await.contains("time-pos"));
}
