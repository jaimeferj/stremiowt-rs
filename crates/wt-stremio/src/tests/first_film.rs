//! The first film of a room, from its opening on (`docs/adr/stay-close.md`). Several of Stremio's pages with the real script, and players
//! that load as slowly as the ones in the logs of real rooms.

use wt_protocol::{Msg, json};

use super::Node;

/// How long each player loads, the host's first, and when each page began. Whoever is waited for plays on while the host already stands,
/// so these guests are ahead by about a second when the host lets everybody go. It takes such a moment for it: the same players are close
/// from the start in most rooms.
const FAR_FROM_THE_START: [&str; 5] = [
    r#""loads": [170, 160], "starts": [0, 130]"#,
    r#""loads": [170, 450], "starts": [0, 130]"#,
    r#""loads": [60, 900], "starts": [0, 130]"#,
    r#""loads": [100, 2500], "starts": [0, 155]"#,
    r#""loads": [170, 160, 700], "starts": [0, 105, 140]"#,
];

async fn first_film(room: &str, more: &str) -> Msg {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/page/inject.js");
    let mut node = Node::start("first_film.mjs", script, "");
    let went = node.run(&format!("{{{room}{more}}}")).await;
    let went = json::parse_msg(&went).unwrap().unwrap();
    assert!(went.flag("begun"), "{room}");
    went
}

fn number(went: &Msg, what: &str) -> f64 {
    went.get(what).unwrap().to_f64().unwrap()
}

#[tokio::test]
async fn whoever_starts_ahead_is_close_within_20_seconds_and_without_a_jump() {
    for room in FAR_FROM_THE_START {
        let went = first_film(room, "").await;
        let is = |what| number(&went, what);
        assert!(is("far") > 750.0, "{room}: {went:?}");
        assert!(is("close") <= 20.0, "{room}: {went:?}");
        assert!(is("apart") <= 80.0, "{room}: {went:?}");
        assert_eq!(is("jumps"), 0.0, "{room}: {went:?}");
    }
}

/// As with an original host: nobody knows how long its messages were on their way.
#[tokio::test]
async fn without_the_time_of_a_message_they_stay_as_they_started() {
    for room in FAR_FROM_THE_START {
        let went = first_film(room, r#", "timed": false"#).await;
        let is = |what| number(&went, what);
        assert!(is("apart") >= is("far"), "{room}: {went:?}");
        assert_eq!(is("jumps"), 0.0, "{room}: {went:?}");
    }
}
