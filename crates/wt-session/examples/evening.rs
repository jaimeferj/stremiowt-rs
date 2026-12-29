//! An evening through a real tunnel, to try by hand: does the stream stay open, does everything arrive, and how fast?
//! It uses the Internet and takes as long as it says. In one terminal, a room, which prints LOCAL PUBLIC ROOM:
//! `cargo run -p wt-invite --example host -- <data dir>`. In another one:
//! `cargo run --release -p wt-session --example evening -- LOCAL PUBLIC ROOM MINUTES`.
//!
//! Ana is the host and next to the relay. Bea comes through the tunnel with our program. Carl does too, but asks and
//! posts as in 3.6. All three are here, so there is one clock and the delays are exact.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, sleep_until};
use wt_i18n::Texts;
use wt_ports::{Page, PageError, PageEvent, RoomPort, RoulettePort};
use wt_protocol::{Msg, PROTOCOL_VERSION, Value, json};
use wt_session::{Session, SessionConfig};

/// No type of 3.6: the relay passes it on, has no limit for it, and the session gives it to the page.
const KIND: &str = "x-evening";
/// As often as the host's syncs.
const EVERY: Duration = Duration::from_secs(5);
/// Two at once, as when someone pauses and jumps. In 3.6 the second one waits for the next poll.
const APART: Duration = Duration::from_millis(30);
/// Of every ten minutes. In the others nobody says anything, for longer than Cloudflare keeps a silent connection.
const TALKING: u64 = 6;

fn unix_ms() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_millis() as i64)
}

/// From whom, to whom, and whether it was the second of two.
type Way = (String, &'static str, bool);

#[derive(Default)]
struct Trips {
    times: HashMap<i64, u32>,
    delays: Vec<Duration>,
    /// How wrong the time was that the page got for it, in ms.
    wrong: Vec<i64>,
}

#[derive(Default)]
struct Book {
    said: Mutex<HashMap<(String, i64), (Instant, i64)>>,
    trips: Mutex<BTreeMap<Way, Trips>>,
}

impl Book {
    fn say(&self, who: &str, n: i64) -> Msg {
        let now = (Instant::now(), unix_ms());
        self.said.lock().unwrap().insert((who.to_owned(), n), now);
        Msg::new().with("type", KIND).with("n", n)
    }

    fn heard(&self, who: &'static str, msg: &Msg) {
        if msg.kind() != Some(KIND) {
            return;
        }
        let number = |key| msg.get(key).and_then(|n| n.to_f64().ok());
        let (from, n) = (msg.from_name().to_owned(), number("n").unwrap_or(-1.0));
        let n = n as i64;
        let Some(&(said, at)) = self.said.lock().unwrap().get(&(from.clone(), n)) else {
            return;
        };
        let mut trips = self.trips.lock().unwrap();
        let trips = trips.entry((from, who, n % 2 == 1)).or_default();
        *trips.times.entry(n).or_default() += 1;
        trips.delays.push(said.elapsed());
        if let Some(told) = number("receivedAt") {
            trips.wrong.push((told as i64 - at).abs());
        }
    }

    fn print(&self) {
        println!(
            "from to        arrived    twice  delay in ms: middle  1 in 20  longest  time wrong by: middle  longest"
        );
        let said = self.said.lock().unwrap();
        for ((from, to, second), trips) in &mut *self.trips.lock().unwrap() {
            let sent = said
                .keys()
                .filter(|(who, n)| who == from && (n % 2 == 1) == *second)
                .count();
            let twice = trips.times.values().filter(|times| **times > 1).count();
            trips.delays.sort();
            trips.wrong.sort_unstable();
            let delay = |part: usize| {
                let last = trips.delays.len() - 1;
                trips.delays[last * part / 20].as_millis()
            };
            let which = if *second { "second" } else { "first" };
            let wrong = |i: usize| trips.wrong.get(i).map_or("-".to_owned(), i64::to_string);
            println!(
                "{from:4} {to:4} {which:6} {:4}/{sent:<4} {twice:5} {:>20} {:>8} {:>8} {:>22} {:>8}",
                trips.times.len(),
                delay(10),
                delay(19),
                delay(20),
                wrong(trips.wrong.len() / 2),
                wrong(trips.wrong.len().wrapping_sub(1)),
            );
        }
    }
}

struct Listener(&'static str, Arc<Book>);

#[async_trait]
impl Page for Listener {
    async fn eval(&self, js: &str) -> Result<Value, PageError> {
        let told = js
            .strip_prefix("window.__wt && window.__wt.onNode(")
            .and_then(|js| js.strip_suffix(")"));
        if let Some(Ok(Some(msg))) = told.map(json::parse_msg) {
            self.1.heard(self.0, &msg);
        }
        Ok(Value::Null)
    }
}

struct NoRoulette;

impl RoulettePort for NoRoulette {
    fn on_room(&self, _: &str, _: Msg) {}
    fn on_page(&self, _: &str, _: Msg) {}
    fn on_watched(&self, _: &str) {}
    fn hand_over(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }
    fn take_over(&self, _: &[String]) {}
}

/// Our program, with a page that only listens.
struct Ours {
    name: &'static str,
    port: Arc<dyn RoomPort>,
    _session: Session,
    _page: mpsc::UnboundedSender<PageEvent>,
}

impl Ours {
    fn join(name: &'static str, server: &str, room: &str, book: &Arc<Book>) -> Self {
        let (page, events) = mpsc::unbounded_channel();
        let _ = page.send(PageEvent::Attached);
        let config = SessionConfig {
            server: Some(server.to_owned()),
            streams: None,
            room: room.to_owned(),
            name: name.to_owned(),
            relay: None,
            client_id: None,
            texts: Texts::new("en"),
            gif_server: None,
            // Nothing listens there.
            streaming_server: "http://127.0.0.1:9".to_owned(),
        };
        let (out, port) = std::sync::mpsc::channel();
        let roulette = Box::new(move |port| {
            let _ = out.send(port);
            Arc::new(NoRoulette) as Arc<dyn RoulettePort>
        });
        let listener = Arc::new(Listener(name, book.clone()));
        let (session, _) = Session::start(config, listener, events, roulette);
        Self {
            name,
            port: port.recv().expect("the session makes the roulette at once"),
            _session: session,
            _page: page,
        }
    }

    async fn say_two(&self, book: &Book, n: i64) {
        self.port.post(book.say(self.name, n));
        sleep(APART).await;
        self.port.post(book.say(self.name, n + 1));
    }
}

/// What the original does, without the header that shows our program.
#[derive(Clone)]
struct Old {
    name: &'static str,
    http: reqwest::Client,
    room: String,
}

impl Old {
    async fn listen(self, book: Arc<Book>) {
        let url = format!(
            "{}/poll?id=evening{:09}&name={}&v={PROTOCOL_VERSION}",
            self.room,
            std::process::id(),
            self.name
        );
        loop {
            let answer = async {
                self.http
                    .get(&url)
                    .send()
                    .await?
                    .error_for_status()?
                    .text()
                    .await
            };
            match answer.await {
                Ok(text) => {
                    for msg in json::parse_msgs(&text).unwrap_or_default() {
                        book.heard(self.name, &msg);
                    }
                }
                Err(e) => {
                    tracing::warn!("{}: a poll failed: {}", self.name, e.without_url());
                    sleep(Duration::from_millis(1500)).await;
                }
            }
        }
    }

    async fn say_two(&self, book: &Book, n: i64) {
        let url = format!("{}/send?id=evening{:09}", self.room, std::process::id());
        for n in [n, n + 1] {
            let Ok(body) = json::write_msg(&book.say(self.name, n)) else {
                return;
            };
            let sent = self.http.post(&url).body(body).send().await;
            if let Err(e) = sent.and_then(reqwest::Response::error_for_status) {
                tracing::warn!("{}: a post failed: {}", self.name, e.without_url());
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt()
        .with_env_filter("warn,evening=info,wt_session::line=debug")
        .with_writer(std::io::stderr)
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [local, public, room, minutes] = &args[..] else {
        return Err("LOCAL PUBLIC ROOM MINUTES, please".into());
    };
    let minutes: u64 = minutes.parse()?;
    let book = Arc::new(Book::default());

    let ana = Ours::join("Ana", local, room, &book);
    let bea = Ours::join("Bea", public, room, &book);
    let carl = Old {
        name: "Carl",
        http: reqwest::Client::builder()
            .http1_only()
            .timeout(Duration::from_secs(40))
            .build()?,
        room: format!("{public}/r/{room}"),
    };
    tokio::spawn(carl.clone().listen(book.clone()));
    // Everyone is in, and what was opened stays open.
    sleep(Duration::from_secs(10)).await;

    let start = Instant::now();
    for turn in 0.. {
        let at = EVERY * turn;
        let minute = at.as_secs() / 60;
        if minute >= minutes {
            break;
        }
        sleep_until(start + at).await;
        if turn % 120 == 0 {
            tracing::info!("minute {minute} of {minutes}");
        }
        if minute % 10 < TALKING {
            let n = i64::from(turn) * 2;
            ana.say_two(&book, n).await;
            sleep(Duration::from_millis(1600)).await;
            bea.say_two(&book, n).await;
            sleep(Duration::from_millis(1600)).await;
            carl.say_two(&book, n).await;
        }
    }
    sleep(EVERY).await;
    book.print();
    Ok(())
}
