//! Stremio closing, coming back, or only reloading its page.

use std::time::Duration;

use wt_ports::SessionEvent;

use crate::harness::*;

const CLOSED: &str =
    r#"{"type":"chat","text":"⚠ Mon Stremio s'est fermé, je le relance…","gif":null}"#;
const BACK: &str = r#"{"type":"chat","text":"✓ Mon Stremio est relancé, je reprends.","gif":null}"#;

#[tokio::test(start_paused = true)]
async fn the_room_hears_that_stremio_closed_and_came_back() {
    for host in [false, true] {
        let mut me = if host {
            Someone::host_of(&["Hote", "Invite"]).await
        } else {
            Someone::guest().await
        };
        me.detach(true);
        assert_eq!(me.posted().await, CLOSED);
        match me.event().await {
            SessionEvent::Chat(line) => assert!(line.mine && !line.system),
            other => panic!("{other:?}"),
        }
        assert_eq!(me.event().await, SessionEvent::State);
        assert!(me.session.state().stremio_down);
        assert!(me.session.state().connected, "still in the room");
        // The link may say so again while it looks for Stremio.
        me.detach(true);
        // What the room says meanwhile is lost for the page.
        me.server
            .say(&[r#"{"type":"play","time":1,"from":"Hote"}"#]);
        pass(secs(1.0)).await;
        assert!(me.log.try_recv().is_err());

        me.attach();
        assert_eq!(
            me.shown().await,
            format!(
                r#"{{"type":"status","room":"ABC123","connected":true,"members":["Hote","Invite"],"admin":false,"host":{host}}}"#
            )
        );
        assert_eq!(me.posted().await, BACK);
        let shown = me.shown().await;
        assert!(shown.starts_with(r#"{"type":"chat","from":"toi","mine":true,"text":"✓"#));
        if !host {
            assert_eq!(me.posted().await, r#"{"type":"need-sync"}"#);
        }
        assert!(!me.session.state().stremio_down);
        me.nothing_more().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_page_that_reloads_is_told_the_status_and_nobody_else_anything() {
    let mut me = Someone::guest().await;
    me.detach(false);
    settle().await;
    assert!(!me.session.state().stremio_down);
    me.attach();
    assert!(me.shown().await.starts_with(r#"{"type":"status""#));
    me.nothing_more().await;
}

/// Nothing says it again later: a `sync` is only about the position.
#[tokio::test(start_paused = true)]
async fn what_the_room_opens_meanwhile_is_opened_when_the_page_is_back() {
    for closed in [false, true] {
        let mut me = Someone::guest().await;
        me.detach(closed);
        if closed {
            assert_eq!(me.posted().await, CLOSED);
        }
        let open = |n| format!(r##"{{"type":"open","hash":"#/player/s/a/k/{n}","from":"Hote"}}"##);
        me.server.say(&[
            &open(1),
            &open(2),
            r#"{"type":"pause","time":1,"from":"Hote"}"#,
        ]);
        pass(secs(1.0)).await;
        assert!(me.log.try_recv().is_err());

        me.attach();
        assert!(me.shown().await.starts_with(r#"{"type":"status""#));
        assert_eq!(me.shown().await, open(2));
        if closed {
            assert_eq!(me.posted().await, BACK);
            assert!(me.shown().await.starts_with(r#"{"type":"chat""#));
            assert_eq!(me.posted().await, r#"{"type":"need-sync"}"#);
        }
        me.nothing_more().await;

        // Once is enough.
        me.detach(false);
        me.attach();
        assert!(me.shown().await.starts_with(r#"{"type":"status""#));
        me.nothing_more().await;
    }
}

/// A page that hears an old `wait` after the `go` stays paused, and one that hears the `go` twice jumps back.
#[tokio::test(start_paused = true)]
async fn a_page_that_is_back_hears_only_what_it_has_not_heard() {
    let shown = r#"{"type":"wait","names":["Bea"],"mine":false,"progress":{}}"#;
    let go = r#"{"type":"go","paused":false,"time":5,"exact":true,"from":"Hote"}"#;
    let mut me = Someone::guest().await;
    *me.page.trip.lock().unwrap() = secs(1.0);
    (me.server).say(&[r#"{"type":"wait","names":["Bea"],"progress":{}}"#, go]);
    pass(secs(0.5)).await;
    // While it is hearing the first of them.
    me.detach(false);
    me.attach();
    pass(secs(5.0)).await;
    assert_eq!(me.shown().await, shown);
    assert_eq!(me.shown().await, go);
    assert!(me.shown().await.starts_with(r#"{"type":"status""#));
    *me.page.trip.lock().unwrap() = Duration::ZERO;
    me.nothing_more().await;
}

/// The host's page hangs, and the user starts Stremio again: the episode a guest chose would be forgotten, and the room would
/// wait for the host.
#[tokio::test(start_paused = true)]
async fn a_new_page_hears_what_the_last_one_hung_on() {
    let open = r##"{"type":"open","hash":"#/player/s/a/k/1","from":"Hote"}"##;
    let mut me = Someone::guest().await;
    *me.page.hangs.lock().unwrap() = Some(Vec::new());
    me.server.say(&[open]);
    pass(secs(20.0)).await;
    me.detach(false);
    me.page.is_new();
    me.attach();
    pass(secs(15.0)).await;
    assert!(me.shown().await.starts_with(r#"{"type":"status""#));
    assert_eq!(me.shown().await, open);
    me.nothing_more().await;
}

/// A `go` before the film it is for is lost on it.
#[tokio::test(start_paused = true)]
async fn a_new_page_hears_the_film_before_the_go() {
    let open = r##"{"type":"open","hash":"#/player/s/a/k/1","from":"Hote"}"##;
    let go = r#"{"type":"go","paused":false,"time":5,"exact":true,"from":"Hote"}"#;
    // Both on their own way to the page or, once it was away, on the same. And it hears nothing of the first of them because
    // it goes, or hangs and then goes.
    for (was_away, hangs) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut me = Someone::guest().await;
        *me.page.trip.lock().unwrap() = secs(1.0);
        if was_away {
            me.detach(false);
        }
        me.server.say(&[open, go]);
        pass(secs(0.5)).await;
        if was_away {
            me.attach();
            pass(secs(1.5)).await;
            assert!(me.shown().await.starts_with(r#"{"type":"status""#));
        }
        if hangs {
            *me.page.hangs.lock().unwrap() = Some(Vec::new());
            pass(secs(5.0)).await;
        }
        me.detach(false);
        me.page.is_new();
        me.attach();
        pass(secs(30.0)).await;
        *me.page.trip.lock().unwrap() = Duration::ZERO;
        let mut heard = [me.shown().await, me.shown().await, me.shown().await].to_vec();
        heard.retain(|msg| !msg.contains("status"));
        assert_eq!(heard, [open, go], "{was_away} {hangs}");
        me.nothing_more().await;
    }
}

/// The other way round, the film goes on although it was paused since.
#[tokio::test(start_paused = true)]
async fn a_new_page_hears_the_go_before_what_came_after_it() {
    let open = r##"{"type":"open","hash":"#/player/s/a/k/1","from":"Hote"}"##;
    let go = r#"{"type":"go","paused":false,"time":5,"exact":true,"from":"Hote"}"#;
    let pause = r##"{"type":"pause","time":6,"hash":"#/player/s/a/k/1","from":"Hote"}"##;
    for (was_away, said) in [
        (false, &[go][..]),
        (false, &[open, go]),
        (true, &[open, go]),
    ] {
        let mut me = Someone::guest().await;
        *me.page.trip.lock().unwrap() = secs(1.0);
        if was_away {
            me.detach(false);
        }
        me.server.say(said);
        pass(secs(0.5)).await;
        if was_away {
            me.attach();
            pass(secs(1.5)).await;
        }
        // While the first of them is on its way.
        me.server.say(&[pause]);
        pass(secs(0.1)).await;
        me.detach(false);
        me.page.is_new();
        me.attach();
        pass(secs(30.0)).await;
        let mut heard = Vec::new();
        while let Ok(msg) = me.log.try_recv() {
            heard.push(without_received_at(&readable(&msg)));
        }
        heard.retain(|msg| !msg.contains("status"));
        assert_eq!(heard, [said, &[pause]].concat(), "{was_away} {said:?}");
    }
}

/// It hangs instead, and what it did not answer waits behind the pause. It goes on after a while, or another one takes its
/// place while it is asked to pause, and hears the next thing the room says.
#[tokio::test(start_paused = true)]
async fn after_a_page_that_hung_the_go_comes_before_what_came_after_it() {
    let open = r##"{"type":"open","hash":"#/player/s/a/k/1","from":"Hote"}"##;
    let go = r#"{"type":"go","paused":false,"time":5,"exact":true,"from":"Hote"}"#;
    let pause = r##"{"type":"pause","time":6,"hash":"#/player/s/a/k/1","from":"Hote"}"##;
    let seek = r##"{"type":"seek","time":9,"hash":"#/player/s/a/k/1","from":"Hote"}"##;
    for (is_new, hangs, expected) in [
        (false, 17.0, [open, go, pause, seek]),
        (false, 32.0, [open, go, pause, seek]),
        (true, 17.0, [open, go, pause, seek]),
        (true, 32.0, [open, go, seek, ""]),
    ] {
        let mut me = Someone::guest().await;
        me.detach(false);
        me.server.say(&[open, go]);
        pass(secs(0.5)).await;
        *me.page.hangs.lock().unwrap() = Some(Vec::new());
        me.attach();
        // Behind the `status`, which it does not answer either.
        pass(secs(16.0)).await;
        me.server.say(&[pause, seek]);
        pass(secs(hangs)).await;
        match is_new {
            true => {
                me.detach(false);
                me.page.is_new();
                me.attach();
            }
            false => me.page.goes_on(),
        }
        pass(secs(60.0)).await;
        let mut heard = Vec::new();
        while let Ok(msg) = me.log.try_recv() {
            heard.push(without_received_at(&readable(&msg)));
        }
        heard.retain(|msg| !msg.contains("status"));
        assert_eq!(
            heard.join("\n"),
            expected.join("\n").trim_end(),
            "{is_new} {hangs}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_page_that_was_only_slow_hears_it_once() {
    let go = r#"{"type":"go","paused":false,"time":5,"exact":true,"from":"Hote"}"#;
    let mut me = Someone::guest().await;
    *me.page.hangs.lock().unwrap() = Some(Vec::new());
    me.server.say(&[go]);
    pass(secs(20.0)).await;
    me.page.goes_on();
    assert_eq!(me.shown().await, go);
    // The second time it was said was not answered in time either.
    pass(secs(15.0)).await;
    me.detach(false);
    me.attach();
    assert!(me.shown().await.starts_with(r#"{"type":"status""#));
    me.nothing_more().await;
}

/// What comes after it would wait for each of them.
#[tokio::test(start_paused = true)]
async fn a_hanging_page_that_comes_back_often_has_it_in_the_queue_once() {
    let me = Someone::guest().await;
    *me.page.hangs.lock().unwrap() = Some(Vec::new());
    let go = r#"{"type":"go","paused":false,"time":5,"exact":true,"from":"Hote"}"#;
    me.server.say(&[go]);
    pass(secs(1.0)).await;
    for _ in 0..5 {
        me.detach(false);
        me.attach();
    }
    pass(secs(1.0)).await;
    me.server
        .say(&[r#"{"type":"chat","text":"hi","from":"Hote"}"#]);
    pass(secs(200.0)).await;
    let missed = me.page.hangs.lock().unwrap().take().unwrap();
    let chat = missed.iter().position(|msg| msg.contains("chat")).unwrap();
    let is_go = |msg: &&String| msg.contains(r#""type":"go""#);
    assert_eq!(missed[..chat].iter().filter(is_go).count(), 2);
}

/// The page would stay paused, or go on alone.
#[tokio::test(start_paused = true)]
async fn a_page_that_was_away_waits_and_goes_with_the_room() {
    let wait = r#"{"type":"wait","names":["Bea"],"progress":{}}"#;
    let shown = r#"{"type":"wait","names":["Bea"],"mine":false,"progress":{}}"#;
    let go = r#"{"type":"go","paused":false,"time":5,"exact":true,"from":"Hote"}"#;
    let mut me = Someone::guest().await;
    me.server.say(&[wait]);
    assert_eq!(me.shown().await, shown);
    me.detach(false);
    me.server.say(&[go]);
    pass(secs(1.0)).await;
    me.attach();
    assert!(me.shown().await.starts_with(r#"{"type":"status""#));
    assert_eq!(me.shown().await, go);
    me.nothing_more().await;

    // Of several only how it ended, and after the film it is about.
    let open = r##"{"type":"open","hash":"#/player/s/a/k/1","from":"Hote"}"##;
    me.detach(false);
    me.server.say(&[go, open, wait]);
    pass(secs(1.0)).await;
    me.attach();
    assert!(me.shown().await.starts_with(r#"{"type":"status""#));
    assert_eq!(me.shown().await, open);
    assert_eq!(me.shown().await, shown);
    me.nothing_more().await;
}

/// It is the host's program that says so, but its own page can miss that all the same.
#[tokio::test(start_paused = true)]
async fn the_host_s_page_was_away_when_the_wait_ended() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    me.server
        .say(&[r#"{"type":"buffer","on":true,"from":"Invite"}"#]);
    assert_eq!(me.shown().await, "?state");
    assert!(me.posted().await.starts_with(r#"{"type":"wait""#));
    assert!(me.shown().await.starts_with(r#"{"type":"wait""#));
    me.detach(false);
    me.server
        .say(&[r#"{"type":"buffer","on":false,"time":5,"from":"Invite"}"#]);
    let go = r#"{"type":"go","paused":false,"time":5,"exact":true}"#;
    assert_eq!(me.posted().await, go);
    pass(secs(1.0)).await;
    me.attach();
    assert!(me.shown().await.starts_with(r#"{"type":"status""#));
    assert_eq!(me.shown().await, go);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn closing_before_ever_being_attached_says_nothing() {
    let mut me = Someone::new("Invite", false, false).await;
    me.detach(true);
    settle().await;
    assert!(!me.session.state().stremio_down);
    me.join(&["Hote", "Invite"]).await;
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_host_without_stremio_still_frees_the_room() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    me.detach(true);
    assert_eq!(me.posted().await, CLOSED);
    me.server
        .say(&[r#"{"type":"buffer","on":true,"from":"Invite"}"#]);
    assert_eq!(
        me.posted().await,
        r#"{"type":"wait","names":["Invite"],"progress":{}}"#
    );
    me.server
        .say(&[r#"{"type":"buffer","on":false,"time":5,"from":"Invite"}"#]);
    assert_eq!(
        me.posted().await,
        r#"{"type":"go","paused":false,"time":5,"exact":true}"#
    );
}
