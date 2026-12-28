//! What the original answered, recorded by `interop/relay.sh`, against our relay.
#![cfg(target_os = "linux")]

mod script;

use std::time::Duration;

use script::{Pace, Peer, REAL_TIME, read_back, run, start, write_up};
use wt_relay::{Relay, RelayConfig, Timings};

async fn relay(timings: Timings) -> Peer {
    let config = RelayConfig {
        port: 0,
        lan: false,
        timings,
    };
    Peer::Local(Relay::start(config).await.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_like_the_original() {
    let unit = Duration::from_millis(40);
    let slow = Timings {
        hold: unit * 25,
        gone: unit * 45,
        reap: unit * 5,
    };
    let pace = Pace {
        unit,
        slack: Duration::from_millis(400),
    };
    let ours = run(relay(Timings::default()).await, relay(slow).await, pace).await;
    let original: Vec<_> = read_back(include_str!("golden/relay.txt"))
        .into_iter()
        .filter(|(name, _)| !name.starts_with(REAL_TIME) && name != start::NAME)
        .collect();
    let names = |cases: &[(String, String)]| cases.iter().map(|c| c.0.clone()).collect::<Vec<_>>();
    assert_eq!(names(&ours), names(&original));
    for ((name, ours), (_, original)) in ours.iter().zip(&original) {
        for (at, (ours, original)) in ours.lines().zip(original.lines()).enumerate() {
            assert_eq!(ours, original, "{name}, line {}", at + 1);
        }
    }
    assert_eq!(write_up(&ours), write_up(&original));
}
