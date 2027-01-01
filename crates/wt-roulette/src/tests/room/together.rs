//! What only our programs can do. In the other tests nobody says that theirs can, as in a room with the original.

use super::*;

impl Room {
    /// The relay says that somebody came in or left, and then who the host is.
    fn say(&self, who: &str, joined: bool) {
        for app in self.apps() {
            app.on_presence(who, joined);
            app.on_host_is();
        }
    }

    fn say_who_is_host(&self) {
        for app in self.apps() {
            app.on_host_is();
        }
    }

    /// Without holding a lock: what they do comes back to the seats.
    fn apps(&self) -> Vec<Arc<Roulette>> {
        let seats = self.seats.lock().unwrap().clone();
        let app = |seat: &Arc<Seat>| seat.app.lock().unwrap().clone();
        seats.iter().filter_map(app).collect()
    }

    async fn comes(self: &Arc<Self>, name: &str, history: Value) -> Arc<Seat> {
        let seat = self.enter(name, history);
        self.say(name, true);
        self.settles().await;
        seat
    }

    /// Somebody with the original, or with an older version of ours.
    async fn comes_with_another_program(self: &Arc<Self>, name: &str) -> Arc<Seat> {
        let seat = self.enter_silent(name, watched([]));
        self.say(name, true);
        self.settles().await;
        seat
    }

    async fn settles(&self) {
        sleep(Duration::from_millis(300)).await;
    }

    /// `tt70000NN`, the series of these tests.
    fn has_series(&self) {
        self.catalogue.answer_first(concat!(
            r"/meta/series/(tt70000\d\d)\.json",
            "\t0\t200\t",
            r#"{"meta":{"id":"$id","type":"series","name":"Les Voisins","year":"2011-2019","genres":["Drama"],"imdbRating":"8.1"}}"#,
        ));
    }
}

impl Seat {
    /// (we can start it, series can be added, their identifiers)
    fn offers(&self) -> (bool, bool, Vec<String>) {
        let last = self.shown("rs-roulette").pop().expect("told nothing");
        let items = ids(last.arr("items").unwrap());
        (last.flag("start"), last.flag("series"), items)
    }

    /// Everything of this kind in what its relay was given to send.
    fn last_list(&self) -> Msg {
        self.shown("roulette-list").pop().expect("no list yet")
    }
}

async fn two() -> (Arc<Room>, Arc<Seat>, Arc<Seat>) {
    let room = Room::open().await;
    room.has_series();
    let ana = room.comes("Ana", watched(ANA)).await;
    let bob = room.comes("Bob", watched(BOB)).await;
    (room, ana, bob)
}

fn nothing() -> Vec<String> {
    Vec::new()
}

#[tokio::test(start_paused = true)]
async fn a_guest_turns_the_wheel_and_everyone_sees_who() {
    let (room, ana, bob) = two().await;
    let zoe = room.comes("Zoé", watched([])).await;
    assert!(bob.offers().0 && zoe.offers().0);

    bob.click(turn().with("mode", "horror").with("mystery", true));
    zoe.click(turn());
    for (seat, by) in [(&ana, "Bob"), (&bob, "toi"), (&zoe, "Bob")] {
        let wait = seat.sees("roulette-wait", 1).await;
        assert_eq!(wait.str("by"), Some(by), "{}", seat.name);
        let spin = seat.sees("roulette-spin", 1).await;
        assert_eq!(spin.str("by"), Some("Bob"));
        assert_eq!(spin.str("mode"), Some("horror"));
        assert!(spin.flag("mystery"));
        assert_eq!(spin.flag("host"), seat.name == "Ana");
    }
    // The first one counts, until the room said yes or no.
    zoe.click(turn());
    ana.click(done(1));
    zoe.sees("roulette-vote-open", 1).await;
    zoe.click(turn());
    zoe.post(room::rs_roulette_start(&turn()));
    room.settles().await;
    for seat in [&ana, &bob, &zoe] {
        seat.click(vote(false));
    }
    bob.sees("roulette-votes", 4).await;
    assert_eq!(bob.shown("roulette-wait").len(), 1);
    zoe.click(turn());
    assert_eq!(
        ana.sees("roulette-spin", 2).await.str("by"),
        Some("Zoé"),
        "the room said no"
    );
}

#[tokio::test(start_paused = true)]
async fn two_who_start_at_once_get_one_wheel() {
    let (room, ana, bob) = two().await;
    let zoe = room.comes("Zoé", watched([])).await;
    bob.click(turn());
    zoe.click(turn());
    ana.sees("roulette-spin", 1).await;
    sleep(Duration::from_secs(20)).await;
    for seat in [&ana, &bob, &zoe] {
        assert_eq!(seat.shown("roulette-wait").len(), 1, "{}", seat.name);
        assert_eq!(seat.shown("roulette-spin").len(), 1, "{}", seat.name);
    }
}

#[tokio::test(start_paused = true)]
async fn a_series_from_the_list_opens_as_a_series() {
    let (room, ana, bob) = two().await;
    bob.click(about("rs-roulette-list-add", "tt7000001"));
    room.settles().await;
    for seat in [&ana, &bob] {
        assert_eq!(seat.offers(), (true, true, vec!["tt7000001".to_owned()]));
        let list = seat.last_list();
        assert!(list.arr("films").unwrap().is_empty());
        assert_eq!(number(&list, "max"), 49);
    }
    let told = bob.shown("rs-roulette").pop().unwrap();
    let series = told.arr("items").unwrap()[0].as_obj().unwrap();
    assert_eq!(series.str("by"), Some("Bob"));
    assert_eq!(series.str("name"), Some("Les Voisins"));

    bob.click(turn().with("source", "list"));
    let spin = bob.sees("roulette-spin", 1).await;
    assert_eq!(chosen(&spin), "tt7000001");
    let item = spin.arr("items").unwrap()[0].as_obj().unwrap();
    assert!(item.flag("series"));
    ana.click(done(1));
    bob.sees("roulette-vote-open", 1).await;
    ana.click(vote(true));
    bob.click(vote(true));
    for seat in [&ana, &bob] {
        let open = seat.sees("roulette-open", 1).await;
        assert_eq!(open.str("id"), Some("tt7000001"));
        assert!(open.flag("series"));
        assert_eq!(number(&open, "picks"), 0, "it is no film");
    }
    room.settles().await;
    for seat in [&ana, &bob] {
        assert_eq!(seat.offers().2, nothing());
        assert_eq!(number(&seat.last_list(), "max"), 50);
        let app = seat.app.lock().unwrap().clone().unwrap();
        assert!(app.hand_over().is_some(), "{} is done", seat.name);
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_of_ours_reaches_somebody_with_another_program() {
    let (room, ana, bob) = two().await;
    bob.click(about("rs-roulette-list-add", "tt7000001"));
    bob.click(about("roulette-list-add", "tt8000001"));
    room.settles().await;
    let one = vec!["tt7000001".to_owned()];
    assert_eq!(bob.offers(), (true, true, one.clone()));

    room.comes_with_another_program("Zoé").await;
    for seat in [&ana, &bob] {
        assert_eq!(seat.offers(), (true, false, nothing()));
    }
    // Neither added nor drawn while they are here.
    bob.click(about("rs-roulette-list-add", "tt7000002"));
    ana.click(about("rs-roulette-list-add", "tt7000003"));
    bob.post(room::rs_roulette_list_add("tt7000004"));
    bob.click(turn().with("source", "list"));
    let spin = ana.sees("roulette-spin", 1).await;
    assert_eq!(on_the_wheel(&spin), ["tt8000001"]);
    // Nor lost by whoever clears the list without seeing them.
    ana.click(Msg::typed("roulette-list-clear"));
    bob.post(room::rs_roulette_list_remove("tt7000001"));
    room.settles().await;

    room.leave("Zoé");
    room.say("Zoé", false);
    room.settles().await;
    for seat in [&ana, &bob] {
        assert_eq!(seat.offers(), (true, true, one.clone()));
    }
}

/// The wheel is about to turn, with a series on it, when somebody comes in.
#[tokio::test(start_paused = true)]
async fn a_draw_with_series_is_called_off_for_a_newcomer() {
    let (room, ana, bob) = two().await;
    ana.click(about("rs-roulette-list-add", "tt7000001"));
    room.settles().await;
    ana.passes_the_host(&bob);
    bob.click(turn().with("source", "list"));
    room.enter_silent("Zoé", watched([]));
    room.say("Zoé", true);
    bob.sees("roulette-error", 1).await;
    assert!(bob.shown("roulette-spin").is_empty());
    assert!(ana.shown("roulette-spin").is_empty());
}

/// The same while the room votes: the series would open for some, and leave the list.
#[tokio::test(start_paused = true)]
async fn a_series_does_not_open_with_a_newcomer_who_cannot() {
    let (room, ana, bob) = two().await;
    ana.click(about("rs-roulette-list-add", "tt7000001"));
    room.settles().await;
    ana.click(turn().with("source", "list"));
    bob.sees("roulette-spin", 1).await;
    ana.click(done(1));
    bob.sees("roulette-vote-open", 1).await;
    room.comes_with_another_program("Zoé").await;
    ana.click(vote(true));
    bob.sees("roulette-error", 1).await;
    assert!(ana.shown("roulette-open").is_empty());
    assert!(bob.shown("roulette-open").is_empty());
    room.leave("Zoé");
    room.say("Zoé", false);
    room.settles().await;
    assert_eq!(bob.offers().2, ["tt7000001"]);
}

/// An older relay of ours passes on whatever a guest says.
#[tokio::test(start_paused = true)]
async fn only_the_host_spins_and_opens_a_series() {
    let (room, ana, bob) = two().await;
    let zoe = room.comes("Zoé", watched([])).await;
    zoe.post(room::rs_roulette_open("tt7000001", None));
    zoe.post(Msg::typed("rs-roulette-spin").with("round", 1));
    room.settles().await;
    for seat in [&ana, &bob] {
        assert!(seat.shown("roulette-open").is_empty());
        assert!(seat.shown("roulette-spin").is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn only_the_host_starts_when_the_host_has_another_program() {
    let room = Room::open().await;
    let zoe = room.enter_silent("Zoé", watched([]));
    let bob = room.comes("Bob", watched(BOB)).await;
    let ana = room.comes("Ana", watched(ANA)).await;
    for seat in [&ana, &bob] {
        assert_eq!(seat.offers(), (false, false, nothing()));
        seat.click(turn());
        seat.click(about("rs-roulette-list-add", "tt7000001"));
    }
    sleep(Duration::from_secs(10)).await;
    assert!(bob.shown("roulette-wait").is_empty());

    // The host goes to one of us.
    zoe.host.store(false, Relaxed);
    bob.host.store(true, Relaxed);
    room.say_who_is_host();
    assert_eq!(bob.offers(), (true, false, nothing()));
    assert_eq!(ana.offers(), (true, false, nothing()));
    ana.click(turn());
    assert_eq!(bob.sees("roulette-spin", 1).await.str("by"), Some("Ana"));
}

#[tokio::test(start_paused = true)]
async fn two_with_one_name_count_as_somebody_who_cannot() {
    let (room, ana, bob) = two().await;
    let other = room.comes_with_another_program("Bob").await;
    assert_eq!(ana.offers(), (true, false, nothing()));
    room.seats
        .lock()
        .unwrap()
        .retain(|seat| !Arc::ptr_eq(seat, &other));
    room.say("Bob", false);
    room.settles().await;
    assert_eq!(ana.offers(), (true, true, nothing()));
    assert_eq!(bob.offers(), (true, true, nothing()));
}

#[tokio::test(start_paused = true)]
async fn the_list_is_full_with_films_and_series_together() {
    let room = Room::open().await;
    room.has_series();
    let ana = room.comes("Ana", watched(ANA)).await;
    for n in 0..49 {
        ana.click(about("rs-roulette-list-add", &format!("tt70000{n:02}")));
        sleep(Duration::from_millis(20)).await;
    }
    // Whoever comes in later gets them all, in messages that fit.
    let bob = room.comes("Bob", watched(BOB)).await;
    bob.click(Msg::typed("roulette-list-get"));
    room.settles().await;
    assert_eq!(bob.offers().2.len(), 49);
    assert_eq!(bob.offers(), ana.offers());

    bob.click(about("roulette-list-add", "tt8000001"));
    room.settles().await;
    assert_eq!(bob.last_list().arr("films").unwrap().len(), 1);
    for kind in ["roulette-list-add", "rs-roulette-list-add"] {
        bob.click(about(kind, "tt7000099"));
        room.settles().await;
        assert_eq!(bob.last_list().str("note"), Some("full"), "{kind}");
    }
    bob.click(about("rs-roulette-list-remove", "tt7000000"));
    room.settles().await;
    assert_eq!(bob.offers().2.len(), 48);

    // Only the host clears it: films and series.
    bob.click(Msg::typed("roulette-list-clear"));
    room.settles().await;
    assert_eq!(bob.offers().2.len(), 48);
    ana.click(Msg::typed("roulette-list-clear"));
    room.settles().await;
    assert_eq!(bob.offers().2, nothing());
    assert!(bob.last_list().arr("films").unwrap().is_empty());
    let file = room.data.path().join("Ana");
    assert!(file.join("rs-roulette-list.json").exists());
}

/// The series stay at home like the films, and the next host knows what was a series.
#[tokio::test(start_paused = true)]
async fn series_with_the_host_elsewhere() {
    let (room, ana, bob) = two().await;
    ana.click(about("rs-roulette-list-add", "tt7000001"));
    room.settles().await;
    ana.passes_the_host(&bob);
    room.say_who_is_host();
    ana.click(turn().with("source", "list"));
    let spin = ana.sees("roulette-spin", 1).await;
    assert_eq!(chosen(&spin), "tt7000001");
    bob.click(about("roulette-go", "tt7000001"));
    for seat in [&ana, &bob] {
        assert!(seat.sees("roulette-open", 1).await.flag("series"));
    }
    room.settles().await;
    assert_eq!(bob.offers().2, nothing());
    assert!(!room.data.path().join("Bob/rs-roulette-list.json").exists());
}

#[tokio::test(start_paused = true)]
async fn a_new_page_is_told_again() {
    let (_room, _ana, bob) = two().await;
    let before = bob.shown("rs-roulette").len();
    bob.click(Msg::typed("rs-roulette-get"));
    assert_eq!(bob.shown("rs-roulette").len(), before + 1);
    assert_eq!(bob.offers(), (true, true, nothing()));
}

impl Seat {
    fn passes_the_host(&self, next: &Seat) {
        let app = |seat: &Seat| seat.app.lock().unwrap().clone().unwrap();
        let refused = app(self).hand_over().expect("nothing under way");
        self.host.store(false, Relaxed);
        next.host.store(true, Relaxed);
        app(next).take_over(&refused);
    }
}
