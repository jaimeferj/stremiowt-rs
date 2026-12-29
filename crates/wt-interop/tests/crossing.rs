//! A guest pauses while the host's regular message is on its way to them, or just before the host sends it (issue 29).
//! The time is made up: every point around that message is tried, in seconds and always the same.
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use tokio::time::{Instant, sleep};
use wt_interop::log::Outcome;
use wt_interop::person::{Side, Tools};
use wt_interop::room::Room;

const FILM: &str = "#/player/movie/tt0111161/tt0111161/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const PLAYING: &str = r#"{"hash":*,"paused":false,"time":*,"length":*,"type":"sync",…"#;
/// From one regular message of the host to the next, a little more than `SYNC_EVERY` of the session.
const BETWEEN: u64 = 5002;
const STEP: u64 = 10;

static START: Mutex<Option<Instant>> = Mutex::new(None);

fn date() -> Duration {
    let passed = START.lock().unwrap().map(|start| start.elapsed());
    Duration::from_secs(1_800_000_000) + passed.unwrap_or_default()
}

#[test]
fn a_pause_that_crosses_the_hosts_message_holds() {
    wt_session::MADE_UP_DATE.get_or_init(|| || date().as_millis() as i64);
    wt_interop::page::MADE_UP_DATE.get_or_init(|| || date().as_millis() as i64);
    wt_relay::MADE_UP_DATE.get_or_init(|| || SystemTime::UNIX_EPOCH + date());

    let mut undone = Vec::new();
    for side in [Side::Rs, Side::Rp] {
        for far in [40, 100] {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .start_paused(true)
                .build()
                .unwrap();
            let (crossed, back) = runtime.block_on(pauses(side, far)).unwrap();
            runtime.shutdown_background();
            // Twice the way, less what the first and the last step miss. With none, this test would say nothing.
            let expected = (2 * far / STEP) as usize - 2;
            assert!(
                crossed >= expected,
                "only {crossed} pauses crossed a message"
            );
            if !back.is_empty() {
                let name = side.name();
                undone.push(format!(
                    "{name}, {far} ms away: {} of {crossed}, at {back:?} ms",
                    back.len()
                ));
            }
        }
    }
    assert!(
        undone.is_empty(),
        "pauses undone by a message they crossed:\n{}",
        undone.join("\n")
    );
}

/// How many pauses of a guest crossed the host's message, and which of them it undid, in ms from when it was sent.
async fn pauses(side: Side, far: u64) -> Outcome<(usize, Vec<i64>)> {
    *START.lock().unwrap() = Some(Instant::now());
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("crossing");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let nowhere = PathBuf::from("/nowhere");
    let tools = Tools {
        dotnet: nowhere.clone(),
        program: nowhere,
        bin,
        dir,
    };
    let room = Room::new(&tools, &format!("{}-{far}", side.name()), &[side]).await?;
    let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
    ana.page.go(FILM);
    bea.page
        .is("in the film", |s| {
            s.location().ends_with(FILM) && !s.paused()
        })
        .await?;
    bea.tap.far(far);

    let around = far + 30;
    let (mut crossed, mut undone) = (0, Vec::new());
    for after in (0..=2 * around).step_by(STEP as usize) {
        room.step(&format!(
            "a pause {after} ms after {around} ms before the message"
        ));
        for waited in 0.. {
            if !ana.tap.posts().all(PLAYING).is_empty() {
                break;
            }
            if waited > 2 * BETWEEN {
                return Err("the host sends no regular message".to_owned());
            }
            sleep(Duration::from_millis(1)).await;
        }
        sleep(Duration::from_millis(BETWEEN - around + after)).await;
        let heard = bea.page.heard().all(PLAYING).len();
        bea.page.pause();
        sleep(Duration::from_millis(4 * far + 200)).await;
        if bea.page.heard().all(PLAYING).len() > heard {
            crossed += 1;
        }
        if !bea.page.script(|s| s.paused()) {
            undone.push(after as i64 - around as i64);
        }
        // The next message stops whoever still plays, and everyone goes on together.
        sleep(Duration::from_secs(6)).await;
        for person in [&ana, &bea] {
            person.page.is("paused", |s| s.paused()).await?;
        }
        bea.page.play();
        ana.page.is("playing", |s| !s.paused()).await?;
    }
    let fast = matches!(side, Side::Rs);
    let posts = ana.tap.posts().ever("…");
    let actions = bea.tap.posts().ever("…");
    for (messages, expected) in [
        (&posts, "\"what\":\"prepare\""),
        (&posts, "\"lead\":"),
        (&actions, "\"what\":\"ready\""),
        (&actions, "\"what\":\"ack\""),
        (&actions, "\"rsClock\":"),
        (&posts, "\"heard\":{\"Bea\":"),
    ] {
        assert_eq!(
            messages.iter().any(|m| m.contains(expected)),
            fast,
            "{}: {expected}, first messages: {:?}",
            side.name(),
            &messages[..messages.len().min(12)]
        );
    }
    room.empty().await;
    Ok((crossed, undone))
}
