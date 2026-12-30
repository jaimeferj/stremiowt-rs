//! Two of our own programs stay close together (`docs/adr/stay-close.md`).

use wt_ports::PageEvent;
use wt_protocol::json;

use super::page::{FILM, Room};

impl Room {
    /// A film plays and is at one minute. From now on the clocks of the page stand, and `skip` moves them. `set_clock` moves only the
    /// time of day, as somebody would who sets it.
    pub async fn at_one_minute(&mut self) {
        self.play_film().await;
        self.goes_there().await;
    }

    async fn goes_there(&mut self) {
        self.page
            .run(
                "{ let day = Date.now(), ms = 0; Date.now = () => day; performance.now = () => ms; \
                 window.set_clock = by => { day += by; }; window.skip = by => { day += by; ms += by; }; } \
                 person('mpv-set-prop', 'speed', 1); player.tell('time-pos', 60)",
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

    /// Somebody jumps back to one minute, so the host's next message has nothing to do with its last one.
    async fn starts_over(&mut self) -> String {
        self.guest_does("{type: 'seek', time: 60000, paused: false}")
            .await;
        self.told().await
    }

    /// What the room hears of loading in this time, and in half a real second.
    async fn says_of_loading(&mut self, ms: u32) -> Vec<String> {
        let half = std::time::Duration::from_millis(500);
        tokio::time::sleep(half).await;
        self.page.run(&format!("skip({ms})")).await;
        tokio::time::sleep(half).await;
        self.eval("window.__wtSend('{\"type\":\"asked\"}')").await;
        let mut all = Vec::new();
        loop {
            let PageEvent::Message(msg) = self.next_event().await else {
                panic!("the page is gone")
            };
            match msg.kind() {
                Some("asked") => return all,
                Some("buffer") => all.push(json::write(msg.get("on").unwrap()).unwrap()),
                _ => {}
            }
        }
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
async fn where_the_last_film_stood_does_not_matter() {
    let mut room = Room::new().await;
    room.play_film().await;
    let there = r#"["mpv-set-prop","time-pos",0.7]"#;
    room.guest_does("{type: 'pause', time: 700}").await;
    assert!(room.told().await.contains(there));
    room.play(&FILM.replace("tt0111161", "tt0068646")).await;
    room.page.until("window.__wt.state()").await;
    room.told().await;
    room.guest_does("{type: 'sync', paused: true, time: 700}")
        .await;
    assert!(room.told().await.contains(there));
}

/// Nobody sees that jump either. A smaller gap would only grow with it: a player that has just jumped is late.
#[tokio::test]
async fn a_film_that_stands_starts_close_to_the_others() {
    let plays = r#"["mpv-set-prop","pause",false]"#;
    let jumps = format!(r#"[["mpv-set-prop","time-pos",60.4],{plays}]"#);
    let only_plays = format!("[{plays}]");
    let mut room = Room::new().await;
    room.at_one_minute().await;
    for (clock, msg, told) in [
        // As with the original, unless everybody has a clock.
        (
            "null",
            "type: 'play', time: 60400, timed: true",
            &only_plays,
        ),
        ("'A'", "type: 'play', time: 60400, timed: true", &jumps),
        ("'A'", "type: 'play', time: 60250, timed: true", &only_plays),
        // Nobody knows how old it is.
        ("'A'", "type: 'play', time: 60400", &only_plays),
    ] {
        room.guest_does(&format!(
            "{{type:'status', connected:true, members:['A','B'], me:'B', rsClock:{clock}}}"
        ))
        .await;
        room.guest_does("{type: 'pause', time: 60000}").await;
        room.told().await;
        room.guest_does(&format!("{{{msg}}}")).await;
        assert_eq!(&room.told().await, told, "{msg}");
        // It plays now, so a jump would be seen.
        room.guest_does("{type: 'play', time: 60900, timed: true}")
            .await;
        assert_eq!(room.told().await, NOTHING, "{msg}");
    }
    // After a wait the speed does the rest at once.
    room.guest_does("{type: 'pause', time: 60000}").await;
    room.told().await;
    room.guest_does("{type: 'go', time: 60250, exact: true, timed: true}")
        .await;
    let both = format!(r#"[{plays},["mpv-set-prop","speed",1.025]]"#);
    assert_eq!(room.told().await, both);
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
            room.starts_over().await;
        }
        // Two guests, one on each side, are twice as far from each other.
        for gap in [40, -40] {
            assert_eq!(room.host_is(gap).await, NOTHING, "{gap}");
            assert_eq!(room.starts_over().await, NOTHING, "{gap}");
        }
        for (gap, ours) in [(60, "1.006"), (-60, "0.994")] {
            assert_eq!(room.host_is(gap).await, speed(ours), "{gap}");
            assert_eq!(room.starts_over().await, speed("1"), "{gap}");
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

/// mpv tells where the film is with every picture, and it goes on in between.
#[tokio::test]
async fn a_film_is_further_than_its_last_picture() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    let time = "window.__wt.state().time";
    room.page.run("skip(30)").await;
    assert_eq!(room.page.run(time).await, "60030");
    assert_eq!(room.host_is(30 + 35).await, NOTHING);
    // No picture for so long: it may have stopped.
    room.page.run("skip(5000)").await;
    assert_eq!(room.page.run(time).await, "60100");
    room.page.run("player.tell('time-pos', 65)").await;
    for stop in ["pause", "seeking", "paused-for-cache"] {
        let js = format!("player.tell('{stop}', true); skip(30); {time}");
        assert_eq!(room.page.run(&js).await, "65000", "{stop}");
        let js = format!("player.tell('{stop}', false); {time}");
        assert_eq!(room.page.run(&js).await, "65000", "{stop}");
    }
    room.page.run("person('mpv-set-prop', 'speed', 2)").await;
    assert_eq!(
        room.page.run(&format!("skip(30); {time}")).await,
        "65060",
        "twice as fast"
    );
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
        // What the host said before is over.
        assert_eq!(room.host_is(500).await, speed("1.05"));
        room.guest_does(&format!(
            "{{type: '{kind}', time: 60500, paused: false, timed: true}}"
        ))
        .await;
        assert_eq!(room.told().await, speed("1"), "{kind}");
    }
    // Nor does it follow a host whose messages say no longer when they were said.
    assert_eq!(room.host_is(500).await, speed("1.05"));
    assert_eq!(room.host_says(450, "timed: false").await, speed("1"));
}

#[tokio::test]
async fn a_plan_that_works_is_not_changed() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    assert_eq!(room.host_is(500).await, speed("1.05"));
    // A quarter of a second is closed after five seconds, as measured by somebody who is not exact.
    room.plays_on(5000, 5250).await;
    assert_eq!(room.host_is(250 - 30).await, NOTHING);
    // It lost time on the way.
    room.plays_on(2000, 1800).await;
    assert_eq!(room.host_is(220 + 200).await, speed("1.042"));
    // All of it at once.
    room.plays_on(1000, 1420).await;
    assert_eq!(room.host_is(420 - 420).await, speed("1"));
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

        room.starts_over().await;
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

/// Its computer is slow, or its clock is. The two stay together for as long as that lasts, and what it says may be a little wrong.
#[tokio::test]
async fn a_host_that_is_a_little_faster_is_followed() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    for (faster, wrong, most) in [
        (1.014, 29.0, 160.0),
        (0.986, 29.0, 160.0),
        (1.04, 0.0, 410.0),
    ] {
        room.starts_over().await;
        let mut gap: f64 = 0.0;
        for message in 0..30 {
            assert!(gap.abs() < most, "{faster}: {gap} at {message}");
            let wrong = if message % 2 == 0 { wrong } else { -wrong };
            room.host_is((gap + wrong) as i32).await;
            let ours: f64 = room.page.run("page.speed").await.parse().unwrap();
            room.plays_on(5000, (5000.0 * ours) as u32).await;
            gap += 5000.0 * (faster - ours);
        }
        // Nothing more comes from it.
        room.host_is(gap as i32).await;
        assert_ne!(room.page.run("page.speed").await, "1", "{faster}");
        assert_eq!(room.plays_on(11_000, 11_000).await, speed("1"), "{faster}");
    }
}

/// The time of day is not for measuring how long something takes: somebody sets it, or the computer does.
#[tokio::test]
async fn a_clock_that_is_set_changes_nothing() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    for hours in [-1, 1] {
        assert_eq!(room.host_is(500).await, speed("1.05"));
        let set = format!("set_clock({hours} * 3600000)");
        room.page.run(&set).await;
        assert_eq!(room.plays_on(4900, 5150).await, NOTHING, "{hours}");
        assert_eq!(room.host_is(250).await, NOTHING, "{hours}");
        assert_eq!(room.plays_on(5200, 5450).await, speed("1"), "{hours}");

        room.page
            .run("person('mpv-set-prop', 'time-pos', 60)")
            .await;
        room.page.run(&set).await;
        room.told().await;
        assert_eq!(room.host_is(500).await, NOTHING, "{hours}");
        room.plays_on(11_600, 11_600).await;
    }
}

/// Stremio's own player takes a moment for everything.
#[tokio::test]
async fn a_player_that_answers_late_changes_nothing() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    room.page
        .run(
            "window.heard = []; player.late = 30; chrome.webview.addEventListener('message', \
             e => { const [, prop] = JSON.parse(e.data).args; if (prop.name === 'speed') heard.push(prop.data); })",
        )
        .await;
    assert_eq!(room.host_is(500).await, speed("1.05"));
    // It chose before the player told of ours.
    room.page.run("person('mpv-set-prop', 'speed', 1.25)").await;
    room.page.until("player.props.speed === 1.25").await;
    assert_eq!(room.page.run("heard").await, "[1.25]");
    room.told().await;
    room.plays_on(5000, 6250).await;
    assert_eq!(room.host_is(500).await, speed("1.3"));
    room.page.until("player.props.speed === 1.3").await;
    room.guest_does("{type: 'pause', time: 0}").await;
    room.page.until("player.props.pause").await;
    room.page.until("page.speed === 1.25").await;
    assert_eq!(room.page.run("heard").await, "[1.25,1.25]");
}

/// mpv answers when it comes to it, sometimes twice, and not at all for a speed that did not last.
#[tokio::test]
async fn what_mpv_answers_does_not_tell_whose_speed_it_is() {
    for mut room in Room::both().await {
        room.at_one_minute().await;
        room.page
            .run(
                "window.heard = []; chrome.webview.addEventListener('message', \
                 e => { const [, prop] = JSON.parse(e.data).args; if (prop.name === 'speed') heard.push(prop.data); }); \
                 player.busy = true; person('mpv-set-prop', 'speed', 1.25); person('mpv-set-prop', 'speed', 1.5)",
            )
            .await;
        room.told().await;
        assert_eq!(room.host_is(500).await, speed("1.55"));
        // On its way a number may lose a digit.
        room.page
            .run("player.busy = false; for (const v of [1.2499999, 1.55, 1.5499999]) player.tell('speed', v)")
            .await;
        assert_eq!(room.page.run("heard").await, "[1.2499999]");
        room.guest_does("{type: 'pause', time: 60000}").await;
        room.page.until("page.speed === 1.5").await;
        assert_eq!(room.page.run("heard").await, "[1.2499999,1.5]");
    }
}

/// mpv says something with every picture, unless something is wrong with it.
#[tokio::test]
async fn a_player_that_says_nothing_more_goes_back_to_its_speed() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    assert_eq!(room.host_is(500).await, speed("1.05"));
    room.page.run("skip(10001)").await;
    room.page.until("page.speed === 1").await;
    assert_eq!(room.told().await, speed("1"));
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
            ("person('mpv-command', 'stop')", 1),
            ("location.reload()", 0),
            ("window.__wt.quiet()", 0),
            // Now the others follow this film.
            ("window.__wt.onNode({type: 'status', host: true})", 0),
        ] {
            assert_eq!(room.host_is(500).await, speed("1.05"), "{end}");
            room.page.run(end).await;
            let told = room.told().await;
            assert!(told.contains(r#"["mpv-set-prop","speed",1]"#), "{end}");
            assert!(told.matches("mpv-").count() <= others + 1, "{end}: {told}");
            assert_eq!(room.page.run("page.speed").await, "1", "{end}");
            // As it was.
            if !end.contains("reload") && !end.contains("quiet") {
                room.page
                    .run(&format!(
                        "location.hash = '{FILM}'; person('mpv-set-prop', 'time-pos', 60)"
                    ))
                    .await;
                // Stremio opens a film again when the person comes back to it, and without that the page waits for the next film.
                if end.contains("'#/'") {
                    room.play(FILM).await;
                }
                room.page
                    .run("for (const p of ['pause', 'seeking', 'paused-for-cache']) player.tell(p, false)")
                    .await;
                room.page.until("(skip(60000), window.__wt.state())").await;
                room.page.run("player.tell('time-pos', 60)").await;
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

/// Our script is still in the page, but Stremio hears what it would without it.
#[tokio::test]
async fn without_our_program_stremio_hears_of_its_own_speeds() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    room.page
        .run(
            "window.heard = []; player.late = 30; chrome.webview.addEventListener('message', \
             e => { const [, prop] = JSON.parse(e.data).args; if (prop.name === 'speed') heard.push(prop.data); })",
        )
        .await;
    assert_eq!(room.host_is(500).await, speed("1.05"));
    room.page
        .run("window.__wt.quiet(); person('mpv-set-prop', 'speed', 1.25)")
        .await;
    room.page.until("player.props.speed === 1.25").await;
    assert_eq!(room.page.run("heard").await, "[1,1.25]");
}

#[tokio::test]
async fn only_the_acknowledgement_of_my_latest_action_counts() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    room.guest_does("{type:'status', connected:true, members:['A','B'], me:'B', rsClock:'A'}")
        .await;
    let mut last = 0;
    for seconds in [60, 90] {
        room.page
            .run(&format!("person('mpv-set-prop', 'time-pos', {seconds})"))
            .await;
        let msg = room.says("seek").await;
        let number = msg.get("rsClock").unwrap().to_f64().unwrap() as i64;
        assert!(number > last);
        room.told().await;
        let update = |n| format!("timed:true, force:true, rsClock:{{heard:{{B:{n}, A:{number}}}}}");
        if last == 0 {
            room.plays_on(20000, 20000).await;
        }
        assert_eq!(room.host_says(500, &update(last)).await, NOTHING);
        assert_eq!(room.host_says(500, &update(number)).await, speed("1.05"));
        last = number;
    }
}

#[tokio::test]
async fn the_host_answers_only_after_applying_a_guests_change() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    room.guest_does(
        "{type:'status', connected:true, host:true, members:['A','B'], me:'A', rsClock:'A'}",
    )
    .await;
    room.guest_does("{type:'pause', time:60200, from:'B', rsClock:4}")
        .await;
    let reply = room.says("rs-applied").await;
    assert_eq!(reply.str("from"), Some("B"));
    assert_eq!(reply.get("number").unwrap().to_f64().unwrap(), 4.0);
    assert_eq!(room.eval("window.__wt.state().paused").await, "true");
}

#[tokio::test]
async fn whoever_is_ahead_stands_until_the_others_are_there() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    room.guest_does("{type:'status', connected:true, members:['A','B'], me:'B', rsClock:'A'}")
        .await;
    // In 200 ms the film of the others is so many ms before where ours is now.
    let meet = |before| {
        format!(
            "{{type:'rs-clock', what:'meet', hash:location.hash, time:player.props['time-pos'] * 1000 - {before}, \
              rsClock:{{lead:200, trip:100}}}}"
        )
    };
    let [stands, plays] = [true, false].map(|p| format!(r#"[["mpv-set-prop","pause",{p}]]"#));

    room.guest_does(&meet(100)).await;
    assert_eq!(room.told().await, stands);
    // Somebody else is further behind.
    room.guest_does(&meet(400)).await;
    assert_eq!(room.told().await, NOTHING);
    room.silence().await;
    // Whoever asks hears where the room is, not where this film stands.
    room.page.run("skip(500)").await;
    assert_eq!(room.eval("window.__wt.state().paused").await, "false");
    assert_eq!(room.eval("window.__wt.state().time").await, "59900");
    room.page.until("player.log.length").await;
    assert_eq!(room.told().await, plays);

    // By itself it does that too, but not again and again, nor if it may be the clocks.
    for (played, doubt, does) in [
        (5000, 100, speed("0.96")),
        (60000, 500, speed("0.96")),
        (5000, 100, stands.clone()),
    ] {
        room.starts_over().await;
        room.plays_on(played, played).await;
        let mut told = String::new();
        for _ in 0..3 {
            told = room
                .host_says(-400, &format!("timed: true, doubt: {doubt}"))
                .await;
        }
        assert_eq!(told, does, "{doubt}");
    }

    // What a person does ends it at once.
    room.starts_over().await;
    room.plays_on(60000, 60000).await;
    room.guest_does(&meet(400)).await;
    assert_eq!(room.told().await, stands);
    room.starts_over().await;
    assert_eq!(room.page.run("player.props.pause").await, "false");
}

#[tokio::test]
async fn a_pause_just_before_a_start_is_not_undone_by_it() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    room.guest_does("{type:'status', connected:true, members:['A','B'], me:'B', rsClock:'A'}")
        .await;
    room.page.run("person('mpv-set-prop', 'pause', true)").await;
    room.says("pause").await;
    room.guest_does("{type:'go', time:60000, receivedAt:Date.now(), rsClock:{lead:200, trip:100}}")
        .await;
    room.told().await;
    // The host says what was planned, and then that it has heard of the pause.
    for (before, more) in [(-200, "force:true"), (0, "force:true, paused:true")] {
        assert_eq!(room.host_says(before, more).await, NOTHING);
    }
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    assert_eq!(room.page.run("player.props.pause").await, "true");
}

#[tokio::test]
async fn a_guest_waits_for_the_host_without_lining_up_by_its_paused_sync() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    room.guest_does("{type:'status', connected:true, members:['A','B'], me:'B', rsClock:'A'}")
        .await;
    room.guest_does("{type:'wait', names:['A'], mine:false}")
        .await;
    assert_eq!(room.told().await, r#"[["mpv-set-prop","pause",true]]"#);
    // The host ran out of data two seconds behind us. Only the line-up may take us back there.
    for force in [false, true] {
        let sync = format!("timed:true, paused:true, force:{force}, rsClock:{{heard:{{}}}}");
        assert_eq!(room.host_says(-2000, &sync).await, NOTHING);
    }
    room.guest_does("{type:'rs-clock', what:'prepare', id:1, time:58000}")
        .await;
    assert_eq!(room.told().await, r#"[["mpv-set-prop","time-pos",58]]"#);
}

#[tokio::test]
async fn a_wait_that_ended_while_nobody_could_tell_is_over() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    let status = async |room: &mut Room, clock: &str| {
        let status = "type:'status', connected:true, members:['A','B'], me:'B'";
        room.guest_does(&format!("{{{status}, rsClock:{clock}}}"))
            .await;
    };
    status(&mut room, "'A'").await;
    room.guest_does("{type:'wait', names:['A'], mine:false}")
        .await;
    room.told().await;
    for (waits, told) in [
        (true, NOTHING),
        (false, r#"[["mpv-set-prop","pause",false]]"#),
    ] {
        status(&mut room, "null").await;
        status(&mut room, &format!("'A', waits:{waits}")).await;
        assert_eq!(room.host_says(0, "force:true").await, told, "{waits}");
    }
}

/// For a common start and for others who load the film is paused, also of whoever is not waited for. The room must not hear that they have loaded.
#[tokio::test]
async fn a_common_start_does_not_end_a_stall() {
    for mut room in Room::both().await {
        room.at_one_minute().await;
        room.guest_does(
            "{type:'status', connected:true, members:['A','B','C'], me:'B', rsClock:'A'}",
        )
        .await;
        room.page.run("player.tell('paused-for-cache', true)").await;
        assert_eq!(room.says_of_loading(1000).await, ["true"]);
        for (what, still) in [
            // The host no longer waits for us, but for somebody else.
            ("{type:'wait', names:['C'], mine:false}", "true"),
            (
                "{type:'rs-clock', what:'prepare', id:1, time:60000}",
                "true",
            ),
            (
                "{type:'go', time:60000, rsClock:{lead:200, trip:100}}",
                "false",
            ),
        ] {
            room.guest_does(what).await;
            assert!(room.says_of_loading(3000).await.is_empty(), "{what}");
            assert_eq!(room.page.run("player.props.pause").await, still);
        }
        room.page
            .run("player.tell('paused-for-cache', false)")
            .await;
        assert_eq!(room.says_of_loading(0).await, ["false"]);
    }
}
