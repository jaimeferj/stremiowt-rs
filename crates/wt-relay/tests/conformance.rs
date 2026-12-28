//! What the original answered, recorded by `interop/relay.sh`, against our relay.
#![cfg(target_os = "linux")]

mod script;

use std::time::Duration;

use script::{Pace, Peer, REAL_TIME, TIMED, read_back, run, start, write_up};
use wt_relay::{Relay, RelayConfig, Timings};

async fn relay(timings: Timings) -> Peer {
    let config = RelayConfig {
        port: 0,
        lan: false,
        timings,
    };
    Peer::Local(Relay::start(config).await.unwrap())
}

/// Our answers, with the relay's second lasting `unit`.
async fn ours(unit: Duration) -> Vec<(String, String)> {
    let slow = Timings {
        hold: unit * 25,
        gone: unit * 45,
        reap: unit * 5,
    };
    let pace = Pace {
        unit,
        slack: unit * 10,
    };
    run(relay(Timings::default()).await, relay(slow).await, pace).await
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_like_the_original() {
    let original: Vec<_> = read_back(include_str!("golden/relay.txt"))
        .into_iter()
        .filter(|(name, _)| !name.starts_with(REAL_TIME) && name != start::NAME)
        .collect();
    let names = |cases: &[(String, String)]| cases.iter().map(|c| c.0.clone()).collect::<Vec<_>>();
    // On a busy machine the test itself can be too late for a short second. What is wrong in the relay stays wrong in a longer one.
    let mut units = [40, 120, 400].map(Duration::from_millis).into_iter();
    let mut unit = units.next().unwrap();
    let ours = loop {
        let ours = ours(unit).await;
        assert_eq!(names(&ours), names(&original));
        let mut wrong = ours.iter().zip(&original).filter(|(a, b)| a != b);
        let late = wrong.clone().count() > 0 && wrong.all(|(a, _)| a.0.starts_with(TIMED));
        match units.next() {
            Some(longer) if late => unit = longer,
            _ => break ours,
        }
    };
    for ((name, ours), (_, original)) in ours.iter().zip(&original) {
        for (at, (ours, original)) in ours.lines().zip(original.lines()).enumerate() {
            assert_eq!(ours, original, "{name}, line {}, {unit:?}", at + 1);
        }
    }
    assert_eq!(write_up(&ours), write_up(&original));
}
