//! Joining, polling, posting, losing the room and being refused.

use std::env;
use std::process::Command;

use wt_ports::{Fatal, PageEvent, SessionEvent};

use crate::harness::*;

const STATUS_OFF: &str = r#"{"type":"status","room":"ABC123","connected":false,"members":[],"admin":false,"host":false}"#;

#[tokio::test(start_paused = true)]
async fn a_guest_joins_in_the_original_s_order() {
    let mut me = Someone::new("Zoé & co", false, false).await;
    settle().await;
    assert!(me.server.polls.try_recv().is_err(), "polled before Stremio");

    me.attach();
    let poll = now(me.server.polls.recv()).await.unwrap();
    assert_eq!(
        poll,
        format!("/r/ABC123/poll?id={GUEST_ID}&name=Zo%C3%A9%20%26%20co&v=3.6")
    );
    assert_eq!(me.shown().await, STATUS_OFF);
    assert_eq!(me.shown().await, "?shell");
    assert!(!me.session.state().connected);
    assert!(me.server.posts.try_recv().is_err(), "posted before joining");

    me.server.say(&[
        r#"{"type":"presence","event":"join","who":"Zoé & co","members":["Hote","Zoé & co"]}"#,
        r#"{"type":"admin","on":true,"from":"Hote"}"#,
    ]);
    let info = now(me.server.posts.recv()).await.unwrap();
    assert_eq!(info.target, format!("/r/ABC123/send?id={GUEST_ID}"));
    assert_eq!(info.content_type, "application/json; charset=utf-8");
    assert_eq!(info.body, r#"{"type":"info","shell":"5"}"#);
    // Connected first, then the messages that came with the answer.
    for status in [
        r#"{"type":"status","room":"ABC123","connected":true,"members":[],"admin":false,"host":false}"#,
        r#"{"type":"status","room":"ABC123","connected":true,"members":["Hote","Zoé & co"],"admin":false,"host":false}"#,
        r#"{"type":"admin","on":true,"isHost":false}"#,
        r#"{"type":"status","room":"ABC123","connected":true,"members":["Hote","Zoé & co"],"admin":true,"host":false}"#,
    ] {
        assert_eq!(me.shown().await, status);
    }
    let (post, after) = flow(me.server.posted()).await;
    assert_eq!(post, r#"{"type":"need-sync"}"#);
    assert!((0.3..0.5).contains(&after.as_secs_f64()), "{after:?}");

    let state = me.session.state();
    assert!(state.connected && state.admin && !state.is_host && !state.stremio_down);
    assert_eq!(state.members, ["Hote", "Zoé & co"]);
    assert_eq!(state.shells["Zoé & co"], "5");
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_host_tells_the_relay_its_id_and_does_not_ask_for_the_position() {
    let mut me = Someone::new("Hote", true, false).await;
    assert_eq!(*me.relay.host_id.lock().unwrap(), HOST_ID);
    me.join(&["Hote"]).await;
    assert!(me.relay.admin.lock().unwrap().is_empty(), "off by default");
    assert!(me.session.state().is_host && !me.session.state().admin);
    pass(secs(1.0)).await;
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn without_a_known_stremio_no_info_is_posted() {
    let mut me = Someone::new("Invite", false, false).await;
    *me.page.shell.lock().unwrap() = None;
    me.attach();
    me.server.say(&[]);
    let (post, _) = flow(me.server.posted()).await;
    assert_eq!(post, r#"{"type":"need-sync"}"#);
    assert!(me.session.state().shells.is_empty());
}

#[tokio::test(start_paused = true)]
async fn polls_follow_one_another() {
    let mut me = Someone::guest().await;
    me.server.forget_polls().await;
    for _ in 0..3 {
        me.server.say(&[]);
        now(me.server.polls.recv()).await.unwrap();
    }
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_lost_room_is_tried_again_every_second_and_a_half() {
    let mut me = Someone::guest().await;
    me.server.forget_polls().await;
    let off = r#"{"type":"status","room":"ABC123","connected":false,"members":["Hote","Invite"],"admin":false,"host":false}"#;

    // Whatever goes wrong: no answer at all, an error, a 403 that is not about a full room, something unreadable.
    let failures: [&dyn Fn(&Server); 4] = [
        &|s| s.hang_up(),
        &|s| s.reply(502, "[]"),
        &|s| s.reply(403, "non"),
        &|s| s.reply(200, "<html>"),
    ];
    for fail in failures {
        fail(&me.server);
        assert_eq!(me.shown().await, off);
        assert!(!me.session.state().connected);
        assert!(me.server.polls.try_recv().is_err());
        let (_, after) = flow(me.server.polls.recv()).await;
        assert!((1.5..1.8).contains(&after.as_secs_f64()), "{after:?}");
    }

    // Back: the same steps as the first time, but the shell is not read again.
    me.server
        .say(&[r#"{"type":"play","time":5,"from":"Hote"}"#]);
    assert_eq!(
        me.shown().await,
        off.replace("\"connected\":false", "\"connected\":true")
    );
    assert_eq!(
        me.shown().await,
        r#"{"type":"play","time":5,"from":"Hote"}"#
    );
    assert_eq!(me.posted().await, r#"{"type":"info","shell":"5"}"#);
    let (post, _) = flow(me.server.posted()).await;
    assert_eq!(post, r#"{"type":"need-sync"}"#);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_poll_has_forty_seconds() {
    let mut me = Someone::guest().await;
    me.server.forget_polls().await;
    pass(secs(39.0)).await;
    assert!(me.session.state().connected);
    let (_, after) = flow(me.server.polls.recv()).await;
    assert!((2.0..3.0).contains(&after.as_secs_f64()), "{after:?}");
    assert!(!me.session.state().connected);
}

#[tokio::test(start_paused = true)]
async fn another_version_ends_the_session() {
    let mut me = Someone::new("Invite", false, false).await;
    me.attach();
    me.server.reply(409, " 3.7\n");
    let fatal = SessionEvent::Fatal(Fatal::Version {
        host: "3.7".to_owned(),
    });
    assert_eq!(me.news().await, fatal);
    over(me).await;
}

#[tokio::test(start_paused = true)]
async fn a_full_room_ends_the_session_even_after_a_while() {
    let mut me = Someone::guest().await;
    me.server.reply(403, "salon plein");
    assert_eq!(me.news().await, SessionEvent::Fatal(Fatal::RoomFull));
    over(me).await;
}

/// No poll, no post, and calling the session is harmless.
async fn over(mut me: Someone) {
    me.server.forget_polls().await;
    assert!(!me.session.state().connected);
    me.session.send_chat("allo ?", None);
    me.session.set_admin(true);
    me.session.share_rating("tt1", "Film", 4.0);
    let _ = me.link.send(PageEvent::Attached);
    pass(secs(10.0)).await;
    assert!(me.server.polls.try_recv().is_err());
    assert!(me.server.posts.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn dropping_the_session_stops_everything() {
    let me = Someone::host_of(&["Hote", "Invite"]).await;
    let Someone {
        session,
        mut server,
        mut events,
        port,
        ..
    } = me;
    drop(session);
    server.forget_polls().await;
    // The roulette may still hold its port.
    port.post(wt_protocol::room::roulette_error());
    assert_eq!(port.eval("1").await, Err(wt_ports::PageError::Detached));
    server.say(&[]);
    pass(secs(12.0)).await;
    assert!(server.polls.try_recv().is_err());
    assert!(server.posts.try_recv().is_err());
    assert_eq!(now(events.recv()).await, None, "the app sees the end");
}

#[tokio::test(start_paused = true)]
async fn posts_keep_their_order_and_a_stuck_one_is_given_up() {
    let mut me = Someone::guest().await;
    me.server
        .next_posts(&[PostFate::NeverAnswered, PostFate::Refused(413)]);
    for i in 1..=4 {
        me.page_says(&format!(r#"{{"type":"seek","time":{i}}}"#));
    }
    assert_eq!(me.posted().await, r#"{"type":"seek","time":1}"#);
    settle().await;
    assert!(me.server.posts.try_recv().is_err(), "overtook the first");
    let (second, after) = flow(me.server.posted()).await;
    assert_eq!(second, r#"{"type":"seek","time":2}"#);
    assert!((10.0..10.5).contains(&after.as_secs_f64()), "{after:?}");
    // Neither the one given up nor the one refused is sent again.
    assert_eq!(me.posted().await, r#"{"type":"seek","time":3}"#);
    assert_eq!(me.posted().await, r#"{"type":"seek","time":4}"#);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn an_unreadable_message_only_loses_itself() {
    let mut me = Someone::guest().await;
    me.server.say(&[
        r#"{"type":"presence","event":"join","who":"X"}"#,
        r#"{"type":"wait","from":"Hote"}"#,
        r#"{"type":"seek","time":"tard","from":"Hote"}"#,
        r#"{"type":"rating","imdb":"tt1","rating":[],"from":"Hote"}"#,
        r#"42"#,
        r#"{"type":"pause","time":7,"from":"Hote"}"#,
    ]);
    assert_eq!(
        me.shown().await,
        r#"{"type":"pause","time":7,"from":"Hote"}"#
    );
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_host_posts_its_position_every_five_seconds() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    // Not in a player: nothing to say.
    let (asked, _) = flow(me.log.recv()).await;
    assert_eq!(asked.unwrap(), "?state");
    *me.page.state.lock().unwrap() =
        Some(r##"{"hash":"#/player/a","paused":false,"time":1234.5,"length":60000}"##.to_owned());
    for _ in 0..2 {
        let (sync, after) = flow(me.server.posted()).await;
        assert_eq!(
            sync,
            r##"{"hash":"#/player/a","paused":false,"time":1234.5,"length":60000,"type":"sync","force":false}"##
        );
        assert!((4.8..5.3).contains(&after.as_secs_f64()), "{after:?}");
    }
    // Not while the room is lost.
    for _ in 0..9 {
        me.server.hang_up();
    }
    now(async {
        while me.session.state().connected {
            settle().await;
        }
    })
    .await;
    while me.log.try_recv().is_ok() {}
    pass(secs(8.0)).await;
    while let Ok(msg) = me.log.try_recv() {
        assert_ne!(msg, "?state");
    }
}

#[tokio::test(start_paused = true)]
async fn a_guest_posts_no_position() {
    let mut me = Someone::guest().await;
    *me.page.state.lock().unwrap() = Some(r#"{"paused":false,"time":1}"#.to_owned());
    pass(secs(12.0)).await;
    me.nothing_more().await;
}

/// Two of the tests again, in a process of its own: the environment is for all of it. Nothing answers at the proxy's address.
#[test]
fn a_proxy_is_not_asked_for_this_computer() {
    let mut again = Command::new(env::current_exe().unwrap());
    again.args([
        "--exact",
        "connection::a_guest_joins_in_the_original_s_order",
        "torrents::a_new_torrent_makes_stremio_drop_the_old_one",
    ]);
    for name in ["http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY"] {
        again.env(name, "http://127.0.0.1:9");
    }
    let run = again.env_remove("no_proxy").env_remove("NO_PROXY").output();
    let said = String::from_utf8(run.unwrap().stdout).unwrap();
    assert!(said.contains(" 2 passed; 0 failed"), "{said}");
}
