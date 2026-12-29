//! What each message does on its way through, but for the subjects that have a file of their own.

use wt_ports::SessionEvent;

use crate::harness::*;

#[tokio::test(start_paused = true)]
async fn playback_from_the_room_reaches_the_page_as_it_came() {
    let mut me = Someone::guest().await;
    for msg in [
        r##"{"type":"open","private":true,"hash":"#/player/s/a/movie/tt1","v5":"#/player/x","from":"Hote"}"##,
        r##"{"type":"play","time":1000.5,"hash":"#/player/a","from":"Hote"}"##,
        r##"{"type":"pause","time":"2000","hash":"#/player/a","from":"Hote"}"##,
        r##"{"type":"seek","time":3000,"paused":false,"from":"Hote"}"##,
        r##"{"hash":"#/player/a","paused":false,"time":1,"length":2,"type":"sync","force":false,"from":"Hote"}"##,
        r##"{"hash":"#/player/a","paused":false,"time":1,"length":2,"type":"sync","force":true,"from":"Hote"}"##,
        r##"{"type":"go","paused":true,"from":"Hote"}"##,
        r##"{"type":"une-nouveaute","a":[1,{"b":null}],"from":"Hote"}"##,
    ] {
        me.server.say(&[msg]);
        let shown = now(me.log.recv()).await.unwrap();
        assert!(shown.contains(r#","receivedAt":"#), "{shown}");
        assert_eq!(without_received_at(&shown), msg);
    }
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_time_that_is_no_number_only_matters_where_the_original_reads_it() {
    let mut me = Someone::guest().await;
    let sync = r#"{"type":"sync","time":"tard","force":false,"from":"Hote"}"#;
    me.server.say(&[
        r#"{"type":"sync","time":"tard","force":true,"from":"Hote"}"#,
        r#"{"type":"play","time":{},"from":"Hote"}"#,
        sync,
    ]);
    assert_eq!(me.shown().await, sync);
    me.page_says(r#"{"type":"seek","time":"tard"}"#);
    me.page_says(r#"{"type":"open","time":"tard","hash":"x"}"#);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn playback_from_our_page_is_posted_as_it_came() {
    for host in [true, false] {
        let mut me = if host {
            Someone::host_of(&["Hote"]).await
        } else {
            Someone::guest().await
        };
        for msg in [
            r##"{"type":"open","private":false,"hash":"#/detail/x","v5":null}"##,
            r##"{"type":"play","time":1000.5,"hash":"#/player/a"}"##,
            r##"{"type":"pause","time":2000,"hash":"#/player/a"}"##,
            r##"{"type":"seek","time":3000,"paused":true,"hash":"#/player/a"}"##,
            r##"{"type":"need-sync"}"##,
        ] {
            me.page_says(msg);
            assert_eq!(me.posted().await, msg);
        }
        me.nothing_more().await;
    }
}

#[tokio::test(start_paused = true)]
async fn what_only_concerns_us_is_not_posted() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    for msg in [
        r#"{"type":"debug","text":"bonjour"}"#,
        r#"{"type":"panel","open":true}"#,
        r#"{"type":"sync","time":1}"#,
        r#"{"type":"wait","names":["Invite"]}"#,
        r#"{"type":"go"}"#,
        r#"{"type":"inconnu"}"#,
        r#"{"text":"sans type"}"#,
    ] {
        me.page_says(msg);
    }
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_host_answers_need_sync_with_its_position() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    // Nothing plays: no answer.
    me.server.say(&[r#"{"type":"need-sync","from":"Invite"}"#]);
    assert_eq!(me.shown().await, "?state");
    me.nothing_more().await;

    *me.page.state.lock().unwrap() =
        Some(r##"{"hash":"#/player/a","paused":true,"time":12.25,"length":0}"##.to_owned());
    me.server.say(&[r#"{"type":"need-sync","from":"Invite"}"#]);
    assert_eq!(me.shown().await, "?state");
    assert_eq!(
        me.posted().await,
        r##"{"hash":"#/player/a","paused":true,"time":12.25,"length":0,"type":"sync","force":true}"##
    );
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_guest_does_not_answer_need_sync() {
    let mut me = Someone::guest().await;
    *me.page.state.lock().unwrap() = Some(r#"{"paused":true,"time":12}"#.to_owned());
    me.server.say(&[r#"{"type":"need-sync","from":"Zoe"}"#]);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn people_come_and_go() {
    let mut me = Someone::guest().await;
    let status = |members: &str| {
        format!(
            r#"{{"type":"status","room":"ABC123","connected":true,"members":[{members}],"admin":false,"host":false}}"#
        )
    };
    me.server.say(&[
        r#"{"type":"presence","event":"join","who":"Zoé","members":["Hote","Invite","Zoé"]}"#,
    ]);
    assert_eq!(me.shown().await, status(r#""Hote","Invite","Zoé""#));
    assert_eq!(
        me.shown().await,
        r#"{"type":"toast","text":"Zoé a rejoint le salon"}"#
    );
    // A newcomer learns which Stremio we use; host controls are the host's to tell.
    assert_eq!(me.posted().await, r#"{"type":"info","shell":"5"}"#);
    assert_eq!(me.event().await, SessionEvent::State);
    assert_eq!(me.session.state().members, ["Hote", "Invite", "Zoé"]);
    assert_eq!(me.port.members(), ["Hote", "Invite", "Zoé"]);

    me.server
        .say(&[r#"{"type":"presence","event":"leave","who":"Zoé","members":["Hote","Invite"]}"#]);
    assert_eq!(me.shown().await, status(r#""Hote","Invite""#));
    assert_eq!(
        me.shown().await,
        r#"{"type":"toast","text":"Zoé est parti"}"#
    );
    assert_eq!(me.session.state().members, ["Hote", "Invite"]);

    // Ourselves: coming back says nothing, being dropped by the relay does.
    me.server.say(&[
        r#"{"type":"presence","event":"join","who":"Invite","members":["Hote","Invite"]}"#,
        r#"{"type":"presence","event":"leave","who":"Invite","members":["Hote"]}"#,
    ]);
    assert_eq!(me.shown().await, status(r#""Hote","Invite""#));
    assert_eq!(me.shown().await, status(r#""Hote""#));
    assert_eq!(
        me.shown().await,
        r#"{"type":"toast","text":"Invite est parti"}"#
    );

    // Somebody in the room made this one up.
    me.server.say(&[
        r#"{"type":"presence","event":"leave","who":"Hote","members":["Zoé"],"from":"Zoé"}"#,
    ]);
    me.nothing_more().await;
    assert_eq!(me.session.state().members, ["Hote"]);
}

// ---- Which Stremio ----

#[tokio::test(start_paused = true)]
async fn another_stremio_is_warned_about_once_until_they_leave() {
    let mut me = Someone::guest().await;
    let info = |shell: &str| format!(r#"{{"type":"info","shell":"{shell}","from":"Zoe"}}"#);
    // The same family, an unknown one, or our own echo: no warning.
    me.server.say(&[
        &info("web"),
        &info("5"),
        &info("6"),
        r#"{"type":"info","shell":"4","from":"Invite"}"#,
    ]);
    me.nothing_more().await;
    let shells = me.session.state().shells;
    assert_eq!(shells["Zoe"], "5");
    assert_eq!(shells["Invite"], "5");

    me.server
        .say(&[&info("4"), &info("4"), &info("web"), &info("4")]);
    let warning = me.shown().await;
    assert!(
        warning.starts_with(
            r#"{"type":"chat","from":"StremioWT","mine":false,"text":"Zoe utilise Stremio 4 et toi Stremio 5 : "#
        ),
        "{warning}"
    );
    match me.news().await {
        SessionEvent::Chat(line) => assert!(line.system && !line.mine && line.gif.is_none()),
        other => panic!("{other:?}"),
    }
    assert_eq!(me.session.state().shells["Zoe"], "4");
    me.nothing_more().await;

    me.server.say(&[
        r#"{"type":"presence","event":"leave","who":"Zoe","members":["Hote","Invite"]}"#,
        &info("4"),
    ]);
    for _ in 0..2 {
        me.shown().await;
    }
    assert!(me.shown().await.contains("Zoe utilise Stremio 4"));
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn someone_who_left_has_no_stremio_any_more() {
    let mut me = Someone::guest().await;
    me.server.say(&[
        r#"{"type":"info","shell":"web","from":"Zoe"}"#,
        r#"{"type":"presence","event":"leave","who":"Zoe","members":["Hote","Invite"]}"#,
    ]);
    for _ in 0..2 {
        me.shown().await;
    }
    assert!(!me.session.state().shells.contains_key("Zoe"));
}

// ---- Films ----

#[tokio::test(start_paused = true)]
async fn a_film_watched_to_the_end_reaches_the_app_and_the_roulette() {
    let mut me = Someone::guest().await;
    me.page_says(r#"{"type":"watched","kind":"movie","imdb":"tt1"}"#);
    me.page_says(r#"{"type":"watched","imdb":"tt2"}"#);
    me.page_says(r#"{"type":"watched","kind":"series","imdb":"tt3","season":1,"episode":2}"#);
    me.page_says(r#"{"type":"watched","kind":"movie"}"#);
    for imdb in ["tt1", "tt2"] {
        let finished = SessionEvent::FilmFinished {
            imdb: imdb.to_owned(),
        };
        assert_eq!(me.news().await, finished);
        assert_eq!(
            now(me.roulette.recv()).await.unwrap(),
            format!("watched {imdb}")
        );
    }
    me.nothing_more().await;
    assert!(me.roulette.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn ratings_are_shared_and_averaged() {
    let mut me = Someone::guest().await;
    let heard = |who: &str, title: &str, rating, average| SessionEvent::Rating {
        who: who.to_owned(),
        title: title.to_owned(),
        rating,
        average,
    };
    me.session.share_rating("tt1", "Le Film", 0.0);
    me.session.share_rating("tt1", "Le Film", 4.5);
    assert_eq!(
        me.posted().await,
        r#"{"type":"rating","imdb":"tt1","title":"Le Film","rating":4.5}"#
    );
    assert_eq!(me.news().await, heard("Invite", "Le Film", 4.5, None));

    me.server.say(&[
        r#"{"type":"rating","imdb":"tt1","title":"Le Film","rating":3,"from":"Hote"}"#,
        r#"{"type":"rating","imdb":"tt1","title":"Le Film","rating":99,"from":"Zoe"}"#,
        r#"{"type":"rating","imdb":"tt9","rating":-1,"from":"Zoe"}"#,
        r#"{"type":"rating","title":"Sans film","rating":3,"from":"Zoe"}"#,
        r#"{"type":"rating","imdb":"tt1","from":"Zoe"}"#,
    ]);
    // 3.75 to the nearest half is a tie, which goes to the even one.
    for (shown, event) in [
        (
            "Hote a noté Le Film : ★★★",
            heard("Hote", "Le Film", 3.0, Some(4.0)),
        ),
        (
            "Zoe a noté Le Film : ★★★★★",
            heard("Zoe", "Le Film", 5.0, Some(4.0)),
        ),
        ("Zoe a noté tt9 : ½", heard("Zoe", "tt9", 0.5, None)),
    ] {
        assert_eq!(
            me.shown().await,
            format!(r#"{{"type":"toast","text":"{shown}"}}"#)
        );
        assert_eq!(me.news().await, event);
    }

    // Changing one's mind replaces the rating.
    me.server
        .say(&[r#"{"type":"rating","imdb":"tt1","title":"Le Film","rating":1,"from":"Zoe"}"#]);
    me.shown().await;
    assert_eq!(me.news().await, heard("Zoe", "Le Film", 1.0, Some(3.0)));
    me.nothing_more().await;
}

/// Stremio hangs, and someone says 24 MB meanwhile.
#[tokio::test(start_paused = true)]
async fn a_page_that_does_not_keep_up_misses_messages() {
    let mut me = Someone::guest().await;
    let page = me.page.clone();
    let frozen = page.frozen.lock().await;
    let long = format!(r#"{{"type":"x","t":"{}","from":"Hote"}}"#, "<".repeat(8000));
    me.server.say(&[long.as_str(); 500]);
    me.server
        .say(&[r#"{"type":"chat","text":"ça va ?","from":"Hote"}"#]);
    me.news().await;
    drop(frozen);
    me.server
        .say(&[r#"{"type":"play","time":1,"from":"Hote"}"#]);
    let mut long = 0;
    loop {
        match me.shown().await {
            shown if shown.contains(r#""play""#) => break,
            shown => long += usize::from(shown.contains(r#""x""#)),
        }
    }
    assert!((300..400).contains(&long), "{long}");
}

/// More than may wait for the page, so that not even an `open` has space.
fn too_much() -> Vec<String> {
    let long = format!(r#"{{"type":"x","t":"{}","from":"Hote"}}"#, "<".repeat(8000));
    let short = r#"{"type":"x","from":"Hote"}"#.to_owned();
    [vec![long; 500], vec![short; 1000]].concat()
}

/// Everything the page is given but the `x`.
async fn shown_until(me: &mut Someone, end: &str) -> Vec<String> {
    let mut all = Vec::new();
    while all.last().is_none_or(|last| last != end) {
        let shown = me.shown().await;
        if !shown.contains(r#""x""#) {
            all.push(shown);
        }
    }
    all
}

/// It catches up without ever having been away, so nothing else says again which film it is and that the wait is over.
#[tokio::test(start_paused = true)]
async fn a_page_that_catches_up_hears_what_there_was_no_space_for() {
    let wait = |name| format!(r#"{{"type":"wait","names":["{name}"],"progress":{{}}}}"#);
    let shown = r#"{"type":"wait","names":["Cleo"],"mine":false,"progress":{}}"#;
    let open = |n| format!(r##"{{"type":"open","hash":"#/player/s/a/k/{n}","from":"Hote"}}"##);
    let go = r#"{"type":"go","paused":false,"time":5,"exact":true,"from":"Hote"}"#;
    let chat = r#"{"type":"chat","text":"ça va ?","from":"Hote"}"#;
    let mut me = Someone::guest().await;
    *me.page.trip.lock().unwrap() = secs(1.0);
    let too_much = too_much();
    let too_much: Vec<_> = too_much.iter().map(String::as_str).collect();
    me.server.say(&too_much);
    me.server.say(&[&open(1), go, &open(2), &wait("Bea"), chat]);
    me.news().await;

    // One of the long ones is over, and the next `wait` has space. What comes after it has none again, and must stay behind.
    pass(secs(1.0)).await;
    me.server.say(&[&wait("Cleo")]);
    me.server.say(&too_much[500..]);
    me.server.say(&[go, chat]);
    me.news().await;
    *me.page.trip.lock().unwrap() = std::time::Duration::ZERO;
    pass(secs(1.0)).await;
    assert_eq!(shown_until(&mut me, go).await, [&open(2), shown, go]);
    me.nothing_more().await;
}

/// Stremio hangs, and someone asks a hundred times where the host is.
#[tokio::test(start_paused = true)]
async fn a_page_that_does_not_keep_up_is_not_asked_without_end() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    *me.page.state.lock().unwrap() = Some(r#"{"paused":true,"time":12}"#.to_owned());
    let page = me.page.clone();
    let frozen = page.frozen.lock().await;
    me.server
        .say(&[r#"{"type":"need-sync","from":"Invite"}"#; 100]);
    me.server
        .say(&[r#"{"type":"chat","text":"t'es où ?","from":"Invite"}"#]);
    me.news().await;
    drop(frozen);
    let sync = r#"{"paused":true,"time":12,"type":"sync","force":true}"#;
    for _ in 0..20 {
        assert_eq!(me.shown().await, "?state");
        assert_eq!(me.posted().await, sync);
    }
    assert!(me.shown().await.contains(r#""chat""#));
    // The last ones may have asked because of what the room did meanwhile.
    assert_eq!(me.shown().await, "?state");
    assert_eq!(me.posted().await, sync);
    me.nothing_more().await;

    // And once it answers again, so does the host.
    me.server.say(&[r#"{"type":"need-sync","from":"Invite"}"#]);
    assert_eq!(me.shown().await, "?state");
    assert_eq!(me.posted().await, sync);
}

/// A `pause` that comes after a newer film would open the old one again, and no `sync` puts that right.
#[tokio::test(start_paused = true)]
async fn what_found_space_is_heard_before_a_newer_film_that_found_none() {
    // One that never finds space, as it is longer than any that did.
    let open = |n| {
        let long = "<".repeat(16_000);
        format!(r##"{{"type":"open","hash":"#/player/s/a/k/{n}","t":"{long}","from":"Hote"}}"##)
    };
    let pause = r##"{"type":"pause","time":1,"hash":"#/player/s/a/k/1","from":"Hote"}"##;
    let chat = r#"{"type":"chat","text":"ça va ?","from":"Hote"}"#;
    let mut me = Someone::guest().await;
    let page = me.page.clone();
    let hangs = page.frozen.lock().await;
    let too_much = too_much();
    let too_much: Vec<_> = too_much[..500].iter().map(String::as_str).collect();
    me.server.say(&too_much);
    me.server.say(&[&open(1), pause, &open(2), chat]);
    me.news().await;
    drop(hangs);
    assert_eq!(shown_until(&mut me, &open(2)).await, [pause, &open(2)]);
    assert!(me.shown().await.contains(r#""chat""#));
    me.nothing_more().await;
}
