//! What the roulette gets from the session and gives to it. The roulette itself is another crate.

use wt_ports::SessionEvent;
use wt_protocol::{Msg, Value, json, page, room};

use crate::harness::*;

#[tokio::test(start_paused = true)]
async fn roulette_messages_only_pass_through() {
    let mut me = Someone::guest().await;
    let vote = r#"{"type":"roulette-vote","round":3,"yes":true,"from":"Hote"}"#;
    let unknown = r#"{"type":"roulette-plus-tard","from":"Hote"}"#;
    let ours = r#"{"type":"rs-roulette-here","from":"Hote"}"#;
    me.server.say(&[vote, unknown, ours]);
    for (kind, msg) in [
        ("roulette-vote", vote),
        ("roulette-plus-tard", unknown),
        ("rs-roulette-here", ours),
    ] {
        assert_eq!(
            now(me.roulette.recv()).await.unwrap(),
            format!("room {kind} {msg}")
        );
    }
    for (kind, msg) in [
        ("roulette", r#"{"type":"roulette","mode":"film"}"#),
        ("roulette-react", r#"{"type":"roulette-react","e":"x"}"#),
        ("rs-roulette-get", r#"{"type":"rs-roulette-get"}"#),
    ] {
        me.page_says(msg);
        assert_eq!(
            now(me.roulette.recv()).await.unwrap(),
            format!("page {kind} {msg}")
        );
    }
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn the_roulette_hears_who_is_here_and_who_the_host_is() {
    let mut me = Someone::guest().await;
    assert_eq!(me.port.host(), None, "the relay did not say");
    me.server.say(&[
        r#"{"type":"host-is","who":"Hote","you":false,"admin":false}"#,
        r#"{"type":"presence","event":"join","who":"Zoé","members":["Hote","Invite","Zoé"]}"#,
        r#"{"type":"presence","event":"leave","who":"Zoé","members":["Hote","Invite"]}"#,
    ]);
    me.settled().await;
    assert_eq!(me.port.host().as_deref(), Some("Hote"));
    let heard = me.changes.lock().unwrap().clone();
    assert_eq!(heard, ["Invite came in", "host", "Zoé came in", "Zoé left"]);
}

/// An older relay of ours can pass the host to us, but knows nothing of this message.
#[tokio::test(start_paused = true)]
async fn a_guest_does_not_start_the_wheel_while_the_host_controls() {
    let mut me = Someone::guest().await;
    let start = r#"{"type":"rs-roulette-start","from":"Hote"}"#;
    me.server.say(&[
        r#"{"type":"host-is","who":"Hote","you":false,"admin":true}"#,
        start,
        r#"{"type":"host-is","who":"Hote","you":false,"admin":false}"#,
        start,
    ]);
    me.settled().await;
    assert!(me.roulette.try_recv().is_ok());
    assert!(me.roulette.try_recv().is_err(), "only the second one");
}

/// What is in them is no business of the session.
#[tokio::test(start_paused = true)]
async fn messages_about_the_call_only_pass_through() {
    let mut me = Someone::guest().await;
    let here = r#"{"type":"rs-call-here","id":"abc","from":"Hote"}"#;
    let unknown = r#"{"type":"rs-call-later","n":1,"from":"Hote"}"#;
    me.server.say(&[here, unknown]);
    for msg in [here, unknown] {
        let msg = json::parse_msg(msg).unwrap().unwrap();
        assert_eq!(me.event().await, SessionEvent::Call(msg));
    }
    let sent = me.session.post_call(&Msg::typed("rs-call-gone"));
    assert_eq!(me.posted().await, r#"{"type":"rs-call-gone"}"#);
    let _ = sent.await;
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn the_roulette_speaks_through_the_session() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    assert!(me.port.is_host());
    assert_eq!(me.port.my_name(), "Hote");
    assert_eq!(me.port.members(), ["Hote", "Invite"]);

    me.page_says(r#"{"type":"play","time":1}"#);
    assert_eq!(me.posted().await, r#"{"type":"play","time":1}"#);
    me.port.post(room::roulette_ask(1, "Hote"));
    me.port.post(room::roulette_error());
    assert_eq!(
        me.posted().await,
        r#"{"type":"roulette-ask","round":1,"by":"Hote"}"#
    );
    assert_eq!(me.posted().await, r#"{"type":"roulette-error"}"#);

    // As given: `receivedAt` is only for what comes from the room.
    me.port.to_page(page::roulette_wait("Hote"));
    let shown = now(me.log.recv()).await.unwrap();
    assert_eq!(shown, r#"{"type":"roulette-wait","by":"Hote"}"#);

    *me.page.state.lock().unwrap() = Some(r#"{"paused":true}"#.to_owned());
    let state = now(me.port.eval("window.__wt && window.__wt.state()")).await;
    assert_eq!(state, Ok(Value::Obj(Msg::new().with("paused", true))));
}

#[tokio::test(start_paused = true)]
async fn the_roulette_may_speak_from_any_thread() {
    let mut me = Someone::guest().await;
    let port = me.port.clone();
    std::thread::spawn(move || port.post(room::roulette_error()))
        .join()
        .unwrap();
    assert_eq!(me.posted().await, r#"{"type":"roulette-error"}"#);
}
