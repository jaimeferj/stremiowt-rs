//! The real page script on a made-up clock with a player at each end. No film or network.

use wt_protocol::{Msg, Value, json};

use super::Node;

async fn run(test: &str) -> Msg {
    let mut node = Node::start(
        "room.mjs",
        concat!(env!("CARGO_MANIFEST_DIR"), "/page/inject.js"),
        "",
    );
    let answer = node.run(test).await;
    json::parse_msg(&answer).unwrap().unwrap()
}

fn numbers(result: &Msg, key: &str) -> Vec<f64> {
    result
        .arr(key)
        .unwrap()
        .iter()
        .map(|n| n.to_f64().unwrap())
        .collect()
}

#[tokio::test]
async fn a_slow_line_stops_the_room_less_often() {
    let short = run(r#"{"players":[{},{"line":0.9}],"oneSecond":true}"#).await;
    let long = run(r#"{"players":[{},{"line":0.9}]}"#).await;
    assert!(numbers(&short, "dry")[1] > 15.0, "{short:?}");
    assert!(numbers(&long, "dry")[1] <= 4.0, "{long:?}");
    for run in [&short, &long] {
        assert_eq!(numbers(run, "skipped"), [0., 0.]);
        assert!(numbers(run, "advanced").iter().all(|ms| *ms >= 260_000.));
    }
    let reserves = numbers(&long, "reserves");
    // The fourth (30 s) is still growing when the five minutes end.
    assert_eq!(reserves.len(), 3);
    for (got, want) in reserves.iter().zip([3000., 8000., 15000.]) {
        assert!((want..want + 500.).contains(got), "{reserves:?}");
    }
    assert!(long.get("apart").unwrap().to_f64().unwrap() < 100.0);
    let said = long
        .arr("said")
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(said[0], "1 buffer 0 %");
    assert!(said[1].ends_with(" %") && said[1] != said[0]);
    assert_eq!(
        said.iter()
            .filter(|s| s.starts_with("1 buffer off at "))
            .count(),
        3
    );
    assert!(said.iter().all(|s| s.starts_with("1 buffer ")), "{said:?}");
}

#[tokio::test]
async fn no_reserve_without_a_wait_or_after_an_ordinary_pause() {
    let skipped = run(r#"{"players":[{},{"line":0.9}],"skipped":[1]}"#).await;
    assert!(numbers(&skipped, "dry")[1] > 15.0);
    assert!(numbers(&skipped, "reserves").is_empty());
    assert!(
        skipped
            .arr("said")
            .unwrap()
            .iter()
            .all(|s| matches!(s.as_str(), Some("1 buffer 0 %" | "1 buffer off")))
    );
    let paused = run(r#"{"players":[{},{}],"minutes":1,"does":[[20000,"mpv-set-prop","pause",true],[30000,"mpv-set-prop","pause",false]]}"#).await;
    assert_eq!(paused.arr("said").unwrap().len(), 2);
    assert!(numbers(&paused, "reserves").is_empty());
}

#[tokio::test]
async fn jumps_between_ticks_do_not_count_as_repeated_stalls() {
    let jumps = run(r#"{"players":[{},{"line":1.1}],"minutes":1,"does":[[20000,"mpv-set-prop","time-pos",3600],[35050,"mpv-set-prop","time-pos",1600],[50100,"mpv-set-prop","time-pos",600]]}"#).await;
    let reserves = numbers(&jumps, "reserves");
    assert_eq!(reserves.len(), 3);
    assert!(
        reserves.iter().all(|s| (3000.0..3500.0).contains(s)),
        "{jumps:?}"
    );
}

#[tokio::test]
async fn a_jump_does_not_count_what_was_loaded_at_the_old_place() {
    // Seeking ends at 5000. The new value at 5300 says too little; only the one at 6000 suffices.
    let fresh = run(r#"{"jump":true,"fresh":true}"#).await;
    assert_eq!(numbers(&fresh, "sent"), [6250.0]);
    // A jump inside the cache may never get another value. Give it two of mpv's periods.
    let unchanged = run(r#"{"jump":true}"#).await;
    assert_eq!(numbers(&unchanged, "sent"), [5500.0]);
    // Another jump during the reserve outlasts the old place's 20 s limit. Enough arrives at 29000.
    let again = run(r#"{"jump":true,"fresh":true,"again":true}"#).await;
    assert_eq!(numbers(&again, "sent"), [29250.0]);
}

#[tokio::test]
async fn three_pages_start_on_one_tick_and_a_late_page_does_not_wait_again() {
    let normal = run(r#"{"delay":[0,40,120],"lead":250}"#).await;
    assert_eq!(numbers(&normal, "starts"), [251., 251., 251.]);
    assert!(numbers(&normal, "reserves").iter().all(|n| *n >= 3000.));
    assert_eq!(normal.arr("ready").unwrap().len(), 3);
    // The lead time, the longest round trip and the gap one second later, for the log.
    let started = normal.arr("started").unwrap();
    assert_eq!(started.len(), 3);
    for one in started {
        let Value::Arr(one) = one else { panic!() };
        let one: Vec<_> = one.iter().map(|n| n.to_f64().unwrap()).collect();
        assert_eq!(one, [250., 80., 0.]);
    }
    let again = run(r#"{"delay":[0,40,120],"lead":250,"again":2}"#).await;
    assert_eq!(numbers(&again, "starts"), [251., 251., 251.]);
    assert_eq!(again.arr("ready").unwrap().len(), 3);
    let late = run(r#"{"delay":[0,40,640],"lead":250}"#).await;
    assert_eq!(numbers(&late, "starts"), [251., 251., 641.]);
    assert!((340.0..380.0).contains(&late.get("apart").unwrap().to_f64().unwrap()));
}
