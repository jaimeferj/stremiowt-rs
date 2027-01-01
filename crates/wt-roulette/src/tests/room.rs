//! Several people in one room, each with a roulette of their own, joined by something that does what the relay does.

use std::collections::HashSet;
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use tokio::sync::{Semaphore, mpsc};
use tokio::time::{Instant, sleep, timeout};
use wt_i18n::Texts;
use wt_ports::{PageError, RoomPort, RoulettePort};
use wt_protocol::{HOST_ONLY_TYPES, Msg, Value, json, room};

use super::{FakeCatalogue, Known};
use crate::game::ANSWERS;
use crate::{Roulette, RouletteConfig};

mod host;
mod together;

struct Room {
    seats: Mutex<Vec<Arc<Seat>>>,
    posted: mpsc::UnboundedSender<(String, Msg)>,
    catalogue: Arc<FakeCatalogue>,
    data: tempfile::TempDir,
}

struct Seat {
    room: Weak<Room>,
    name: String,
    /// The relay is here.
    home: bool,
    host: AtomicBool,
    history: Value,
    /// None for someone whose app never answers by itself.
    app: Mutex<Option<Arc<Roulette>>>,
    page: Mutex<Vec<Msg>>,
}

impl Room {
    async fn open() -> Arc<Room> {
        let (posted, mut queue) = mpsc::unbounded_channel::<(String, Msg)>();
        let room = Arc::new(Room {
            seats: Mutex::default(),
            posted,
            catalogue: FakeCatalogue::start().await,
            data: tempfile::tempdir().unwrap(),
        });
        let relay = Arc::downgrade(&room);
        tokio::spawn(async move {
            while let Some((from, msg)) = queue.recv().await {
                sleep(Duration::from_millis(5)).await;
                let Some(room) = relay.upgrade() else { return };
                room.pass_on(&from, msg);
            }
        });
        room
    }

    fn pass_on(&self, from: &str, mut msg: Msg) {
        let seats = self.seats.lock().unwrap().clone();
        let Some(sender) = seats.iter().find(|s| s.name == from) else {
            return;
        };
        let kind = msg.kind().unwrap().to_owned();
        let theirs = sender.is_host() || (sender.home && kind == "roulette-list");
        if kind == "rs-roulette-list" && !sender.home {
            return;
        }
        if !theirs && HOST_ONLY_TYPES.contains(&kind.as_str()) {
            return;
        }
        msg.set("from", from);
        for seat in seats.iter().filter(|s| s.name != from) {
            let app = seat.app.lock().unwrap().clone();
            if let Some(app) = app {
                app.on_room(&kind, msg.clone());
            }
        }
    }

    /// The first to come in is the host.
    fn enter(self: &Arc<Self>, name: &str, history: Value) -> Arc<Seat> {
        let seat = self.enter_silent(name, history);
        let data_dir = self.data.path().join(name);
        std::fs::create_dir(&data_dir).unwrap();
        let config = RouletteConfig {
            data_dir,
            catalog: self.catalogue.url.clone(),
            texts: Texts::new("fr"),
            open_url: Arc::new(|url| panic!("nobody asked for {url}")),
        };
        let app = Roulette::with_rng(config, seat.clone(), Box::new(Known(name.len() as u64)));
        *seat.app.lock().unwrap() = Some(app);
        seat
    }

    fn enter_silent(self: &Arc<Self>, name: &str, history: Value) -> Arc<Seat> {
        let mut seats = self.seats.lock().unwrap();
        let seat = Arc::new(Seat {
            room: Arc::downgrade(self),
            name: name.to_owned(),
            home: seats.is_empty(),
            host: seats.is_empty().into(),
            history,
            app: Mutex::new(None),
            page: Mutex::default(),
        });
        seats.push(seat.clone());
        seat
    }

    fn leave(&self, name: &str) {
        self.seats.lock().unwrap().retain(|s| s.name != name);
    }
}

#[async_trait::async_trait]
impl RoomPort for Seat {
    fn is_host(&self) -> bool {
        self.host.load(Relaxed)
    }
    fn is_home(&self) -> bool {
        self.home
    }
    fn my_name(&self) -> String {
        self.name.clone()
    }
    fn members(&self) -> Vec<String> {
        let room = self.room.upgrade().unwrap();
        let seats = room.seats.lock().unwrap();
        seats.iter().map(|s| s.name.clone()).collect()
    }
    fn host(&self) -> Option<String> {
        let room = self.room.upgrade().unwrap();
        let seats = room.seats.lock().unwrap();
        let host = seats.iter().find(|s| s.is_host());
        host.map(|s| s.name.clone())
    }
    fn post(&self, msg: Msg) {
        if let Some("roulette-votes" | "roulette-vetoed" | "roulette-open" | "roulette-error") =
            msg.kind()
            && self.is_host()
            && let Some(app) = &*self.app.lock().unwrap()
        {
            // The relay would not pass it on if the role went before it.
            assert!(app.hand_over().is_none(), "{msg:?}");
        }
        if let Some(room) = self.room.upgrade() {
            let sent = (self.name.clone(), as_it_arrives(&msg));
            room.posted.send(sent).unwrap();
        }
    }
    fn to_page(&self, msg: Msg) {
        self.page.lock().unwrap().push(as_it_arrives(&msg));
    }
    async fn eval(&self, _: &str) -> Result<Value, PageError> {
        Ok(self.history.clone())
    }
}

fn as_it_arrives(msg: &Msg) -> Msg {
    let text = json::write_msg(msg).unwrap();
    json::parse_msg(&text).unwrap().unwrap()
}

impl Seat {
    fn click(&self, msg: Msg) {
        let app = self.app.lock().unwrap().clone().unwrap();
        let kind = msg.kind().unwrap().to_owned();
        app.on_page(&kind, msg);
    }

    fn shown(&self, kind: &str) -> Vec<Msg> {
        let page = self.page.lock().unwrap();
        page.iter()
            .filter(|m| m.kind() == Some(kind))
            .cloned()
            .collect()
    }

    /// The `nth` message of a kind on this page, the first being 1, once it is there.
    async fn sees(&self, kind: &str, nth: usize) -> Msg {
        let there = async {
            loop {
                if let Some(msg) = self.shown(kind).into_iter().nth(nth - 1) {
                    return msg;
                }
                sleep(Duration::from_millis(10)).await;
            }
        };
        timeout(Duration::from_secs(70), there)
            .await
            .unwrap_or_else(|_| panic!("{} never sees {kind} number {nth}", self.name))
    }
}

/// Films watched long ago: `tt8…` have genres in the catalogue, `tt9…` are those it proposes.
fn watched(ids: impl IntoIterator<Item = u32>) -> Value {
    let film = |id: u32| {
        let film = Msg::new()
            .with("id", format!("tt{id}"))
            .with("type", "movie")
            .with("name", "Vu")
            .with("year", "2001")
            .with("poster", "")
            .with(
                "last",
                format!("200{}-06-01T12:00:00.000Z", 9 - id / 1_000_000),
            )
            .with("watched", "")
            .with("video", "");
        Value::Obj(film)
    };
    Value::Arr(ids.into_iter().map(film).collect())
}

const ANA: RangeInclusive<u32> = 8_000_001..=8_000_018;
const BOB: RangeInclusive<u32> = 8_000_010..=8_000_034;

fn turn() -> Msg {
    Msg::typed("roulette")
}

fn vote(yes: bool) -> Msg {
    Msg::typed("roulette-vote").with("yes", yes)
}

fn about(kind: &str, id: &str) -> Msg {
    Msg::typed(kind).with("id", id)
}

fn done(round: i32) -> Msg {
    Msg::typed("roulette-done").with("round", round)
}

fn ids(films: &[Value]) -> Vec<String> {
    let id = |film: &Value| film.as_obj().unwrap().str("id").unwrap().to_owned();
    films.iter().map(id).collect()
}

fn on_the_wheel(spin: &Msg) -> Vec<String> {
    ids(spin.arr("items").unwrap())
}

fn chosen(spin: &Msg) -> String {
    let winner = spin.get("winner").unwrap().to_i32().unwrap();
    on_the_wheel(spin)[winner as usize].clone()
}

fn number(msg: &Msg, key: &str) -> i32 {
    msg.get(key).unwrap().to_i32().unwrap()
}

#[tokio::test(start_paused = true)]
async fn the_same_wheel_for_all_and_the_film_opens() {
    let room = Room::open().await;
    let ana = room.enter("Ana", watched(ANA));
    let bob = room.enter("Bob", watched(BOB));
    let zoe = room.enter("Zoé", watched([]));
    let everyone = [&ana, &bob, &zoe];

    ana.click(turn());
    ana.click(turn());
    bob.click(turn());
    for (seat, by) in everyone.into_iter().zip(["toi", "Ana", "Ana"]) {
        assert_eq!(seat.sees("roulette-wait", 1).await.str("by"), Some(by));
    }
    let spin = ana.sees("roulette-spin", 1).await;
    for seat in everyone {
        let theirs = seat.sees("roulette-spin", 1).await;
        assert_eq!(theirs.flag("host"), seat.is_host());
        for key in ["round", "reels", "picks", "winner", "compat", "items"] {
            assert_eq!(theirs.get(key), spin.get(key), "{key} for {}", seat.name);
        }
    }
    let compat = spin.arr("compat").unwrap();
    assert_eq!(compat.len(), 1, "Zoé has no history to compare");

    ana.click(done(1));
    for seat in everyone {
        seat.sees("roulette-vote-open", 1).await;
    }
    ana.click(vote(true));
    bob.click(vote(false));
    zoe.click(vote(true));
    for seat in everyone {
        let result = seat.sees("roulette-votes", 4).await;
        assert_eq!((number(&result, "yes"), number(&result, "no")), (2, 1));
        assert_eq!(result.str("result"), Some("yes"));
        let open = seat.sees("roulette-open", 1).await;
        assert_eq!(open.str("id"), Some(chosen(&spin).as_str()));
        assert_eq!(number(&open, "picks"), 1);
    }

    // Neither the second click nor the guest's turned it again, and nothing comes twice.
    sleep(Duration::from_secs(90)).await;
    for seat in everyone {
        for (kind, times) in [
            ("roulette-wait", 1),
            ("roulette-spin", 1),
            ("roulette-vote-open", 1),
            ("roulette-votes", 4),
            ("roulette-open", 1),
            ("roulette-error", 0),
        ] {
            assert_eq!(seat.shown(kind).len(), times, "{kind} for {}", seat.name);
        }
    }

    // Each of us is asked about the film once we have watched it.
    zoe.app
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .on_watched(&chosen(&spin));
    assert_eq!(zoe.shown("roulette-feedback-ask").len(), 1);
    assert_eq!(bob.shown("roulette-feedback-ask").len(), 0);
}

#[tokio::test(start_paused = true)]
async fn no_film_that_someone_saw() {
    let room = Room::open().await;
    let ana = room.enter("Ana", watched(ANA));
    ana.click(turn());
    let alone = on_the_wheel(&ana.sees("roulette-spin", 1).await);

    let odd = (9_000_001..9_000_600).step_by(2);
    room.enter("Bob", watched(BOB.chain(odd)));
    ana.click(turn());
    let together = on_the_wheel(&ana.sees("roulette-spin", 2).await);
    let is_odd = |id: &String| id.ends_with(['1', '3', '5', '7', '9']);
    assert!(alone.iter().any(is_odd), "{alone:?}");
    assert!(!together.iter().any(is_odd), "{together:?}");
}

#[tokio::test(start_paused = true)]
async fn one_veto_each_and_the_film_is_not_proposed_again() {
    let room = Room::open().await;
    let ana = room.enter("Ana", watched(ANA));
    let bob = room.enter("Bob", watched(BOB));
    let zoe = room.enter("Zoé", watched([]));
    let veto = || Msg::typed("roulette-veto");

    ana.click(turn());
    let refused = chosen(&bob.sees("roulette-spin", 1).await);
    ana.click(done(1));
    bob.sees("roulette-vote-open", 1).await;
    bob.click(veto());
    for seat in [&ana, &bob, &zoe] {
        let vetoed = seat.sees("roulette-vetoed", 1).await;
        assert_eq!(vetoed.str("by"), Some("Bob"));
    }
    // The vote is over.
    zoe.click(vote(true));
    sleep(Duration::from_secs(20)).await;
    assert!(ana.shown("roulette-votes").is_empty());
    assert!(ana.shown("roulette-open").is_empty());

    for nth in 2..8 {
        ana.click(turn());
        for (seat, veto_left) in [(&ana, true), (&bob, false), (&zoe, true)] {
            let spin = seat.sees("roulette-spin", nth).await;
            assert_eq!(spin.flag("vetoLeft"), veto_left, "{}", seat.name);
            assert!(!on_the_wheel(&spin).contains(&refused));
        }
        bob.click(veto());
    }
    sleep(Duration::from_secs(1)).await;
    assert_eq!(zoe.shown("roulette-vetoed").len(), 1);

    ana.click(veto());
    let vetoed = |by: &str| (by.to_owned(), 2);
    for (seat, (by, nth)) in [(&ana, vetoed("toi")), (&zoe, vetoed("Ana"))] {
        let seen = seat.sees("roulette-vetoed", nth).await;
        assert_eq!(seen.str("by"), Some(by.as_str()));
    }
}

#[tokio::test(start_paused = true)]
async fn someone_leaves_in_the_middle() {
    let room = Room::open().await;
    let ana = room.enter("Ana", watched(ANA));
    let bob = room.enter("Bob", watched(BOB));
    room.enter_silent("Zoé", watched([]));

    let asked = Instant::now();
    ana.click(turn());
    bob.sees("roulette-wait", 1).await;
    room.leave("Zoé");
    // The host asked three people, so it waits for the third as long as it would for anyone.
    let spin = bob.sees("roulette-spin", 1).await;
    let waited = asked.elapsed().as_secs_f64();
    assert!((8.0..9.0).contains(&waited), "{waited}");
    assert_eq!(spin.arr("compat").unwrap().len(), 1);

    // Two are left, so two votes are everyone.
    ana.click(done(1));
    bob.sees("roulette-vote-open", 1).await;
    let voting = Instant::now();
    ana.click(vote(false));
    bob.click(vote(false));
    let result = bob.sees("roulette-votes", 3).await;
    assert_eq!(result.str("result"), Some("no"));
    assert!(voting.elapsed() < Duration::from_secs(2));

    // The next turn does not wait for who left.
    let asked = Instant::now();
    ana.click(turn());
    let next = bob.sees("roulette-spin", 2).await;
    assert!(asked.elapsed() < Duration::from_secs(2));
    assert!(!on_the_wheel(&next).contains(&chosen(&spin)));
}

#[tokio::test(start_paused = true)]
async fn answers_for_an_old_round_do_not_count() {
    let room = Room::open().await;
    let ana = room.enter("Ana", watched(ANA));
    let bob = room.enter("Bob", watched(BOB));
    let zoe = room.enter_silent("Zoé", watched([]));
    let taste = |round| {
        let genres = Msg::new().with("Drama", 1.0).with("Crime", 0.5);
        room::roulette_taste(round, genres, 30)
    };
    let pairs = |spin: &Msg| spin.arr("compat").unwrap().len();

    ana.click(turn());
    assert_eq!(pairs(&bob.sees("roulette-spin", 1).await), 1);

    // Zoé's answer to the first turn comes during the second.
    let asked = Instant::now();
    ana.click(turn());
    bob.sees("roulette-wait", 2).await;
    zoe.post(taste(1));
    let spin = bob.sees("roulette-spin", 2).await;
    assert!(asked.elapsed() >= Duration::from_secs(8));
    assert_eq!(pairs(&spin), 1);

    ana.click(done(1));
    sleep(Duration::from_secs(1)).await;
    assert!(ana.shown("roulette-vote-open").is_empty());
    ana.click(done(2));
    bob.sees("roulette-vote-open", 1).await;
    zoe.post(room::roulette_vote(1, true));
    zoe.post(room::roulette_veto(1));
    zoe.post(room::roulette_vote(2, false));
    let votes = bob.sees("roulette-votes", 1).await;
    assert_eq!((number(&votes, "yes"), number(&votes, "no")), (0, 1));
    assert!(ana.shown("roulette-vetoed").is_empty());

    // On time, she counts.
    ana.click(turn());
    bob.sees("roulette-wait", 3).await;
    zoe.post(taste(3));
    let spin = bob.sees("roulette-spin", 3).await;
    assert_eq!(pairs(&spin), 3);
}

#[tokio::test(start_paused = true)]
async fn one_list_for_the_room() {
    let room = Room::open().await;
    let ana = room.enter("Ana", watched(ANA));
    let bob = room.enter("Bob", watched(BOB));
    let zoe = room.enter("Zoé", watched([]));
    let everyone = [&ana, &bob, &zoe];
    let films = |list: &Msg| ids(list.arr("films").unwrap());

    bob.click(about("roulette-list-add", "tt8000001"));
    for seat in everyone {
        let list = seat.sees("roulette-list", 1).await;
        assert_eq!(films(&list), ["tt8000001"]);
        assert_eq!(list.flag("host"), seat.is_host());
        let film = list.arr("films").unwrap()[0].as_obj().unwrap();
        assert_eq!(film.str("by"), Some("Bob"));
    }
    ana.click(about("roulette-list-add", "tt8000002"));
    zoe.sees("roulette-list", 2).await;
    zoe.click(about("roulette-list-remove", "tt8000001"));
    for seat in everyone {
        assert_eq!(films(&seat.sees("roulette-list", 3).await), ["tt8000002"]);
    }

    // Chosen from the list, voted, opened: then it is no longer on it.
    ana.click(turn().with("source", "list"));
    let spin = zoe.sees("roulette-spin", 1).await;
    assert_eq!(on_the_wheel(&spin), ["tt8000002"]);
    ana.click(about("roulette-go", "tt8000002"));
    for seat in everyone {
        seat.sees("roulette-open", 1).await;
        assert!(films(&seat.sees("roulette-list", 4).await).is_empty());
    }

    // Only the host clears it.
    bob.click(about("roulette-list-add", "tt8000003"));
    zoe.sees("roulette-list", 5).await;
    zoe.click(Msg::typed("roulette-list-clear"));
    zoe.click(Msg::typed("roulette-list-get"));
    assert_eq!(films(&zoe.sees("roulette-list", 6).await), ["tt8000003"]);
    ana.click(Msg::typed("roulette-list-clear"));
    assert!(films(&zoe.sees("roulette-list", 7).await).is_empty());
}

#[tokio::test(start_paused = true)]
async fn nothing_happens_once_the_session_is_over() {
    let room = Room::open().await;
    let ana = room.enter("Ana", watched(ANA));
    let bob = room.enter("Bob", watched(BOB));
    ana.click(turn());
    bob.sees("roulette-spin", 1).await;
    // The vote would open by itself after 30 s.
    *ana.app.lock().unwrap() = None;
    sleep(Duration::from_secs(60)).await;
    assert!(ana.shown("roulette-vote-open").is_empty());
    assert!(bob.shown("roulette-vote-open").is_empty());
}

/// The seeds are fixed in the other tests. Here each app takes its own.
#[tokio::test(start_paused = true)]
async fn draws_differ_without_a_seed() {
    let mut winners = HashSet::new();
    for _ in 0..12 {
        let room = Room::open().await;
        let seat = room.enter_silent("Ana", watched(ANA));
        let config = RouletteConfig {
            data_dir: room.data.path().to_owned(),
            catalog: room.catalogue.url.clone(),
            texts: Texts::new("fr"),
            open_url: Arc::new(|_| {}),
        };
        *seat.app.lock().unwrap() = Some(Roulette::new(config, seat.clone()));
        seat.click(turn());
        winners.insert(chosen(&seat.sees("roulette-spin", 1).await));
    }
    assert!(winners.len() > 1);
}

/// Someone whose page hangs until it may go on.
struct Hangs {
    questions: Mutex<usize>,
    goes_on: Semaphore,
    posted: mpsc::UnboundedSender<Msg>,
}

#[async_trait::async_trait]
impl RoomPort for Hangs {
    fn is_host(&self) -> bool {
        false
    }
    fn is_home(&self) -> bool {
        false
    }
    fn my_name(&self) -> String {
        "Bob".to_owned()
    }
    fn members(&self) -> Vec<String> {
        vec!["Ana".to_owned(), "Bob".to_owned()]
    }
    fn host(&self) -> Option<String> {
        None
    }
    fn post(&self, msg: Msg) {
        self.posted.send(msg).unwrap();
    }
    fn to_page(&self, _: Msg) {}
    async fn eval(&self, _: &str) -> Result<Value, PageError> {
        *self.questions.lock().unwrap() += 1;
        let _on = self.goes_on.acquire().await.unwrap();
        Ok(Value::Null)
    }
}

#[tokio::test(start_paused = true)]
async fn a_host_who_asks_a_lot_does_not_fill_a_page_that_hangs() {
    let data = tempfile::tempdir().unwrap();
    let (posted, mut answers) = mpsc::unbounded_channel();
    let bob = Arc::new(Hangs {
        questions: Mutex::new(0),
        goes_on: Semaphore::new(0),
        posted,
    });
    let config = RouletteConfig {
        data_dir: data.path().to_owned(),
        catalog: FakeCatalogue::start().await.url.clone(),
        texts: Texts::new("fr"),
        open_url: Arc::new(|url| panic!("nobody asked for {url}")),
    };
    let app = Roulette::with_rng(config, bob.clone(), Box::new(Known(1)));
    let ask = |round| {
        app.on_room("roulette-ask", room::roulette_ask(round, "Ana"));
        app.on_room(
            "roulette-check",
            Msg::typed("roulette-check").with("round", round),
        );
    };
    (1..=100).for_each(ask);
    sleep(Duration::from_secs(1)).await;
    assert_eq!(*bob.questions.lock().unwrap(), ANSWERS);

    bob.goes_on.add_permits(ANSWERS);
    for _ in 0..ANSWERS {
        answers.recv().await.unwrap();
    }
    sleep(Duration::from_secs(1)).await;
    ask(101);
    for _ in 0..2 {
        assert_eq!(number(&answers.recv().await.unwrap(), "round"), 101);
    }
}
