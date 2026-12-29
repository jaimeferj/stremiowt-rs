//! The fast protocol (`docs/FAST.md`) with a relay that speaks it, and changing between polls and streams.

use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};
use wt_fast::frames::{Answer, Refused};
use wt_fast::notes::Place;
use wt_ports::{BoxStream, Fatal, SessionEvent};

use crate::harness::*;

const JOINED: &str =
    r#"{"type":"presence","event":"join","who":"Invite","members":["Hote","Invite"]}"#;
const INFO: &str = r#"{"type":"info","shell":"5"}"#;
const NEED_SYNC: &str = r#"{"type":"need-sync"}"#;

fn play(time: u32) -> String {
    format!(r#"{{"type":"play","time":{time},"from":"Hote"}}"#)
}

fn seek(time: u32) -> String {
    format!(r#"{{"type":"seek","time":{time}}}"#)
}

/// What the page is told of it when a stream brought it, `receivedAt` aside: when it was said is known.
fn timed(msg: &str) -> String {
    format!(r#"{},"timed":true}}"#, msg.strip_suffix('}').unwrap())
}

fn status(connected: bool, members: &str) -> String {
    format!(
        r#"{{"type":"status","room":"ABC123","connected":{connected},"members":[{members}],"admin":false,"host":false}}"#
    )
}

impl Someone {
    /// A guest in the room of a relay that speaks our protocol, but opens no WebSocket yet. They have said `info`
    /// and `need-sync`.
    async fn polling() -> Self {
        let mut me = Someone::new("Invite", false, false).await;
        me.attach();
        me.server.say_as("2; visit=a; last=1; ago=0", &[JOINED]);
        assert_eq!(me.posted().await, INFO);
        assert_eq!(flow(me.server.posted()).await.0, NEED_SYNC);
        assert_eq!(me.note().await, "2; turn=1");
        assert_eq!(me.note().await, "2;turn=2;visit=a;seen=1");
        settle().await;
        me.forget();
        me
    }

    /// The same, on a WebSocket.
    async fn streaming() -> (Self, Stream) {
        let mut me = Someone::polling().await;
        me.server.open_sockets(true);
        let mut stream = Stream::open(flow(me.server.streams.recv()).await.0.unwrap()).await;
        assert_eq!(stream.hello.place.seen, 1);
        stream.welcome(VISIT, 2).await;
        stream.quiet().await;
        me.server.forget_polls().await;
        me.forget();
        (me, stream)
    }

    /// What the page was told, and the headers so far.
    fn forget(&mut self) {
        while self.log.try_recv().is_ok() {}
        while self.server.notes.try_recv().is_ok() {}
        while self.server.others.try_recv().is_ok() {}
    }

    /// Hands over a stream. The end of the relay, once it has heard who comes.
    async fn hand_over(&self) -> Stream {
        let (here, there) = duplex(4096);
        self.hand.send(Box::new(here)).unwrap();
        Stream::open(Box::new(there)).await
    }

    async fn note(&mut self) -> String {
        now(self.server.notes.recv()).await.unwrap()
    }

    /// The header and the message.
    async fn posted_as(&mut self) -> (String, String) {
        let post = now(self.server.posts.recv()).await.unwrap();
        // How long it waited is another test's.
        let note = post.note.split(";ago=").next().unwrap().to_owned();
        (note, post.body)
    }

    /// Our own words in the chat since the last time. Panics if the session is over.
    async fn notices(&mut self) -> usize {
        settle().await;
        let mut seen = 0;
        while let Ok(event) = self.events.try_recv() {
            match event {
                SessionEvent::Chat(line) => {
                    assert!(line.system && line.text.contains("nouvelle invitation"));
                    seen += 1;
                }
                event => assert_eq!(event, SessionEvent::State),
            }
        }
        seen
    }

    async fn is_told_nothing(&mut self) {
        settle().await;
        assert_eq!(self.log.try_recv().ok(), None);
    }
}

#[tokio::test(start_paused = true)]
async fn an_original_relay_sees_one_header_once() {
    let mut me = Someone::new("Invite", false, false).await;
    me.server.open_sockets(true);
    me.attach();
    assert_eq!(me.note().await, "2; turn=1");
    // One that cannot be reached yet may be one of ours.
    me.server.hang_up();
    assert_eq!(flow(me.server.notes.recv()).await.0.unwrap(), "2; turn=2");
    me.server.say(&[JOINED]);
    for _ in 0..3 {
        assert_eq!(me.note().await, "");
        me.server.say(&[]);
    }
    assert_eq!(me.posted_as().await, (String::new(), INFO.to_owned()));
    pass(secs(1.0)).await;
    assert_eq!(me.posted_as().await, (String::new(), NEED_SYNC.to_owned()));
    assert!(me.server.streams.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_relay_of_ours_is_asked_for_a_websocket() {
    let mut me = Someone::new("Zoé", false, false).await;
    me.server.open_sockets(true);
    me.attach();
    assert_eq!(me.note().await, "2; turn=1");
    let joined = JOINED.replace("Invite", "Zoé");
    me.server.say_as("2; visit=a; last=1; ago=0", &[&joined]);
    assert_eq!(me.note().await, "2;turn=2;visit=a;seen=1");
    let mut stream = Stream::open(now(me.server.streams.recv()).await.unwrap()).await;
    let hello = &stream.hello;
    assert_eq!(
        (&*hello.protocol, &*hello.room, &*hello.id, &*hello.name),
        ("3.6", "ABC123", GUEST_ID, "Zoé")
    );
    let place = Place {
        version: 3,
        visit: Some(VISIT),
        turn: 3,
        seen: 1,
    };
    assert_eq!(hello.place, place);

    // `info` was sent while the WebSocket opened. It may have arrived, and then it is not said again.
    settle().await;
    let arrived = me.server.posts.try_recv().is_ok();
    stream.welcome(VISIT, arrived.into()).await;
    if !arrived {
        assert_eq!(stream.heard().await, INFO);
    }
    assert_eq!(flow(stream.heard()).await.0, NEED_SYNC);
    stream.tell(0, &play(1)).await;
    let mut told = Vec::new();
    while told.last() != Some(&timed(&play(1))) {
        told.push(me.shown().await);
    }
    // Connected once, and it did not look like a new start.
    let on = told.iter().filter(|m| m.contains(r#""connected":true"#));
    assert_eq!(on.count(), 2, "one for the answer, one for its `presence`");
    settle().await;
    assert!(me.server.notes.try_recv().is_err(), "it still polls");
    assert!(me.server.posts.try_recv().is_err());
    stream.quiet().await;
    assert_eq!(stream.seen, 1, "said once there is something to say");
}

/// A `send` is on its way when the stream opens, and only the relay knows whether it arrived.
#[tokio::test(start_paused = true)]
async fn what_we_say_during_the_change_to_a_stream() {
    for arrived in [true, false] {
        let mut me = Someone::polling().await;
        me.server.next_posts(&[PostFate::NeverAnswered]);
        me.page_says(&seek(1));
        let third = ("2;visit=a;number=3".to_owned(), seek(1));
        assert_eq!(me.posted_as().await, third);
        me.page_says(&seek(2));
        me.server.open_sockets(true);
        let mut stream = Stream::open(flow(me.server.streams.recv()).await.0.unwrap()).await;
        me.page_says(&seek(3));
        stream.welcome(VISIT, if arrived { 3 } else { 2 }).await;
        if !arrived {
            assert_eq!(stream.heard().await, seek(1));
        }
        assert_eq!(stream.heard().await, seek(2));
        assert_eq!(stream.heard().await, seek(3));
        stream.quiet().await;
        assert!(me.server.posts.try_recv().is_err(), "said twice");
    }
}

#[tokio::test(start_paused = true)]
async fn back_to_polls_when_the_stream_ends() {
    let (mut me, mut stream) = Someone::streaming().await;
    for time in [1, 2] {
        stream.tell(0, &play(time)).await;
        assert_eq!(me.shown().await, timed(&play(time)));
    }
    me.page_says(&seek(3));
    assert_eq!(stream.heard().await, seek(3));
    stream.quiet().await;
    assert_eq!(stream.seen, 3);
    // This one arrives, but the relay cannot say so any more.
    me.page_says(&seek(4));
    while now(stream.next(false)).await != Some(Some(seek(4))) {}
    drop(stream);
    me.page_says(&seek(5));

    let note = me.note().await;
    let turn = note.strip_prefix("2;turn=").unwrap();
    assert!(turn.ends_with(";visit=a;seen=3"), "{note}");
    for number in [4, 5] {
        let post = (format!("2;visit=a;number={number}"), seek(number));
        assert_eq!(me.posted_as().await, post);
    }
    me.server.say_as("2; visit=a; last=4; ago=0", &[&play(6)]);
    assert_eq!(me.shown().await, play(6));
    me.is_told_nothing().await;
    assert!(me.session.state().connected);

    // And to the next stream, which goes on from there.
    let next = flow(me.server.streams.recv()).await.0;
    let mut stream = Stream::open(next.unwrap()).await;
    assert_eq!(stream.hello.place.seen, 4);
    stream.welcome(VISIT, 5).await;
    stream.quiet().await;
    me.is_told_nothing().await;
}

#[tokio::test(start_paused = true)]
async fn a_numbered_message_is_sent_until_it_arrives() {
    let mut me = Someone::polling().await;
    me.server.next_posts(&[
        PostFate::Refused(502),
        PostFate::NeverAnswered,
        PostFate::Refused(400),
    ]);
    me.page_says(&seek(1));
    me.page_says(&seek(2));
    let first = ("2;visit=a;number=3".to_owned(), seek(1));
    assert_eq!(me.posted_as().await, first);
    let (again, after) = flow(me.server.posts.recv()).await;
    assert_eq!(again.unwrap().body, seek(1));
    assert!((1.4..1.8).contains(&after.as_secs_f64()), "{after:?}");
    let (again, after) = flow(me.server.posts.recv()).await;
    let again = again.unwrap();
    assert!((11.4..11.8).contains(&after.as_secs_f64()), "{after:?}");
    let ago: u32 = again.note.split("ago=").nth(1).unwrap().parse().unwrap();
    assert!((13_000..13_600).contains(&ago), "{ago}");
    // Refused for what it is: it would not get better.
    let second = ("2;visit=a;number=4".to_owned(), seek(2));
    assert_eq!(me.posted_as().await, second);
    settle().await;
    assert!(me.server.posts.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_stream_is_dead_when_a_beat_is_not_answered() {
    let (mut me, mut stream) = Someone::streaming().await;
    // Nobody says a word for two minutes.
    for _ in 0..30 {
        pass(secs(4.0)).await;
        stream.quiet().await;
    }
    assert!(me.server.polls.try_recv().is_err());
    me.page_says(&seek(1));
    let (_, after) = flow(me.server.polls.recv()).await;
    assert!((4.9..5.3).contains(&after.as_secs_f64()), "{after:?}");
    assert_eq!(me.posted().await, seek(1));
    assert!(me.session.state().connected);
    // It held for so long that the next one is tried at once.
    now(me.server.streams.recv()).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_websocket_that_does_not_open_is_tried_again_ever_later() {
    let mut me = Someone::new("Invite", false, false).await;
    me.attach();
    me.server.say_as("2; visit=a; last=0", &[]);
    for wait in [0.0, 1.0, 5.0, 30.0] {
        let tried = async { while me.server.others.recv().await.unwrap() != "/fast" {} };
        let (_, after) = flow(tried).await;
        let after = after.as_secs_f64();
        assert!((wait..wait + 0.5).contains(&after), "{wait}: {after}");
    }
    assert!(me.session.state().connected);
}

#[tokio::test(start_paused = true)]
async fn no_welcome_and_no_word() {
    let mut me = Someone::polling().await;
    me.server.open_sockets(true);
    let silent = Stream::open(flow(me.server.streams.recv()).await.0.unwrap()).await;
    me.server.forget_polls().await;
    let (_, after) = flow(me.server.polls.recv()).await;
    assert!((4.9..5.3).contains(&after.as_secs_f64()), "{after:?}");
    drop(silent);
    // Too many streams, or a newer one: the next try may do better.
    let mut busy = Stream::open(flow(me.server.streams.recv()).await.0.unwrap()).await;
    me.server.forget_polls().await;
    busy.answer(&Answer::Refused(Refused::Busy)).await;
    now(me.server.polls.recv()).await.unwrap();
    me.is_told_nothing().await;
}

#[tokio::test(start_paused = true)]
async fn a_stream_handed_over_takes_over() {
    let mut me = Someone::with_streams(true).await;
    me.attach();
    assert_eq!(me.note().await, "2; turn=1");
    let mut first = me.hand_over().await;
    let place = Place {
        version: 3,
        turn: 2,
        ..Place::default()
    };
    assert_eq!(first.hello.place, place);
    first.welcome(VISIT, 0).await;
    first.tell(0, JOINED).await;
    assert_eq!(first.heard().await, INFO);
    assert_eq!(flow(first.heard()).await.0, NEED_SYNC);
    first.quiet().await;
    me.forget();

    // Said on the first and not confirmed, then a newer one.
    first.tell(0, &play(1)).await;
    assert_eq!(me.shown().await, timed(&play(1)));
    me.page_says(&seek(1));
    while now(first.next(false)).await != Some(Some(seek(1))) {}
    let mut second = me.hand_over().await;
    let place = Place {
        version: 3,
        visit: Some(VISIT),
        turn: 3,
        seen: 2,
    };
    assert_eq!(second.hello.place, place);
    while now(first.next(false)).await.is_some() {}
    second.welcome(VISIT, 2).await;
    assert_eq!(second.heard().await, seek(1));
    second.quiet().await;

    // The address still works when it ends.
    me.server.forget_polls().await;
    drop(second);
    assert_eq!(me.note().await, "2;turn=4;visit=a;seen=2");
    me.is_told_nothing().await;
}

/// In 3.6 nobody knows whether a message arrived whose `send` was cut short.
#[tokio::test(start_paused = true)]
async fn a_message_without_a_number_is_waited_for() {
    let mut me = Someone::with_streams(true).await;
    me.attach();
    me.server.next_posts(&[PostFate::NeverAnswered]);
    // Said before anyone is in the room, as Stremio's page may.
    me.page_says(&seek(1));
    assert_eq!(me.posted_as().await, (String::new(), seek(1)));
    let (here, there) = duplex(4096);
    me.hand.send(Box::new(here)).unwrap();
    pass(secs(9.0)).await;
    let mut there: BoxStream = Box::new(there);
    let nothing = tokio::time::timeout(secs(0.0), there.read_u8()).await;
    assert!(nothing.is_err(), "it changed too early");
    pass(secs(1.5)).await;
    let mut stream = Stream::open(there).await;
    stream.welcome(VISIT, 0).await;
    assert_eq!(stream.heard().await, INFO, "and not said again");
}

#[tokio::test(start_paused = true)]
async fn a_session_on_streams_alone() {
    let mut me = Someone::with_streams(false).await;
    me.attach();
    assert_eq!(me.shown().await, status(false, ""));
    assert_eq!(me.shown().await, "?shell");
    let mut stream = me.hand_over().await;
    let place = Place {
        version: 3,
        turn: 1,
        ..Place::default()
    };
    assert_eq!(stream.hello.place, place);
    stream.welcome(VISIT, 0).await;
    stream.tell(0, JOINED).await;
    assert_eq!(me.shown().await, status(true, ""));
    assert_eq!(me.shown().await, status(true, r#""Hote","Invite""#));
    assert_eq!(stream.heard().await, INFO);
    assert_eq!(flow(stream.heard()).await.0, NEED_SYNC);
    stream.quiet().await;

    // The next one comes soon: nothing to see.
    drop(stream);
    pass(secs(4.0)).await;
    me.page_says(&seek(1));
    let mut stream = me.hand_over().await;
    stream.welcome(VISIT, 2).await;
    assert_eq!(stream.heard().await, seek(1));
    stream.quiet().await;
    me.is_told_nothing().await;

    // It does not.
    drop(stream);
    let (off, after) = flow(me.log.recv()).await;
    assert_eq!(off.unwrap(), status(false, r#""Hote","Invite""#));
    assert!((4.9..5.3).contains(&after.as_secs_f64()), "{after:?}");
    assert!(!me.session.state().connected);
    let mut stream = me.hand_over().await;
    stream.welcome(VISIT, 3).await;
    assert_eq!(me.shown().await, status(true, r#""Hote","Invite""#));
    assert_eq!(stream.heard().await, INFO);
    assert!(me.server.polls.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn being_refused_on_a_stream() {
    let version = Fatal::Version {
        host: "3.7".to_owned(),
    };
    for (why, fatal) in [
        (Refused::Full, Fatal::RoomFull),
        (Refused::Version("3.7".to_owned()), version),
    ] {
        // With an address too: nothing may answer there.
        for has_address in [false, true] {
            let mut me = Someone::with_streams(has_address).await;
            me.attach();
            let mut stream = me.hand_over().await;
            stream.answer(&Answer::Refused(why.clone())).await;
            assert_eq!(me.news().await, SessionEvent::Fatal(fatal.clone()));
        }
    }
}

/// The invite had no address, and nobody opens at the other end.
#[tokio::test(start_paused = true)]
async fn a_room_that_cannot_be_reached() {
    let mut me = Someone::with_streams(false).await;
    // Stremio is slow to start.
    pass(secs(61.0)).await;
    me.attach();
    pass(secs(30.0)).await;
    // Someone answers, but there is no room for us. The minute goes on.
    let mut busy = me.hand_over().await;
    busy.answer(&Answer::Refused(Refused::Busy)).await;
    pass(secs(25.0)).await;
    while let Ok(event) = me.events.try_recv() {
        assert_eq!(event, SessionEvent::State);
    }
    let (_, after) = flow(async {
        while me.events.recv().await.unwrap() != SessionEvent::Fatal(Fatal::Unreachable) {}
    })
    .await;
    assert!((4.7..5.3).contains(&after.as_secs_f64()), "{after:?}");
}

#[tokio::test(start_paused = true)]
async fn a_room_that_was_lost_is_waited_for() {
    let mut me = Someone::with_streams(false).await;
    me.attach();
    for _ in 0..2 {
        let mut stream = me.hand_over().await;
        stream.welcome(VISIT, 0).await;
        while !me.session.state().connected {
            settle().await;
        }
        drop(stream);
        pass(secs(58.0)).await;
        let mut late = me.hand_over().await;
        late.answer(&Answer::Refused(Refused::Late)).await;
        assert_eq!(me.notices().await, 0);
        pass(secs(3.0)).await;
        assert_eq!(me.notices().await, 1);
        assert!(!me.session.state().connected);
        // Once is enough.
        pass(secs(65.0)).await;
        assert_eq!(me.notices().await, 0);
    }
}

/// With an address, a poll will get an answer one day. The original asks for ever.
#[tokio::test(start_paused = true)]
async fn an_address_is_asked_for_ever() {
    let mut me = Someone::with_streams(true).await;
    me.attach();
    pass(secs(90.0)).await;
    assert_eq!(me.notices().await, 0);
    me.server.say(&[JOINED]);
    settle().await;
    assert!(me.session.state().connected);
}

#[tokio::test(start_paused = true)]
#[should_panic(expected = "a session needs an address or streams")]
async fn a_session_with_no_way_to_the_relay() {
    Someone::reaching("Invite", false, false, false, false).await;
}

/// We were away for so long that the others saw us leave, or the relay is another one.
#[tokio::test(start_paused = true)]
async fn what_was_said_in_an_earlier_visit_is_over() {
    let (mut me, stream) = Someone::streaming().await;
    me.server.next_posts(&[PostFate::Refused(403)]);
    drop(stream);
    me.page_says(&seek(1));
    assert_eq!(me.posted().await, seek(1));
    me.server.say_as("2; visit=b; last=1; ago=0", &[JOINED]);
    settle().await;
    me.page_says(&seek(2));
    let first = ("2;visit=b;number=1".to_owned(), seek(2));
    assert_eq!(me.posted_as().await, first);
    pass(secs(2.0)).await;
    assert!(me.server.posts.try_recv().is_err());
}

/// The page adds the age of a message to the position in it, and must know if it is the whole age.
#[tokio::test(start_paused = true)]
async fn how_old_a_message_is_when_it_arrives() {
    let received = async |me: &mut Someone, whole: bool| {
        let text = now(me.log.recv()).await.unwrap();
        assert_eq!(text.contains(r#","timed":true,"#), whole);
        let at = text.split_once(r#","receivedAt":"#).unwrap().1;
        let at: u64 = at.trim_end_matches('}').parse().unwrap();
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        unix.unwrap().as_millis() as u64 - at
    };
    let mut me = Someone::polling().await;
    me.server.say_as(
        "2; visit=a; last=4; ago=20000,3000,2000",
        &[&play(1), &play(2), &timed(&play(3))],
    );
    // An answer was on its way for a time that nobody knows.
    assert!((20_000..21_000).contains(&received(&mut me, false).await));
    assert!((3_000..4_000).contains(&received(&mut me, false).await));
    // Whoever sends it cannot say otherwise.
    assert!((2_000..3_000).contains(&received(&mut me, false).await));
    drop(me);
    let (mut me, mut stream) = Someone::streaming().await;
    stream.tell(7_000, &play(1)).await;
    assert!((7_000..8_000).contains(&received(&mut me, true).await));
}

#[tokio::test(start_paused = true)]
async fn a_message_that_is_too_long_does_not_end_the_stream() {
    // Longer than any message may be, and longer than any frame can be.
    for length in [8193, 70_000] {
        let long = format!(r#"{{"type":"seek","t":"{}"}}"#, "x".repeat(length - 22));
        assert_eq!(long.len(), length);
        let (me, mut stream) = Someone::streaming().await;
        me.page_says(&long);
        me.page_says(&seek(1));
        assert_eq!(stream.heard().await, seek(1));
        stream.quiet().await;

        // Said before anyone knows what the relay speaks.
        let mut me = Someone::new("Invite", false, false).await;
        me.attach();
        me.server.next_posts(&[PostFate::NeverAnswered]);
        me.page_says(&seek(1));
        me.page_says(&long);
        me.page_says(&seek(2));
        assert_eq!(me.posted().await, seek(1));
        me.server.say_as("2; visit=a; last=1; ago=0", &[JOINED]);
        assert_eq!(flow(me.server.posted()).await.0, seek(2));
    }
}

/// A list of messages in a list is one level deeper than the reader goes.
#[tokio::test(start_paused = true)]
async fn a_message_that_cannot_be_read_does_not_hold_up_the_others() {
    let mut me = Someone::polling().await;
    let deep = |levels: usize| {
        let (open, close) = ("[".repeat(levels), "]".repeat(levels));
        format!(r#"{{"type":"seek","time":1,"deep":{open}{close},"from":"Hote"}}"#)
    };
    me.server.say_as(
        "2; visit=a; last=4; ago=0,0,0",
        &[&deep(63), &deep(64), &play(1)],
    );
    assert_eq!(me.shown().await, deep(63));
    assert_eq!(me.shown().await, play(1));
    assert_eq!(me.note().await, "2;turn=3;visit=a;seen=4");
}

/// The one of an earlier version of ours: what it knows is what we speak.
#[tokio::test(start_paused = true)]
async fn a_relay_that_only_knows_the_first_version() {
    let mut me = Someone::with_streams(true).await;
    me.attach();
    me.server.say_as("1; visit=a; last=1; ago=0", &[JOINED]);
    assert_eq!(me.note().await, "2; turn=1");
    // We say what we know, and it takes the lower one.
    assert_eq!(me.note().await, "2;turn=2;visit=a;seen=1");
    settle().await;
    assert_eq!(me.session.state().role, None);
}

/// Somebody else's app may know a version after ours. Ours is used then.
#[tokio::test(start_paused = true)]
async fn a_relay_that_knows_a_newer_version() {
    let mut me = Someone::with_streams(true).await;
    me.attach();
    me.server
        .say_as("3; visit=a; last=1; ago=0; hat=9", &[JOINED]);
    assert_eq!(me.note().await, "2; turn=1");
    assert_eq!(me.note().await, "2;turn=2;visit=a;seen=1");
    let (here, mut there) = duplex(4096);
    me.hand.send(Box::new(here)).unwrap();
    let mut hello = Vec::new();
    while !hello.ends_with(b"}") {
        now(there.read_buf(&mut hello)).await.unwrap();
    }
    assert!(hello[3..].starts_with(br#"{"fast":3,"#), "{hello:?}");
    let welcome = br#"{"fast":3,"visit":"a","got":9,"time":5,"hat":true}"#;
    there.write_all(&[0, 0, welcome.len() as u8]).await.unwrap();
    there.write_all(welcome).await.unwrap();
    settle().await;
    me.forget();
    me.page_says(&seek(1));
    let mut heard = Vec::new();
    while !heard
        .windows(seek(1).len())
        .any(|w| w == seek(1).as_bytes())
    {
        now(there.read_buf(&mut heard)).await.unwrap();
    }
    assert!(me.server.notes.try_recv().is_err(), "it still polls");
}
