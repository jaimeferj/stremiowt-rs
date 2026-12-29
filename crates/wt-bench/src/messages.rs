//! What each message our app sends costs: bytes and processor time. See `docs/BENCH.md`.

use std::fmt::Write;
use std::time::Duration;

use rand::{Rng, SeedableRng, rngs::StdRng};
use wt_fast::host::{Kept, ToRelay};
use wt_interop::script::video_key;
use wt_protocol::room::{Subtitle, SubtitleSource};
use wt_protocol::{Msg, json, room};

use crate::clock::unix_ms;
use crate::report::grouped;
use crate::room::{FILM, NAMES, Protocol};
use crate::turns::{Act, Cost, Room, median, playing_for, with_source};

/// New rooms, so that one with bad luck does not count.
const ROOMS: usize = 20;
/// How often each message is said in each. The first time is not counted: a stream knows most messages already. No more
/// than 5 with that one, or the relay drops the chat.
const TIMES: usize = 4;

/// Whose connection it goes through, in a room of two.
#[derive(Clone, Copy, PartialEq)]
enum By {
    /// The host's own way to the relay is inside the computer, so only what the guest receives counts.
    Host,
    Guest,
    /// Each half of the times.
    Both,
}

struct Kind {
    name: &'static str,
    what: &'static str,
    by: By,
    /// In a film of two hours for two people. A guess, close to `Situation::times`, but for `sync` and `beat`.
    times: f64,
}

const fn kind(name: &'static str, what: &'static str, by: By, times: f64) -> Kind {
    Kind {
        name,
        what,
        by,
        times,
    }
}

const BEAT: &str = "beat";
const KINDS: [Kind; 19] = [
    kind("sync", "where the film is, every 5 s", By::Host, 1440.0),
    kind(BEAT, "still there, every 15 s", By::Guest, 480.0),
    kind("pause", "", By::Both, 12.0),
    kind("play", "", By::Both, 12.0),
    kind("seek", "a jump", By::Both, 36.0),
    kind("open", "another film", By::Both, 2.0),
    kind("buffer on", "loading, and how far", By::Guest, 9.0),
    kind("buffer off", "loaded", By::Guest, 3.0),
    kind("wait", "everyone waits", By::Host, 9.0),
    kind("go", "everyone goes on", By::Host, 3.0),
    kind("chat", "", By::Both, 30.0),
    kind("info", "which Stremio it is", By::Both, 2.0),
    kind("need-sync", "where is the film?", By::Guest, 2.0),
    kind("rs-subtitle", "a subtitle for everyone", By::Both, 1.0),
    kind("rs-subtitle-part", "a piece of its text", By::Both, 10.0),
    kind("roulette-spin", "a draw, 12 films", By::Host, 1.0),
    kind("host-ask", "will you be the host?", By::Host, 1.0),
    kind("host-answer", "yes", By::Guest, 1.0),
    kind("host-pass", "give the role back", By::Guest, 1.0),
];

const TALK: [&str; 5] = [
    "¿Se oye bien?",
    "No me lo puedo creer, si lo acababa de decir",
    "jajaja",
    "Esperad, que voy a por palomitas y vuelvo",
    "Vale, ya está, dale cuando quieras",
];

/// Draws as our roulette posts them.
const DRAWS: &str = include_str!("../../wt-roulette/tests/golden/played/modes-nobody.tsv");

fn draws() -> Vec<Msg> {
    let posted = DRAWS.lines().filter_map(|line| line.split_once("\tpost\t"));
    posted
        .filter(|(_, text)| text.contains("\"type\":\"roulette-spin\""))
        .filter_map(|(_, text)| {
            // The posters of a real catalog have longer addresses than those of the test.
            let text = text
                .replace("//img.test/", "//posters.example.test/poster/small/tt9000")
                .replace(".jpg", "/img");
            json::parse_msg(&text).ok().flatten()
        })
        .filter(|draw| draw.arr("items").is_some_and(|films| films.len() == 12))
        .collect()
}

fn hex(dice: &mut StdRng, digits: usize) -> String {
    let digit = |_| char::from(b"0123456789abcdef"[dice.random_range(0..16)]);
    (0..digits).map(digit).collect()
}

/// The message as it is said, and what makes the program say it. The contents are others each time, as in a real room:
/// a stream makes little of what it has seen before.
fn example(kind: &str, last: usize, number: usize, dice: &mut StdRng) -> (Msg, Act) {
    let film = |msg| with_source(msg, FILM);
    // Somewhere in the film, in milliseconds, with the digits that a real player gives.
    let time = dice.random_range(1_000_000_000..7_000_000_000_u64) as f64 / 1000.0;
    let from_page = |msg: Msg| (msg.clone(), Act::Page(msg));
    let posted = |msg: Msg| (msg.clone(), Act::Post(msg));
    let slow = NAMES[1].to_owned();
    let subtitle_id = || hex(&mut StdRng::seed_from_u64(number as u64), 16);
    match kind {
        "sync" => (
            room::sync(playing_for(Duration::ZERO), false),
            Act::Time(5.001),
        ),
        BEAT => (Msg::new(), Act::Time(5.001)),
        "pause" | "play" => from_page(film(Msg::typed(kind).with("time", time))),
        "seek" => from_page(film(
            Msg::typed(kind).with("time", time).with("paused", false),
        )),
        "open" => {
            let other = FILM.replace(&"a".repeat(40), &hex(dice, 40));
            let other = other.replace("tt0111161", &format!("tt{:07}", 100_000 + number));
            from_page(with_source(Msg::typed(kind).with("private", false), &other))
        }
        "buffer on" => {
            let progress = dice.random_range(10..100);
            let msg = Msg::typed("buffer").with("on", true);
            from_page(film(msg.with("progress", progress)))
        }
        "buffer off" => {
            let msg = Msg::typed("buffer").with("on", false);
            from_page(film(msg.with("time", time)))
        }
        "wait" => {
            let progress = Msg::new().with(&slow, dice.random_range(10..100));
            posted(room::wait(&[slow], progress))
        }
        "go" => {
            let state = playing_for(Duration::from_millis(number as u64 * 1237));
            posted(room::go(false, Some(&state), Some(time)))
        }
        "chat" => {
            let msg = room::chat(TALK[number % TALK.len()], None);
            let said = Msg::typed("chat").with("text", msg.str("text"));
            (msg, Act::Page(said))
        }
        "info" => posted(room::info("5")),
        "need-sync" => from_page(room::need_sync()),
        "rs-subtitle" => posted(room::subtitle(
            &Subtitle {
                id: subtitle_id(),
                seq: unix_ms() / 1000 + number as i64,
                by: NAMES[1].to_owned(),
                video: video_key(FILM),
                length: 8_520_512.0,
                name: "OpenSubtitles v3".to_owned(),
                lang: "spa".to_owned(),
                source: SubtitleSource::Text {
                    item_hash: Some(hex(dice, 4)),
                    text_hash: hex(dice, 64),
                },
            },
            None,
        )),
        "rs-subtitle-part" => {
            const BASE64: &[u8] =
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
            // As much as fits in one piece.
            let digits = (0..7920).map(|_| char::from(BASE64[dice.random_range(0..64)]));
            let data: String = digits.collect();
            posted(room::subtitle_part(&subtitle_id(), 3, 10, &data))
        }
        "roulette-spin" => {
            let draws = draws();
            posted(draws[number % draws.len()].clone())
        }
        "host-ask" => {
            let asked = NAMES[last];
            let msg = ToRelay::Ask(Some(asked.to_owned())).into_msg();
            (msg, Act::Ask(asked))
        }
        "host-answer" => (ToRelay::Answer(true).into_msg(), Act::SayYes),
        "host-pass" => {
            let kept = Kept::default();
            (ToRelay::Pass { to: None, kept }.into_msg(), Act::GiveBack)
        }
        _ => unreachable!("every kind has an example"),
    }
}

/// Who says it and who hears it.
fn who(kind: &Kind, last: usize) -> (usize, usize) {
    match kind.name {
        // Only the person asked and the host hear of these.
        "host-answer" | "host-pass" => (last, 0),
        _ if kind.by == By::Host => (0, last),
        _ if last == 1 => (1, 0),
        _ => (1, last),
    }
}

fn length(msg: &Msg) -> f64 {
    json::write_msg(msg).map_or(0, |text| text.len()) as f64
}

/// What 3.6 adds to a message, without the digits of its length. It does not compress, so the rest is the message.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Envelope {
    /// The request with the message, and the answer.
    sent: f64,
    /// The answer with the message, and the next request.
    received: f64,
}

fn digits(length: f64) -> f64 {
    length.to_string().len() as f64
}

/// As the relay passes it on: in a list, and with who said it.
fn passed_on(msg: &Msg, from: &str) -> f64 {
    length(&msg.clone().with("from", from)) + 2.0
}

impl Envelope {
    fn sent(self, msg: &Msg) -> f64 {
        self.sent + length(msg) + digits(length(msg))
    }

    fn received(self, msg: &Msg, from: &str) -> f64 {
        let list = passed_on(msg, from);
        self.received + list + digits(list)
    }

    /// From a real room with sockets.
    fn measure(text: &str) -> Result<Self, String> {
        let mut builder = tokio::runtime::Builder::new_current_thread();
        let runtime = builder.enable_all().start_paused(true).build();
        runtime.map_err(|e| e.to_string())?.block_on(async {
            let mut room = crate::room::Room::new(Protocol::Old)
                .await
                .map_err(|e| e.to_string())?;
            for _ in 0..2 {
                room.join().await.map_err(|e| e.to_string())?;
            }
            // Joining is over, and the next sync is more than a second away.
            room.pass(22.0).await;
            room.reset();
            let msg = room::chat(text, None);
            let [one, other] = room.guests() else {
                return Err("there are two guests".to_owned());
            };
            one.post(msg.clone());
            room.pass(0.5).await;
            let all = |person: &crate::room::Person| {
                let meter = person.link.meter();
                (meter.sent.bytes + meter.received.bytes) as f64
            };
            let list = passed_on(&msg, one.name);
            let envelope = Self {
                sent: all(one) - length(&msg) - digits(length(&msg)),
                received: all(other) - list - digits(list),
            };
            if envelope.sent <= 0.0 || envelope.received <= 0.0 {
                return Err("in 3.6 the message did not arrive".to_owned());
            }
            Ok(envelope)
        })
    }
}

/// The medians for one kind of message.
#[derive(Debug, Default)]
struct Row {
    contents: f64,
    /// Sent and received. `None` for what 3.6 does not have.
    old: Option<(f64, f64)>,
    /// In a room of four, but for `relay_of_two`.
    ours: Cost,
    relay_of_two: f64,
}

fn measure(rooms: usize) -> Result<Vec<Row>, String> {
    let envelope = Envelope::measure(TALK[0])?;
    let mut old = vec![Vec::new(); KINDS.len()];
    let mut contents = vec![Vec::new(); KINDS.len()];
    let mut two = vec![Vec::new(); KINDS.len()];
    let mut four = vec![Vec::new(); KINDS.len()];
    for index in 0..rooms {
        let mut dice = StdRng::seed_from_u64(index as u64);
        for (people, costs) in [(2, &mut two), (4, &mut four)] {
            let room = Room::new(people)?;
            let last = room.last();
            for _ in 0..60 {
                room.pass(5.001);
            }
            for time in 0..=TIMES {
                for (at, kind) in KINDS.iter().enumerate() {
                    let number = index * (TIMES + 1) + time;
                    let (msg, act) = example(kind.name, last, number, &mut dice);
                    let (from, to) = who(kind, last);
                    if kind.name == BEAT {
                        // It comes 15 s after the last thing they said.
                        room.act(from, Act::Page(room::need_sync()));
                        room.pass(10.0);
                    }
                    let cost = room.say(from, to, act);
                    if cost.sent == 0.0 || cost.received == 0.0 && kind.name != BEAT {
                        let name = kind.name;
                        return Err(format!(
                            "{name}, time {time} in room {index} of {people}, did not arrive: {cost:?}"
                        ));
                    }
                    if kind.name == "rs-subtitle" {
                        let need = Msg::typed("subtitle-need").with("id", msg.str("id"));
                        if room.act(to, Act::Page(need)) == 0 {
                            return Err("the receiver could not ask for the subtitle".to_owned());
                        }
                    }
                    if time > 0 {
                        costs[at].push(cost);
                        // A beat is binary: two u32s, not JSON.
                        contents[at].push(if kind.name == BEAT { 8.0 } else { length(&msg) });
                        let from = NAMES[from];
                        old[at].push((envelope.sent(&msg), envelope.received(&msg, from)));
                    }
                    if kind.name == "open" {
                        // Everyone else has it too, so nobody is waited for.
                        for person in (0..=last).filter(|person| *person != from) {
                            room.act(person, Act::Page(room::need_sync()));
                        }
                    }
                    room.pass(1.0);
                }
                for _ in 0..12 {
                    room.pass(5.001);
                }
            }
        }
    }
    let of = |costs: &[Cost], part: fn(&Cost) -> f64| median(costs.iter().map(part).collect());
    let row = |at: usize| Row {
        contents: median(contents[at].clone()),
        old: in_old(&KINDS[at]).then(|| {
            (
                median(old[at].iter().map(|(sent, _)| *sent).collect()),
                median(old[at].iter().map(|(_, received)| *received).collect()),
            )
        }),
        ours: Cost {
            sent: of(&four[at], |c| c.sent),
            received: of(&four[at], |c| c.received),
            sender: of(&four[at], |c| c.sender),
            relay: of(&four[at], |c| c.relay),
            receiver: if KINDS[at].name == BEAT {
                0.0
            } else {
                of(&four[at], |c| c.receiver)
            },
        },
        relay_of_two: of(&two[at], |c| c.relay),
    };
    Ok((0..KINDS.len()).map(row).collect())
}

fn in_old(kind: &Kind) -> bool {
    kind.name != BEAT && !kind.name.starts_with("host-")
}

/// What goes through the guest's connection in a room of two.
fn on_the_network(by: By, (sent, received): (f64, f64)) -> f64 {
    match by {
        By::Host => received,
        By::Guest => sent,
        By::Both => (sent + received) / 2.0,
    }
}

pub fn table() -> Result<String, String> {
    let rows = measure(ROOMS)?;
    let mut text = String::from(
        "Bytes per message and estimated number of messages in a two-hour film:\n\n\
         | Message | Contents | 3.6: sent | 3.6: received | Ours: sent | Ours: received | In a film |\n\
         |---|---:|---:|---:|---:|---:|---:|\n",
    );
    let (mut old, mut ours, mut time) = (0.0, 0.0, 0.0);
    let bytes = |value: f64| match value {
        0.0 => "–".to_owned(),
        value => grouped(value),
    };
    for (kind, row) in KINDS.iter().zip(&rows) {
        let what = match kind.what {
            "" => String::new(),
            what => format!(": {what}"),
        };
        let was = row.old.unwrap_or_default();
        let is = (row.ours.sent, row.ours.received);
        old += kind.times * on_the_network(kind.by, was);
        ours += kind.times * on_the_network(kind.by, is);
        time += kind.times * (row.ours.sender + row.relay_of_two + row.ours.receiver);
        let _ = writeln!(
            text,
            "| `{}`{what} | {} | {} | {} | {} | {} | {} |",
            kind.name,
            bytes(row.contents),
            bytes(was.0),
            bytes(was.1),
            bytes(is.0),
            bytes(is.1),
            grouped(kind.times),
        );
    }
    text.push_str(
        "\nProcessor time per message on our streams (µs):\n\n\
         | Message | Sender | Relay, 2 people | Relay, 4 people | Receiver |\n\
         |---|---:|---:|---:|---:|\n",
    );
    for (kind, row) in KINDS.iter().zip(&rows) {
        let receiver = match kind.name {
            BEAT => "–".to_owned(),
            _ => format!("{:.0}", row.ours.receiver),
        };
        let _ = writeln!(
            text,
            "| `{}` | {:.0} | {:.0} | {:.0} | {receiver} |",
            kind.name, row.ours.sender, row.relay_of_two, row.ours.relay,
        );
    }
    let _ = write!(
        text,
        "\nEstimate for two hours and two people: {:.0} ms of processor time, and {} KB on the \
         network ({} KB in 3.6).",
        time / 1000.0,
        grouped(ours / 1000.0),
        grouped(old / 1000.0),
    );
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_source_is_shared_as_on_the_page() {
        use wt_interop::script::{Answer, Script, Shell};

        let mut page = Script::new(Shell::Five, 0);
        page.install_plain("wt-bench");
        page.go(0, FILM);
        let Answer::Value(state) = page.eval(10_000, "window.__wt && window.__wt.state()") else {
            panic!("the player has no state");
        };
        let state = json::parse_msg(&state).unwrap().unwrap();
        let sample = playing_for(Duration::ZERO);
        for field in ["hash", "v5"] {
            assert_eq!(sample.str(field), state.str(field));
        }
    }

    #[test]
    fn every_message_arrives_and_is_the_one_we_think() {
        let rows = measure(1).unwrap();
        for (kind, row) in KINDS.iter().zip(&rows) {
            if kind.name == BEAT {
                assert_eq!((row.contents, row.ours.sent), (8.0, 34.0));
                assert_eq!((row.ours.received, row.ours.receiver), (0.0, 0.0));
                continue;
            }
            // A person's own messages are not compressed. The rest is a frame, a beat and what the relay answers.
            let around = row.ours.sent - row.contents;
            let most = match kind.name {
                "host-ask" | "host-answer" | "host-pass" => 200.0,
                // And whose actions it knows (`docs/FAST.md`, section 9).
                "sync" => 80.0,
                _ => 60.0,
            };
            assert!((1.0..most).contains(&around), "{}: {row:?}", kind.name);
        }
    }

    #[test]
    fn what_3_6_adds_does_not_depend_on_the_message() {
        let long = "¿Se oye bien? ".repeat(20);
        let envelope = Envelope::measure("a").unwrap();
        assert_eq!(envelope, Envelope::measure(long.trim()).unwrap());
    }
}
