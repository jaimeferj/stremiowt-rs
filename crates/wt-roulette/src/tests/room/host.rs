//! The host is someone else from now on.

use super::*;

impl Seat {
    fn roulette(&self) -> Arc<Roulette> {
        self.app.lock().unwrap().clone().unwrap()
    }

    /// What the session does once the relay says so. The next host only knows what is `refused`.
    fn is_followed_by(&self, next: &Seat, refused: &[String]) {
        self.host.store(false, Relaxed);
        next.host.store(true, Relaxed);
        next.roulette().take_over(refused);
    }

    fn passes_to(&self, next: &Seat) {
        let refused = self.roulette().hand_over().expect("nothing under way");
        self.is_followed_by(next, &refused);
    }
}

async fn three() -> (Arc<Room>, [Arc<Seat>; 3]) {
    let room = Room::open().await;
    let ana = room.enter("Ana", watched(ANA));
    let bob = room.enter("Bob", watched(BOB));
    let zoe = room.enter("Zoé", watched([]));
    (room, [ana, bob, zoe])
}

#[tokio::test(start_paused = true)]
async fn what_was_refused_tonight_stays_refused() {
    let (_room, everyone) = three().await;
    let [ana, bob, zoe] = &everyone;
    ana.click(turn());
    let vetoed = chosen(&bob.sees("roulette-spin", 1).await);
    bob.click(Msg::typed("roulette-veto"));
    zoe.sees("roulette-vetoed", 1).await;
    ana.click(turn());
    let voted_down = chosen(&bob.sees("roulette-spin", 2).await);
    ana.click(done(2));
    zoe.sees("roulette-vote-open", 1).await;
    everyone.iter().for_each(|seat| seat.click(vote(false)));
    zoe.sees("roulette-votes", 4).await;

    let mut refused = ana.roulette().hand_over().unwrap();
    refused.sort();
    let mut both = vec![vetoed, voted_down];
    both.sort();
    assert_eq!(refused, both);
    ana.passes_to(bob);
    for nth in 3..8 {
        // Only the host turns it.
        ana.click(turn());
        bob.click(turn());
        for (seat, veto_left) in [(ana, true), (bob, false), (zoe, true)] {
            let spin = seat.sees("roulette-spin", nth).await;
            assert_eq!(spin.flag("host"), seat.name == "Bob");
            assert_eq!(spin.flag("vetoLeft"), veto_left, "{}", seat.name);
            assert_eq!(number(&spin, "round"), nth as i32);
            assert!(!on_the_wheel(&spin).iter().any(|id| both.contains(id)));
        }
    }

    // And back again.
    zoe.click(Msg::typed("roulette-veto"));
    ana.sees("roulette-vetoed", 2).await;
    bob.passes_to(ana);
    assert_eq!(ana.roulette().hand_over().unwrap().len(), 3);
    ana.click(turn());
    assert!(!zoe.sees("roulette-spin", 8).await.flag("vetoLeft"));
    assert!(ana.shown("roulette-error").is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_role_stays_until_the_wheel_is_still() {
    let (_room, [ana, bob, zoe]) = three().await;
    let is_still = || ana.roulette().hand_over().is_some();
    assert!(is_still());
    ana.click(turn());
    bob.sees("roulette-wait", 1).await;
    assert!(!is_still());
    ana.sees("roulette-spin", 1).await;
    assert!(!is_still());
    ana.click(done(1));
    bob.sees("roulette-vote-open", 1).await;
    for seat in [&ana, &bob, &zoe] {
        seat.click(vote(true));
    }
    let result = ana.sees("roulette-votes", 4).await;
    assert_eq!(result.str("result"), Some("yes"));
    assert!(!is_still());
    ana.sees("roulette-open", 1).await;
    assert!(is_still());

    // As many for as against: nothing opens.
    ana.click(turn());
    ana.sees("roulette-spin", 2).await;
    ana.click(done(2));
    bob.sees("roulette-vote-open", 2).await;
    ana.click(vote(true));
    bob.click(vote(false));
    assert!(!is_still());
    let result = ana.sees("roulette-votes", 7).await;
    assert_eq!(result.str("result"), Some("none"));
    assert!(is_still());

    // Turned again before the chosen film opens: that is another turn.
    ana.click(turn());
    ana.sees("roulette-spin", 3).await;
    ana.click(done(3));
    bob.sees("roulette-vote-open", 3).await;
    for seat in [&ana, &bob, &zoe] {
        seat.click(vote(true));
    }
    ana.sees("roulette-votes", 11).await;
    ana.click(turn());
    ana.sees("roulette-open", 2).await;
    assert!(!is_still());
    // The original has no vote then. The turn ends with its wheel.
    ana.sees("roulette-spin", 4).await;
    assert!(!is_still());
    ana.click(done(4));
    assert!(is_still());
    sleep(Duration::from_secs(60)).await;
    assert_eq!(bob.shown("roulette-vote-open").len(), 3);

    // That other turn may end at once, here because the list is empty. The film still has to open.
    ana.click(turn());
    ana.sees("roulette-spin", 5).await;
    ana.click(done(5));
    bob.sees("roulette-vote-open", 4).await;
    ana.click(vote(true));
    ana.sees("roulette-votes", 13).await;
    ana.click(turn().with("source", "list"));
    bob.sees("roulette-error", 1).await;
    assert!(!is_still());
    bob.sees("roulette-open", 3).await;
    assert!(is_still());
}

/// Whoever is lost says nothing, and the role goes home by itself.
#[tokio::test(start_paused = true)]
async fn a_wheel_whose_host_is_lost_is_called_off() {
    let (_room, [ana, bob, zoe]) = three().await;
    ana.passes_to(&bob);
    bob.click(turn());
    zoe.sees("roulette-spin", 1).await;
    bob.click(done(1));
    zoe.sees("roulette-vote-open", 1).await;
    zoe.click(vote(true));
    zoe.sees("roulette-votes", 1).await;

    bob.is_followed_by(&ana, &[]);
    for seat in [&ana, &bob, &zoe] {
        seat.sees("roulette-error", 1).await;
    }
    assert!(ana.roulette().hand_over().is_some());
    // Nothing that was to come from the old one comes.
    sleep(Duration::from_secs(60)).await;
    assert_eq!(zoe.shown("roulette-votes").len(), 1);
    assert!(zoe.shown("roulette-open").is_empty());

    ana.click(turn());
    assert!(ana.sees("roulette-spin", 2).await.flag("host"));
    assert_eq!(number(&zoe.sees("roulette-spin", 2).await, "round"), 2);
}

/// Between the question for everyone's tastes and the spin.
#[tokio::test(start_paused = true)]
async fn someone_who_is_no_longer_the_host_does_not_spin() {
    let (_room, [ana, bob, zoe]) = three().await;
    ana.passes_to(&bob);
    bob.click(turn());
    zoe.sees("roulette-wait", 1).await;
    bob.is_followed_by(&ana, &[]);
    zoe.sees("roulette-error", 1).await;
    sleep(Duration::from_secs(60)).await;
    for seat in [&ana, &bob, &zoe] {
        assert!(seat.shown("roulette-spin").is_empty(), "{}", seat.name);
    }
}

#[tokio::test(start_paused = true)]
async fn the_list_stays_where_it_is() {
    let (room, everyone) = three().await;
    let [ana, bob, zoe] = &everyone;
    let films = |list: &Msg| ids(list.arr("films").unwrap());
    let theirs = |name: &str| room.data.path().join(name).join("roulette-list.json");
    std::fs::write(theirs("Bob"), "[]").unwrap();
    ana.passes_to(bob);

    zoe.click(about("roulette-list-add", "tt8000001"));
    for seat in &everyone {
        let list = seat.sees("roulette-list", 1).await;
        assert_eq!(films(&list), ["tt8000001"]);
        assert_eq!(list.flag("host"), seat.name == "Bob");
    }
    // Only the host clears it, and that is no longer the one who keeps it.
    ana.click(Msg::typed("roulette-list-clear"));
    bob.click(about("roulette-list-add", "tt8000002"));
    let both = zoe.sees("roulette-list", 2).await;
    assert_eq!(films(&both), ["tt8000001", "tt8000002"]);
    bob.click(Msg::typed("roulette-list-clear"));
    assert!(films(&zoe.sees("roulette-list", 3).await).is_empty());

    // Chosen from it by the host, opened, and then no longer on it.
    ana.click(about("roulette-list-add", "tt8000003"));
    zoe.sees("roulette-list", 4).await;
    bob.click(turn().with("source", "list"));
    let spin = zoe.sees("roulette-spin", 1).await;
    assert_eq!(on_the_wheel(&spin), ["tt8000003"]);
    bob.click(about("roulette-go", "tt8000003"));
    ana.sees("roulette-open", 1).await;
    // The fifth was for the draw.
    assert!(films(&zoe.sees("roulette-list", 6).await).is_empty());

    assert!(theirs("Ana").exists());
    assert_eq!(std::fs::read_to_string(theirs("Bob")).unwrap(), "[]");
}

#[tokio::test(start_paused = true)]
async fn a_list_that_does_not_come_ends_the_turn() {
    let (_room, [ana, bob, zoe]) = three().await;
    ana.passes_to(&bob);
    *ana.app.lock().unwrap() = None;
    bob.click(turn().with("source", "list"));
    zoe.sees("roulette-error", 1).await;
    bob.sees("roulette-error", 1).await;
    assert!(bob.roulette().hand_over().is_some());
}
