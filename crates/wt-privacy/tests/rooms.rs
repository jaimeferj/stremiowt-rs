//! Plays the rooms of `wt-interop` with our program only, and checks that nobody reaches outside: in them every server,
//! GIF search included, is a stand-in on this machine.
#![cfg(target_os = "linux")]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::timeout;
use wt_interop::person::{Side, Tools};
use wt_interop::room::Room;
use wt_interop::scenarios::{self, Scenario};
use wt_privacy::record;

/// As in the `rooms` program: the longest one takes over a minute.
const LIMIT: Duration = Duration::from_secs(240);
/// They mostly wait: with all of them at once, the computer still does next to nothing.
const ROOMS: usize = 48;

#[test]
#[ignore = "takes over a minute"]
fn no_room_of_ours_reaches_outside() {
    let play = || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(every_room());
    };
    if let Some(reached) = record("no_room_of_ours_reaches_outside", play) {
        assert_eq!(reached, BTreeSet::new(), "a room reached outside");
    }
}

async fn every_room() {
    let dir = tempfile::tempdir().unwrap();
    let mut rooms = JoinSet::new();
    let seats = Arc::new(Semaphore::new(ROOMS));
    for &scenario in scenarios::longest_first() {
        let dir = dir.path().to_owned();
        let seat = seats.clone().acquire_owned().await.unwrap();
        rooms.spawn(async move {
            let _seat = seat;
            (scenario.name, play(scenario, &dir).await)
        });
    }
    assert!(rooms.len() > 20, "the scenarios are found");
    let mut failed = Vec::new();
    while let Some(room) = rooms.join_next().await {
        if let (name, Err(why)) = room.unwrap() {
            failed.push(format!("{name}: {why}"));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

async fn play(scenario: Scenario, dir: &Path) -> Result<(), String> {
    // Nobody here runs the original.
    let none = PathBuf::from("/nonexistent");
    let tools = Tools {
        dotnet: none.clone(),
        program: none.clone(),
        bin: none,
        dir: dir.to_owned(),
    };
    let room = Room::new(&tools, scenario.name, &[Side::Rs]).await?;
    let played = timeout(LIMIT, (scenario.run)(room.clone())).await;
    let outcome = played.unwrap_or_else(|_| Err("not done in time".to_owned()));
    let check = room.check();
    room.empty().await;
    outcome.and(check)
}
