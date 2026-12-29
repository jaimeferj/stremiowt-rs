//! What the roulette gets from the session and gives to it. The roulette itself is another crate.

use wt_ports::SessionEvent;
use wt_protocol::{Msg, Value, json, page, room};

use crate::harness::*;

#[tokio::test(start_paused = true)]
async fn roulette_messages_only_pass_through() {
    let mut me = Someone::guest().await;
    let vote = r#"{"type":"roulette-vote","round":3,"yes":true,"from":"Hote"}"#;
    let unknown = r#"{"type":"roulette-plus-tard","from":"Hote"}"#;
    me.server.say(&[vote, unknown]);
    for (kind, msg) in [("roulette-vote", vote), ("roulette-plus-tard", unknown)] {
        assert_eq!(
            now(me.roulette.recv()).await.unwrap(),
            format!("room {kind} {msg}")
        );
    }
    for (kind, msg) in [
        ("roulette", r#"{"type":"roulette","mode":"film"}"#),
        ("roulette-react", r#"{"type":"roulette-react","e":"x"}"#),
    ] {
        me.page_says(msg);
        assert_eq!(
            now(me.roulette.recv()).await.unwrap(),
            format!("page {kind} {msg}")
        );
    }
    me.nothing_more().await;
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
    let gone = Msg::typed("rs-call-gone").with("id", "abc");
    me.session.post_call(&gone);
    assert_eq!(me.posted().await, r#"{"type":"rs-call-gone","id":"abc"}"#);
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
