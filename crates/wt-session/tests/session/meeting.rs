//! Starting together, and meeting at whoever is behind (`docs/adr/stay-close.md`), with a relay that lets everybody agree on its clock.
//! What the page does with it is tested in `wt-stremio`.

use std::ops::{Deref, DerefMut};

use tokio::io::duplex;
use wt_protocol::{Msg, json};

use crate::harness::*;

const MEMBERS: &str = r#""Ana","Invite","Zoe""#;

fn number(msg: &Msg, key: &str) -> f64 {
    msg.get(key).unwrap().to_f64().unwrap()
}

fn read(all: &[String], kind: &str) -> Vec<Msg> {
    let all = all.iter().filter(|text| text.starts_with('{'));
    let all = all.map(|text| json::parse_msg(text).unwrap().unwrap());
    all.filter(|msg| [msg.kind(), msg.str("what")].contains(&Some(kind)))
        .collect()
}

/// "Invite", with "Ana" and "Zoe". All are at one minute of the same film.
struct Room {
    me: Someone,
    relay: Stream,
    /// Whether the relay says what it got.
    answers: bool,
    posted: Vec<String>,
    shown: Vec<String>,
}

impl Deref for Room {
    type Target = Someone;
    fn deref(&self) -> &Someone {
        &self.me
    }
}

impl DerefMut for Room {
    fn deref_mut(&mut self) -> &mut Someone {
        &mut self.me
    }
}

impl Room {
    async fn hosted_by(host: &str) -> Self {
        let me = Someone::with_streams(false).await;
        me.attach();
        let (here, there) = duplex(4096);
        me.hand.send(Box::new(here)).unwrap();
        let mut relay = Stream::open(Box::new(there)).await;
        relay.welcome(VISIT, 0).await;
        let mut room = Room {
            me,
            relay,
            answers: true,
            posted: vec![],
            shown: vec![],
        };
        room.film_at(60_000);
        let joined = r#"{"type":"presence","event":"join","who":"Invite","members":["#;
        room.hears(&format!("{joined}{MEMBERS}]}}")).await;
        let you = host == "Invite";
        room.hears(&format!(
            r#"{{"type":"host-is","who":"{host}","you":{you},"admin":false,"rsClock":true}}"#
        ))
        .await;
        room.goes_on(1.0).await;
        room
    }

    fn film_at(&self, time: u32) {
        *self.page.state.lock().unwrap() = Some(format!(
            r##"{{"hash":"#/player/a","paused":false,"time":{time},"length":7200000}}"##
        ));
    }

    /// Something from the room, and what came of it. Only the last step is kept.
    async fn hears(&mut self, text: &str) {
        self.relay.tell(0, text).await;
        self.goes_on(0.0).await;
    }

    async fn says(&mut self, who: &str, rest: &str) {
        self.hears(&format!(r#"{{{rest},"from":"{who}"}}"#)).await;
    }

    async fn page_does(&mut self, rest: &str) {
        self.page_says(&format!("{{{rest}}}"));
        self.goes_on(0.0).await;
    }

    async fn goes_on(&mut self, seconds: f64) {
        self.posted.clear();
        self.shown.clear();
        pass(secs(seconds)).await;
        for _ in 0..4 {
            settle().await;
            let answers = self.answers;
            let next = async |relay: &mut Stream| {
                let next = relay.next(answers);
                tokio::time::timeout(secs(0.0), next).await
            };
            while let Ok(next) = next(&mut self.relay).await {
                self.posted.extend(next.expect("the stream is over"));
            }
            while let Ok(shown) = self.me.log.try_recv() {
                self.shown.push(shown);
            }
        }
    }

    /// How often everybody was asked to stand somewhere, and the last time.
    fn asked_to_line_up(&self) -> (usize, Option<(f64, f64)>) {
        let all = read(&self.posted, "prepare");
        let last = all.last().map(|m| (number(m, "id"), number(m, "time")));
        (all.len(), last)
    }

    async fn ready(&mut self, who: &str, id: f64, rest: &str) {
        let ready = format!(r#""type":"rs-clock","what":"ready","id":{id},{rest}"#);
        if who == "Invite" {
            self.page_does(&ready).await;
        } else {
            self.says(who, &format!(r#"{ready},"trip":90,"best":80"#))
                .await;
        }
    }

    /// Zoe's film ran dry and has something loaded again at 50 s. The number of the line-up there.
    async fn after_a_stall(&mut self) -> f64 {
        self.says("Zoe", r#""type":"buffer","on":true"#).await;
        assert_eq!(read(&self.posted, "wait").len(), 1);
        self.says("Zoe", r#""type":"buffer","on":false,"time":50000"#)
            .await;
        let (1, Some((id, 50_000.0))) = self.asked_to_line_up() else {
            panic!("{:?}", self.posted)
        };
        assert_eq!(read(&self.shown, "prepare").len(), 1);
        id
    }
}

#[tokio::test(start_paused = true)]
async fn the_room_starts_once_everybody_stands_there() {
    let mut room = Room::hosted_by("Invite").await;
    let id = room.after_a_stall().await;
    room.ready("Invite", id, r#""time":50000"#).await;
    // Usually it is over before anybody could read who is not there yet. Nobody waits for the relay's answer to that.
    assert!(read(&room.posted, "wait").is_empty());
    room.answers = false;
    room.goes_on(1.1).await;
    let waits = read(&room.posted, "wait");
    assert_eq!(waits.len(), 1, "{:?}", room.posted);
    assert_eq!(waits[0].arr("names").unwrap().len(), 2);
    room.ready("Ana", id + 1.0, r#""time":50000"#).await;
    assert!(read(&room.posted, "wait").is_empty());
    room.ready("Ana", id, r#""time":50040"#).await;

    // Zoe has no picture closer than that. Asking once more is enough.
    room.ready("Zoe", id, r#""time":51000"#).await;
    assert_eq!(room.asked_to_line_up(), (1, Some((id, 50_000.0))));
    room.ready("Zoe", id, r#""time":51000"#).await;
    let go = &read(&room.posted, "go")[0];
    assert_eq!(number(go, "time"), 50_000.0);
    let start = go.obj("rsClock").unwrap();
    assert_eq!(
        (number(start, "lead"), number(start, "trip")),
        (250.0, 90.0)
    );
    assert_eq!(read(&room.shown, "go").len(), 1);

    // Only Ana has said that they heard it.
    let ack = format!(
        r#""type":"rs-clock","what":"ack","id":{}"#,
        number(start, "id")
    );
    room.says("Ana", &ack).await;
    // Zoe's answer needs 90 ms.
    room.goes_on(0.1).await;
    assert!(read(&room.posted, "start").is_empty());
    room.goes_on(0.05).await;
    let again = read(&room.posted, "start");
    let left = number(again[0].obj("rsClock").unwrap(), "lead");
    assert!((50.0..200.0).contains(&left), "{left}");
    room.goes_on(1.0).await;
    assert!(read(&room.posted, "start").is_empty());
}

#[tokio::test(start_paused = true)]
async fn nobody_waits_for_whoever_is_not_at_the_film() {
    let mut room = Room::hosted_by("Invite").await;
    let id = room.after_a_stall().await;
    room.ready("Invite", id, r#""time":50000"#).await;
    room.ready("Zoe", id, r#""time":50000"#).await;
    assert!(read(&room.posted, "go").is_empty());
    room.ready("Ana", id, r#""away":true"#).await;
    assert_eq!(read(&room.posted, "go").len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_seek_while_they_line_up_moves_the_place() {
    let mut room = Room::hosted_by("Invite").await;
    let old = room.after_a_stall().await;
    room.ready("Ana", old, r#""time":50000"#).await;
    room.film_at(20_000);
    room.says("Ana", r#""type":"seek","time":20000,"rsClock":7"#)
        .await;
    let (1, Some((id, 20_000.0))) = room.asked_to_line_up() else {
        panic!("{:?}", room.posted)
    };
    assert_ne!(id, old);
    for who in ["Ana", "Invite", "Zoe"] {
        assert!(read(&room.posted, "go").is_empty());
        room.ready(who, id, r#""time":20000"#).await;
    }
    assert_eq!(number(&read(&room.posted, "go")[0], "time"), 20_000.0);
}

#[tokio::test(start_paused = true)]
async fn a_pause_while_they_line_up_counts() {
    let mut room = Room::hosted_by("Invite").await;
    room.after_a_stall().await;
    room.says("Ana", r#""type":"pause","time":50000,"rsClock":7"#)
        .await;
    assert!(read(&room.posted, "go")[0].flag("paused"));
}

#[tokio::test(start_paused = true)]
async fn everybody_meets_at_the_one_who_is_furthest_behind() {
    let mut room = Room::hosted_by("Invite").await;
    let gap = |time| format!(r#""type":"rs-clock","what":"gap","time":{time},"trip":90,"best":80"#);
    room.says("Ana", &gap(59_500)).await;
    room.says("Zoe", &gap(59_000)).await;
    room.goes_on(0.1).await;
    let meet = read(&room.posted, "meet");
    assert_eq!(meet.len(), 1);
    let at = number(&meet[0], "time") - number(meet[0].obj("rsClock").unwrap(), "lead");
    assert!((59_000.0..59_400.0).contains(&at), "{at}");
    assert_eq!(meet[0].str("hash"), Some("#/player/a"));
    assert_eq!(read(&room.shown, "meet").len(), 1);

    // Nobody says that they heard it, so they hear it once more.
    room.goes_on(0.2).await;
    assert_eq!(read(&room.posted, "meet").len(), 1);

    // Zoe's computer is slow: not again within a minute. A gap that the clock cannot tell, or a jump, is no reason either.
    room.says("Zoe", &gap(59_000)).await;
    room.says("Ana", &gap(59_900)).await;
    room.goes_on(0.1).await;
    room.says("Ana", &gap(50_000)).await;
    room.goes_on(0.1).await;
    assert!(read(&room.posted, "meet").is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_sync_from_before_somebodys_action_does_not_undo_it() {
    let mut room = Room::hosted_by("Ana").await;
    let sync = |heard| {
        format!(
            r##""type":"sync","hash":"#/player/a","time":60000,"paused":false,"rsClock":{{"heard":{{{heard}}}}}"##
        )
    };
    room.says("Zoe", r#""type":"seek","time":20000,"rsClock":7"#)
        .await;
    assert_eq!(read(&room.shown, "seek").len(), 1);
    for (heard, count) in [("", 0), (r#""Zoe":6"#, 0), (r#""Zoe":7"#, 1)] {
        room.says("Ana", &sync(heard)).await;
        assert_eq!(read(&room.shown, "sync").len(), count, "{heard}");
    }
    // The host will never hear of it if they are gone.
    room.says("Zoe", r#""type":"pause","time":20000,"rsClock":8"#)
        .await;
    room.hears(r#"{"type":"presence","event":"leave","who":"Zoe","members":["Ana","Invite"]}"#)
        .await;
    room.says("Ana", &sync("")).await;
    assert_eq!(read(&room.shown, "sync").len(), 1);
}

/// The page must not take a difference between the clocks for one between the films.
#[tokio::test(start_paused = true)]
async fn a_sync_says_how_wrong_the_clocks_may_be() {
    let mut room = Room::hosted_by("Ana").await;
    let sync = r##""type":"sync","hash":"#/player/a","time":60000,"paused":false,"rsClock":{"heard":{},"best":60}"##;
    room.says("Ana", sync).await;
    let shown = read(&room.shown, "sync");
    assert!(shown[0].flag("timed"));
    assert_eq!(number(&shown[0], "doubt"), 60.0);
    // Somebody with the original came in, and then small gaps are left alone.
    room.hears(r#"{"type":"host-is","who":"Ana","you":false,"admin":false}"#)
        .await;
    room.says("Ana", sync).await;
    assert!(!read(&room.shown, "sync")[0].flag("timed"));
}

#[tokio::test(start_paused = true)]
async fn a_page_that_comes_back_hears_where_to_stand() {
    let mut room = Room::hosted_by("Ana").await;
    let prepare = r##""type":"rs-clock","what":"prepare","id":5,"time":50000,"hash":"#/player/a""##;
    room.says("Ana", prepare).await;
    room.detach(false);
    room.attach();
    room.goes_on(0.0).await;
    assert_eq!(read(&room.shown, "prepare").len(), 1);

    let go = r##""type":"go","time":50000,"paused":false,"hash":"#/player/a","rsClock":{"id":6,"lead":250,"trip":90}"##;
    room.says("Ana", go).await;
    assert_eq!(read(&room.shown, "go").len(), 1);
    assert_eq!(read(&room.posted, "ack").len(), 1);
    // The host did not hear that in time and says it again.
    let start = go.replace(r#""type":"go""#, r#""type":"rs-clock","what":"start""#);
    room.says("Ana", &start).await;
    assert_eq!(read(&room.posted, "ack").len(), 1);
    assert!(read(&room.shown, "go").is_empty());
    room.detach(false);
    room.attach();
    room.goes_on(0.0).await;
    assert!(read(&room.shown, "prepare").is_empty());

    // Here only the second one arrives. How it went is for the log.
    room.says("Ana", &start.replace(r#""id":6"#, r#""id":7"#))
        .await;
    assert_eq!(read(&room.shown, "go").len(), 1);
    room.page_does(r#""type":"rs-clock","what":"started","lead":250,"trip":90,"gap":3"#)
        .await;
    assert!(room.posted.is_empty());
}

/// A page that is not there cannot say that it is not at the film.
#[tokio::test(start_paused = true)]
async fn a_guest_without_a_page_holds_nobody_up() {
    let mut room = Room::hosted_by("Ana").await;
    let prepare = |id| {
        format!(
            r##""type":"rs-clock","what":"prepare","id":{id},"time":50000,"hash":"#/player/a""##
        )
    };
    let not_here = |room: &Room| {
        let ready = read(&room.posted, "ready");
        assert!(ready.iter().all(|m| m.flag("away") && m.contains("trip")));
        ready.iter().map(|m| number(m, "id")).collect::<Vec<_>>()
    };
    // Stremio is closed while they line up, and then it stays closed.
    room.says("Ana", &prepare(5)).await;
    assert!(not_here(&room).is_empty());
    room.detach(true);
    room.goes_on(0.0).await;
    assert_eq!(not_here(&room), [5.0]);
    room.says("Ana", &prepare(6)).await;
    assert_eq!(not_here(&room), [6.0]);

    // It is back. A page that only loads again is waited for, but not for ever.
    room.attach();
    room.says("Ana", &prepare(7)).await;
    room.detach(false);
    room.goes_on(2.0).await;
    room.attach();
    room.goes_on(2.0).await;
    room.detach(false);
    room.goes_on(2.9).await;
    assert!(not_here(&room).is_empty());
    room.goes_on(0.2).await;
    assert_eq!(not_here(&room), [7.0]);
    room.says("Ana", &prepare(8)).await;
    assert_eq!(not_here(&room), [8.0]);
}

/// The page that said it is gone, so it will never say that it has loaded.
#[tokio::test(start_paused = true)]
async fn what_a_page_said_of_loading_ends_with_it() {
    let loads = r#""type":"buffer","on":true"#;
    let off = |room: &Room| {
        let said = read(&room.posted, "buffer");
        said.iter().filter(|m| !m.flag("on")).count()
    };
    let mut room = Room::hosted_by("Ana").await;
    room.page_does(loads).await;
    room.detach(true);
    room.goes_on(0.0).await;
    assert_eq!(off(&room), 1);
    room.attach();
    room.goes_on(0.0).await;
    room.page_does(loads).await;
    room.detach(false);
    room.goes_on(1.0).await;
    assert_eq!(off(&room), 0);
    // The same page, if only the connection was away.
    room.attach();
    room.goes_on(0.0).await;
    assert_eq!(off(&room), 0);
    for once in [1, 0] {
        room.page_does(r#""type":"rs-clock","what":"new""#).await;
        assert_eq!(off(&room), once);
    }

    // The host's own, while the others are lined up already.
    let mut room = Room::hosted_by("Invite").await;
    let id = room.after_a_stall().await;
    room.page_does(loads).await;
    room.ready("Ana", id, r#""time":50000"#).await;
    room.ready("Zoe", id, r#""time":50000"#).await;
    assert!(read(&room.posted, "go").is_empty());
    room.detach(true);
    room.goes_on(0.0).await;
    assert_eq!(number(&read(&room.posted, "go")[0], "time"), 50_000.0);
}

/// Somebody may be at another film, and would stand at a time that is not of theirs.
#[tokio::test(start_paused = true)]
async fn nobody_lines_up_for_a_film_that_nobody_knows() {
    let mut room = Room::hosted_by("Invite").await;
    room.says("Zoe", r#""type":"buffer","on":true"#).await;
    *room.page.state.lock().unwrap() = None;
    room.detach(true);
    room.goes_on(0.0).await;
    room.says("Zoe", r#""type":"buffer","on":false,"time":50000"#)
        .await;
    assert_eq!(room.asked_to_line_up().0, 0);
    let go = &read(&room.posted, "go")[0];
    assert!(number(go, "time") == 50_000.0 && !go.contains("hash"));
}

#[tokio::test(start_paused = true)]
async fn a_host_without_a_page_holds_nobody_up() {
    for (closed, after) in [(true, 0.0), (false, 3.0)] {
        let mut room = Room::hosted_by("Invite").await;
        let id = room.after_a_stall().await;
        room.ready("Ana", id, r#""time":50000"#).await;
        room.ready("Zoe", id, r#""time":50000"#).await;
        room.detach(closed);
        if !closed {
            room.goes_on(2.9).await;
            assert!(read(&room.posted, "go").is_empty());
        }
        room.goes_on(after).await;
        // The others stand there, so that is where they go on.
        let go = &read(&room.posted, "go")[0];
        assert_eq!(number(go, "time"), 50_000.0);
        assert_eq!(go.str("hash"), Some("#/player/a"));
        assert!(go.flag("exact") && go.contains("rsClock"));
    }
}

/// Loading takes as long as it takes. But when the host passes the role on, a page that says nothing cannot keep it here.
#[tokio::test(start_paused = true)]
async fn a_page_that_never_answers_does_not_keep_the_role() {
    for waited in [0, 10] {
        let mut room = Room::hosted_by("Invite").await;
        let id = room.after_a_stall().await;
        room.ready("Invite", id, r#""time":50000"#).await;
        room.ready("Ana", id, r#""time":50000"#).await;
        for _ in 0..waited {
            room.goes_on(1.0).await;
            assert!(read(&room.posted, "go").is_empty());
        }
        room.hears(
            r#"{"type":"host-is","who":"Invite","you":true,"admin":false,"rsClock":true,"can":["Ana"],"asked":"Ana","yes":true}"#,
        )
        .await;
        if waited == 0 {
            room.goes_on(2.5).await;
            assert!(read(&room.posted, "go").is_empty());
        }
        let mut posted = room.posted.clone();
        room.goes_on(1.0).await;
        posted.append(&mut room.posted);
        // First the room goes on, as nobody but the host can end a wait.
        let kinds = read(&posted, "go").len() + read(&posted, "host-pass").len();
        assert_eq!(kinds, 2, "{posted:?}");
        assert_eq!(read(&posted, "host-pass")[0].str("to"), Some("Ana"));
    }
}

#[tokio::test(start_paused = true)]
async fn what_was_lost_with_the_hosts_page_does_not_hold_back_its_sync() {
    let mut room = Room::hosted_by("Invite").await;
    room.detach(false);
    room.says("Zoe", r#""type":"seek","time":20000,"rsClock":7"#)
        .await;
    room.attach();
    room.goes_on(0.0).await;
    room.says("Zoe", r#""type":"need-sync""#).await;
    let sync = &read(&room.posted, "sync")[0];
    let heard = sync.obj("rsClock").unwrap().obj("heard").unwrap();
    assert_eq!(number(heard, "Zoe"), 7.0);
}
