//! How long a message takes to someone and back.

use wt_ports::SessionEvent;

use crate::harness::*;

#[tokio::test(start_paused = true)]
async fn an_answer_gives_the_time_there_and_back() {
    let mut me = Someone::guest().await;
    me.session.ping();
    let asked = me.posted().await;
    let (_, question) = asked
        .split_once(r#""rs-ping","#)
        .unwrap_or_else(|| panic!("{asked}"));
    let answer = |question: &str| {
        format!(r#"{{"type":"rs-pong","to":"Invite",{question}"#).replace('}', r#","from":"Hote"}"#)
    };
    pass(secs(0.08)).await;
    // To someone else with our name, and without sense.
    me.server.say(&[
        r#"{"type":"rs-pong","to":"Invite","id":"0","at":0,"from":"Hote"}"#,
        &answer(&question.replace(r#""at":"#, r#""at":9"#)),
        &answer(&question.replace(r#""at":"#, r#""at":-9223372036854770000,"was":"#)),
        &answer(question),
    ]);
    let SessionEvent::Ping { who, ms } = me.event().await else {
        panic!("no ping");
    };
    assert_eq!(who, "Hote");
    // This clock only moves with the test, but not always by whole milliseconds.
    assert!((80..100).contains(&ms), "{ms}");

    pass(secs(10.0)).await;
    me.server.say(&[&answer(question)]);
    me.nothing_more().await;
    assert!(me.events.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn whoever_asks_gets_an_answer() {
    let mut me = Someone::guest().await;
    me.server
        .say(&[r#"{"type":"rs-ping","id":"abc","at":1234,"from":"Hote"}"#]);
    assert_eq!(
        me.posted().await,
        r#"{"type":"rs-pong","to":"Hote","id":"abc","at":1234}"#
    );
    me.nothing_more().await;
}
