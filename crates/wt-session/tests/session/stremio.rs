//! Stremio closing, coming back, or only reloading its page.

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
