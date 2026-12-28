//! What takes the relay's 25, 45, 5 and 10 seconds.

use super::*;

pub async fn all(port: u16, pace: Pace) -> Vec<(String, String)> {
    let mut batch = Batch::new(port, pace);
    batch.add("slow: a poll with nothing to say", quiet_poll);
    batch.add("slow: silence", silence);
    batch.add("slow: a poll whose client is gone", vanished);
    batch.add("slow: signs of life", signs_of_life);
    batch.add("slow: a full room empties", full_then_empty);
    if pace.unit == Pace::REAL.unit {
        batch.add("real time: two leave together", two_leave);
        batch.add("real time: flood window", flood_window);
    }
    batch.finish().await
}

/// The cases above that shorter times can show too.
#[allow(dead_code)]
pub const TIMED: &str = "slow: ";

/// The cases above that need the real times.
#[allow(dead_code)]
pub const REAL_TIME: &str = "real time: ";

async fn quiet_poll(mut c: Case) -> Case {
    c.ask(poll("QUIET", "a", "Ana")).await;
    for _ in 0..2 {
        let held = c.send(poll("QUIET", "a", "Ana")).await;
        let at = held.at;
        c.answer_between(held, at, 25, 25).await;
    }
    c
}

async fn silence(mut c: Case) -> Case {
    c.ask(poll("SILENCE", "a", "Ana")).await;
    let since = Instant::now();
    c.ask(poll("SILENCE", "b", "Bob")).await;
    c.ask(poll("SILENCE", "a", "Ana")).await;
    // Not at once, so that the second poll is still held when Bob's time is up.
    c.units(8).await;
    let held = c.send(poll("SILENCE", "a", "Ana")).await;
    let at = held.at;
    c.answer_between(held, at, 25, 25).await;
    let held = c.send(poll("SILENCE", "a", "Ana")).await;
    c.answer_between(held, since, 45, 50).await;
    c.ask(post("SILENCE", "b", typed("info"))).await;
    c.ask(poll("SILENCE", "b", "Bobby")).await;
    c.ask(poll("SILENCE", "a", "Ana")).await;
    c
}

async fn vanished(mut c: Case) -> Case {
    c.ask(poll("VANISHED", "a", "Ana")).await;
    c.ask(poll("VANISHED", "b", "Bob")).await;
    c.ask(poll("VANISHED", "a", "Ana")).await;
    let since = Instant::now();
    let held = c.hold(poll("VANISHED", "b", "Bob")).await;
    drop(held);
    c.note("Bob's connection is closed; the relay counts his poll until it ends");
    c.units(5).await;
    for _ in 0..2 {
        let held = c.send(poll("VANISHED", "a", "Ana")).await;
        let at = held.at;
        c.answer_between(held, at, 25, 25).await;
    }
    let held = c.send(poll("VANISHED", "a", "Ana")).await;
    c.answer_between(held, since, 70, 75).await;
    c
}

/// Each person does one thing at 20 and 40 s; whether they are still there shows at 60.
async fn signs_of_life(mut c: Case) -> Case {
    type Sign = (&'static str, fn(&str) -> Vec<u8>);
    let signs: [Sign; 7] = [
        ("SIGNSEND", |r| post(r, "a", typed("info"))),
        ("SIGNBADJSON", |r| post(r, "a", "{")),
        ("SIGNDROPPED", |r| post(r, "a", typed("admin"))),
        ("SIGNBADLENGTH", |r| post_with(r, "a", "", "")),
        ("SIGNSHORT", |r| {
            post_with(r, "a", "Content-Length: 9\r\n", "{}")
        }),
        ("SIGNVERSION", |r| {
            get(&format!("/r/{r}/poll?id=a&v=1")).into_bytes()
        }),
        ("SIGNNONE", |_| get("/").into_bytes()),
    ];
    for (room, _) in signs {
        c.ask(poll(room, "a", "Ana")).await;
    }
    for _ in 0..2 {
        c.units(20).await;
        for (room, sign) in signs {
            c.ask_and_stop(sign(room)).await;
        }
    }
    c.units(20).await;
    for (room, _) in signs {
        c.ask(post(room, "a", typed("info"))).await;
    }
    c
}

async fn full_then_empty(mut c: Case) -> Case {
    for i in 1..=20 {
        let asked = c.send_quietly(poll("CROWD", &format!("p{i}"), "P")).await;
        asked.quietly().await;
    }
    c.ask(poll("CROWD", "late", "Late")).await;
    c.units(56).await;
    c.ask(poll("CROWD", "late", "Late")).await;
    c
}

async fn two_leave(mut c: Case) -> Case {
    for (id, name) in [("a", "Ana"), ("b", "Bob"), ("c", "Cid")] {
        c.ask(poll("BOTH", id, name)).await;
    }
    c.ask(poll("BOTH", "a", "Ana")).await;
    // Ana holds no poll when it happens: it could be let go between the two departures.
    for _ in 0..2 {
        c.units(20).await;
        c.ask(post("BOTH", "a", typed("info"))).await;
    }
    c.units(12).await;
    c.ask(poll("BOTH", "a", "Ana")).await;
    c
}

async fn flood_window(mut c: Case) -> Case {
    c.ask(poll("WINDOW", "a", "Ana")).await;
    c.ask(poll("WINDOW", "b", "Bob")).await;
    let start = Instant::now();
    // Three at 0 s and two at 5 s. Room for three again past 10 s, and for the other two past 15 s.
    for (at, count) in [
        (0, 3),
        (5000, 2),
        (9500, 1),
        (10500, 4),
        (14500, 1),
        (15500, 3),
    ] {
        sleep(Duration::from_millis(at).saturating_sub(start.elapsed())).await;
        for i in 0..count {
            let text = format!(r#"{{"type":"chat","text":"{i} at {at} ms"}}"#);
            c.ask(post("WINDOW", "b", text)).await;
        }
    }
    c.ask(poll("WINDOW", "a", "Ana")).await;
    c
}
