//! "Host controls" are off until the host says otherwise: guests play, pause, seek and change episode.

use wt_ports::SessionEvent;

use crate::harness::*;

const EPISODE: &str = r##"{"type":"open","private":false,"hash":"#/player/s/addon/series/tt1/tt1%3A1%3A2","v5":"#/player/x","from":"Invite"}"##;

#[tokio::test(start_paused = true)]
async fn a_guest_plays_pauses_and_seeks_in_the_host_s_player() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    for msg in [
        r##"{"type":"play","time":1000,"hash":"#/player/a","from":"Invite"}"##,
        r##"{"type":"pause","time":2000.5,"hash":"#/player/a","from":"Invite"}"##,
        r##"{"type":"seek","time":3000,"paused":true,"hash":"#/player/a","from":"Invite"}"##,
    ] {
        me.server.say(&[msg]);
        let shown = now(me.log.recv()).await.unwrap();
        assert!(shown.contains(r#","receivedAt":"#), "{shown}");
        assert_eq!(without_received_at(&shown), msg);
    }
    // Handed over, not posted back.
    me.nothing_more().await;
    assert!(!me.session.state().admin);
}

#[tokio::test(start_paused = true)]
async fn a_guest_changes_episode_and_everyone_is_waited_for() {
    let mut me = Someone::host_of(&["Hote", "Invite", "Zoe"]).await;
    me.server.say(&[EPISODE]);
    // The host's state is read before its page opens the episode.
    assert_eq!(me.shown().await, "?state");
    assert_eq!(me.shown().await, EPISODE);
    assert_eq!(
        me.posted().await,
        r#"{"type":"wait","names":["Hote","Zoe"],"progress":{}}"#
    );
    assert_eq!(
        me.shown().await,
        r#"{"type":"wait","names":["toi","Zoe"],"mine":true,"progress":{}}"#
    );
    assert_eq!(me.session.state().loading, ["Hote", "Zoe"]);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn the_switch_reaches_the_relay_the_page_the_room_and_newcomers() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    let join = |who: &str| {
        format!(r#"{{"type":"presence","event":"join","who":"{who}","members":["Hote","{who}"]}}"#)
    };

    // Off: newcomers are told nothing about it.
    me.server.say(&[&join("A")]);
    assert_eq!(me.posted().await, r#"{"type":"info","shell":"5"}"#);
    for _ in 0..2 {
        me.shown().await;
    }
    while me.events.try_recv().is_ok() {}

    me.session.set_admin(true);
    me.session.set_admin(true);
    assert_eq!(*me.relay.admin.lock().unwrap(), [true]);
    assert_eq!(me.posted().await, r#"{"type":"admin","on":true}"#);
    assert_eq!(
        me.shown().await,
        r#"{"type":"admin","on":true,"isHost":true}"#
    );
    assert_eq!(me.event().await, SessionEvent::State);
    assert!(me.session.state().admin);

    me.server.say(&[&join("B")]);
    assert_eq!(me.posted().await, r#"{"type":"admin","on":true}"#);
    assert_eq!(me.posted().await, r#"{"type":"info","shell":"5"}"#);
    assert_eq!(
        me.shown().await,
        r#"{"type":"status","room":"ABC123","connected":true,"members":["Hote","B"],"admin":true,"host":true}"#
    );
    me.shown().await;

    me.session.set_admin(false);
    assert_eq!(*me.relay.admin.lock().unwrap(), [true, false]);
    assert_eq!(me.posted().await, r#"{"type":"admin","on":false}"#);
    assert_eq!(
        me.shown().await,
        r#"{"type":"admin","on":false,"isHost":true}"#
    );
    me.server.say(&[&join("C")]);
    assert_eq!(me.posted().await, r#"{"type":"info","shell":"5"}"#);
    for _ in 0..2 {
        me.shown().await;
    }

    // Guests have the player again.
    me.server.say(&[r#"{"type":"pause","time":1,"from":"C"}"#]);
    assert_eq!(me.shown().await, r#"{"type":"pause","time":1,"from":"C"}"#);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn nobody_else_switches_it_for_the_host() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    me.server
        .say(&[r#"{"type":"admin","on":true,"from":"Invite"}"#]);
    me.nothing_more().await;
    assert!(!me.session.state().admin);
    assert!(me.relay.admin.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_guest_follows_the_switch_and_cannot_turn_it() {
    let mut me = Someone::guest().await;
    me.session.set_admin(true);
    me.nothing_more().await;
    assert!(!me.session.state().admin);

    for on in [true, false] {
        let msg = format!(r#"{{"type":"admin","on":{on},"from":"Hote"}}"#);
        // Said twice, as to a newcomer who already knows.
        me.server.say(&[&msg, &msg]);
        assert_eq!(
            me.shown().await,
            format!(r#"{{"type":"admin","on":{on},"isHost":false}}"#)
        );
        assert_eq!(
            me.shown().await,
            format!(
                r#"{{"type":"status","room":"ABC123","connected":true,"members":["Hote","Invite"],"admin":{on},"host":false}}"#
            )
        );
        assert_eq!(me.session.state().admin, on);
        // The page and the relay hold a guest back, not the session.
        me.nothing_more().await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_switch_does_not_disturb_a_wait() {
    let mut me = Someone::host_of(&["Hote", "Invite", "Zoe"]).await;
    me.server.say(&[EPISODE]);
    assert_eq!(
        me.posted().await,
        r#"{"type":"wait","names":["Hote","Zoe"],"progress":{}}"#
    );
    me.session.set_admin(true);
    assert_eq!(me.posted().await, r#"{"type":"admin","on":true}"#);
    me.session.set_admin(false);
    assert_eq!(me.posted().await, r#"{"type":"admin","on":false}"#);
    me.server.say(&[
        r#"{"type":"need-sync","from":"Zoe"}"#,
        r#"{"type":"buffer","on":false,"from":"Hote"}"#,
    ]);
    assert_eq!(
        me.posted().await,
        r#"{"type":"wait","names":["Hote"],"progress":{}}"#
    );
    assert_eq!(me.posted().await, r#"{"type":"go","paused":false}"#);
}
