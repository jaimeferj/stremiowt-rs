//! The fast protocol beside 3.6 in one room: the same rules for both, and nothing lost or repeated between them.

use std::io;
use std::net::Ipv4Addr;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, duplex};
use tokio::net::{TcpSocket, TcpStream};
use tokio::time::{Instant, sleep, timeout};
use wt_fast::frames::{Answer, FromRelay, Hello, Refused, RelayReader, RelayWriter, guest_side};
use wt_fast::notes::{Answered, Numbered, Place, in_address};
use wt_fast::websocket::{WebSocket, derive_accept_key};
use wt_ports::{BoxStream, RelayControl};
use wt_protocol::HOST_ONLY_TYPES;
use wt_relay::{Relay, RelayConfig, Timings};

const NOT_FOUND: &str = "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 29\r\nConnection: close\r\n\r\nStremio Watch Together relay\n";

async fn relay() -> Relay {
    relay_with(Timings::default().gone).await
}

async fn relay_with(gone: Duration) -> Relay {
    let config = RelayConfig {
        port: 0,
        timings: Timings {
            hold: Duration::from_millis(150),
            gone,
            ..Timings::default()
        },
        ..RelayConfig::default()
    };
    Relay::start(config).await.unwrap()
}

/// One request of 3.6, and all of its answer. `note` is our header, if any.
async fn ask(relay: &Relay, first_line: &str, note: &str, body: &str) -> (String, String) {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, relay.port()))
        .await
        .unwrap();
    let note = match note {
        "" => String::new(),
        note => format!("X-WT-Fast: {note}\r\n"),
    };
    let length = body.len();
    let request = format!("{first_line} HTTP/1.1\r\n{note}Content-Length: {length}\r\n\r\n{body}");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    // Nothing at all for a poll that was overtaken.
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or_default();
    assert!(!head.contains("X-WT"), "{head}");
    (head.to_owned(), body.to_owned())
}

/// A poll of 3.6.
async fn poll(relay: &Relay, who: &str) -> String {
    let line = format!("GET /r/ROOM/poll?id={who}&name={who}&v=3.6");
    ask(relay, &line, "", "").await.1
}

async fn send(relay: &Relay, who: &str, body: &str) {
    let line = format!("POST /r/ROOM/send?id={who}");
    let (head, _) = ask(relay, &line, "", body).await;
    assert!(head.starts_with("HTTP/1.1 204 "), "{head}");
}

/// The note on an answer to someone who sent one, and the messages as 3.6 would write them.
fn numbered(body: &str) -> (Answered, String) {
    let mut lines = body.split('\n');
    let note = Answered::read(lines.next().unwrap()).expect(body);
    (note, format!("[{}]", lines.collect::<Vec<_>>().join(",")))
}

/// Presence of someone who joined or left, as everyone is told.
fn presence(event: &str, who: &str, members: &[&str]) -> String {
    let members = members.join(r#"",""#);
    format!(r#"{{"type":"presence","event":"{event}","who":"{who}","members":["{members}"]}}"#)
}

fn chat(text: &str) -> String {
    format!(r#"{{"type":"chat","text":"{text}"}}"#)
}

fn chat_from(who: &str, text: &str) -> String {
    format!(r#"{{"type":"chat","text":"{text}","from":"{who}"}}"#)
}

/// A guest whose app is ours.
struct Guest {
    who: String,
    place: Place,
}

struct Stream {
    read: RelayReader<BoxStream>,
    write: RelayWriter<BoxStream>,
    got: u32,
}

impl Guest {
    fn new(who: &str) -> Self {
        Self {
            who: who.to_owned(),
            place: Place::default(),
        }
    }

    fn hello(&self) -> Hello {
        Hello {
            protocol: "3.6".into(),
            room: "ROOM".into(),
            id: self.who.clone(),
            name: self.who.clone(),
            place: self.place,
        }
    }

    async fn say_hello(&mut self, stream: BoxStream) -> io::Result<(Stream, Answer)> {
        self.place.turn += 1;
        let (mut read, mut write) = guest_side(stream);
        write.hello(&self.hello());
        write.push().await?;
        let answer = read.answer().await?;
        let mut stream = Stream {
            read,
            write,
            got: 0,
        };
        if let Answer::Welcome { visit, got, .. } = answer {
            if self.place.visit != Some(visit) {
                self.place.seen = 0;
            }
            self.place.visit = Some(visit);
            stream.got = got;
        }
        Ok((stream, answer))
    }

    async fn stream(&mut self, relay: &Relay) -> Stream {
        let (here, there) = duplex(4096);
        relay.serve(Box::new(there));
        let (stream, answer) = self.say_hello(Box::new(here)).await.unwrap();
        assert!(matches!(answer, Answer::Welcome { .. }), "{answer:?}");
        stream
    }

    async fn refused(&mut self, relay: &Relay) -> Refused {
        let (here, there) = duplex(4096);
        relay.serve(Box::new(there));
        let (mut stream, answer) = self.say_hello(Box::new(here)).await.unwrap();
        let Answer::Refused(why) = answer else {
            panic!("welcome");
        };
        assert!(
            stream.read.next().await.is_err(),
            "the stream ends after it"
        );
        why
    }

    async fn poll(&mut self, relay: &Relay) -> String {
        self.place.turn += 1;
        let who = &self.who;
        let line = format!("GET /r/ROOM/poll?id={who}&name={who}&v=3.6");
        let place = self.place;
        let (_, body) = match place.visit {
            None => ask(relay, &line, &place.to_string(), "").await,
            Some(_) => ask(relay, &(line + &in_address(&place)), "", "").await,
        };
        let (note, body) = numbered(&body);
        self.place.visit = Some(note.visit);
        self.place.seen = note.last;
        body
    }

    async fn send(&self, relay: &Relay, number: u32, body: &str) -> String {
        let note = Numbered {
            visit: self.place.visit.unwrap(),
            number,
            ago: 0,
        };
        let line = format!("POST /r/ROOM/send?id={}{}", self.who, in_address(&note));
        let (head, body) = ask(relay, &line, "", body).await;
        format!("{} {body}", head.split(' ').nth(1).unwrap())
    }

    /// The next message of a stream.
    async fn hear(&mut self, stream: &mut Stream) -> String {
        loop {
            if let FromRelay::Message { text, .. } = stream.read.next().await.unwrap() {
                self.place.seen += 1;
                return text;
            }
        }
    }

    /// Tells the relay what has arrived, and waits until it knows.
    async fn confirm(&self, stream: &mut Stream) -> u32 {
        stream.write.beat(self.place.seen, 7);
        stream.write.push().await.unwrap();
        match stream.read.next().await.unwrap() {
            FromRelay::Beat { got, clock: 7, .. } => got,
            other => panic!("{other:?}"),
        }
    }
}

impl Stream {
    async fn say(&mut self, body: &str) {
        self.write.say(0, body);
        self.write.push().await.unwrap();
    }

    async fn is_quiet(&mut self) -> bool {
        let next = self.read.next();
        timeout(Duration::from_millis(50), next).await.is_err()
    }

    async fn is_over(&mut self) -> bool {
        self.read.next().await.is_err()
    }
}

#[tokio::test]
async fn both_protocols_in_one_room() {
    let relay = relay().await;
    assert_eq!(
        poll(&relay, "old").await,
        format!("[{}]", presence("join", "old", &["old"]))
    );
    let mut new = Guest::new("new");
    let mut stream = new.stream(&relay).await;
    let joined = presence("join", "new", &["old", "new"]);
    assert_eq!(new.hear(&mut stream).await, joined);
    assert_eq!(poll(&relay, "old").await, format!("[{joined}]"));

    send(&relay, "old", &chat("hi")).await;
    assert_eq!(new.hear(&mut stream).await, chat_from("old", "hi"));
    stream.say(&chat("hello")).await;
    stream.say(r#"{"type":"unknown","n":1.50}"#).await;
    // Each poll takes what is there.
    let mut heard = String::new();
    while !heard.contains("unknown") {
        heard += &poll(&relay, "old").await;
    }
    let both = format!(
        r#"{},{{"type":"unknown","n":1.50,"from":"new"}}"#,
        chat_from("new", "hello")
    );
    assert_eq!(
        heard.replace("][", ",").replace("[,", "["),
        format!("[{both}]")
    );
    assert!(stream.is_quiet().await, "nobody hears themselves");
}

#[tokio::test]
async fn from_polls_to_a_stream_and_back() {
    let relay = relay().await;
    poll(&relay, "old").await;
    let mut new = Guest::new("new");
    let joined = presence("join", "new", &["old", "new"]);
    assert_eq!(new.poll(&relay).await, format!("[{joined}]"));

    // Said between a poll and a stream.
    send(&relay, "old", &chat("1")).await;
    let mut stream = new.stream(&relay).await;
    assert_eq!(new.hear(&mut stream).await, chat_from("old", "1"));
    // On its way when the stream breaks: the guest cannot have seen it, and gets it from the next poll.
    send(&relay, "old", &chat("2")).await;
    drop(stream);
    send(&relay, "old", &chat("3")).await;
    let both = [chat_from("old", "2"), chat_from("old", "3")].join(",");
    assert_eq!(new.poll(&relay).await, format!("[{both}]"));

    // A poll is held while a stream takes over. What is said then goes over the stream, once.
    let (who, turn) = (new.who.clone(), new.place);
    let held = async {
        let place = Place {
            turn: turn.turn + 1,
            ..turn
        };
        let line = format!("GET /r/ROOM/poll?id={who}&name={who}&v=3.6");
        ask(&relay, &line, &place.to_string(), "").await
    };
    let switch = async {
        sleep(Duration::from_millis(50)).await;
        new.place.turn += 1;
        let mut stream = new.stream(&relay).await;
        send(&relay, "old", &chat("4")).await;
        assert_eq!(new.hear(&mut stream).await, chat_from("old", "4"));
        stream
    };
    let (nothing, mut stream) = tokio::join!(held, switch);
    assert_eq!(nothing, Default::default());

    // One stream replaces another. What was not confirmed comes again, what was does not.
    assert_eq!(new.confirm(&mut stream).await, 0);
    send(&relay, "old", &chat("5")).await;
    let mut second = new.stream(&relay).await;
    assert_eq!(new.hear(&mut second).await, chat_from("old", "5"));
    assert!(second.is_quiet().await);
    let _ = stream.read.next().await;
    assert!(stream.is_over().await);

    // A poll that was overtaken gets nothing.
    let late = Place {
        turn: 1,
        ..new.place
    };
    let mut slow = TcpStream::connect((Ipv4Addr::LOCALHOST, relay.port()))
        .await
        .unwrap();
    let request =
        format!("GET /r/ROOM/poll?id=new&name=new&v=3.6 HTTP/1.1\r\nX-WT-Fast: {late}\r\n\r\n");
    slow.write_all(request.as_bytes()).await.unwrap();
    assert_eq!(slow.read_to_end(&mut Vec::new()).await.unwrap(), 0);
    assert!(second.is_quiet().await, "and takes nothing away");

    // Nobody was told about any of this.
    assert_eq!(poll(&relay, "old").await, format!("[{joined}]"));
    assert_eq!(poll(&relay, "old").await, "[]");
}

/// The relay does not know the visit any more, or never told the guest: something was still on its way when a newer
/// stream came.
#[tokio::test]
async fn a_late_poll_does_not_end_a_new_visit() {
    let relay = relay().await;
    for visit in [None, Some(7)] {
        let who = format!("new{}", visit.unwrap_or(0));
        let mut new = Guest::new(&who);
        let late = Place {
            visit,
            turn: 5,
            seen: 9,
        };
        new.place = late;
        let mut stream = new.stream(&relay).await;
        assert_ne!(new.place.visit, visit);
        new.hear(&mut stream).await;
        let line = format!("GET /r/ROOM/poll?id={who}&name={who}&v=3.6");
        let nothing = ask(&relay, &line, &late.to_string(), "").await;
        assert_eq!(nothing, Default::default());
        assert!(stream.is_quiet().await, "it goes on");
    }

    // Asked again before the first answer arrived: the same visit, and nothing is lost.
    let mut new = Guest::new("again");
    let first = new.poll(&relay).await;
    let visit = new.place.visit;
    new.place = Place {
        turn: 1,
        ..Place::default()
    };
    assert_eq!(new.poll(&relay).await, first);
    assert_eq!(new.place.visit, visit);
}

/// What waits for a guest stays until they say that they have it. Whoever asks and does not read gets it once, not
/// as often as they ask.
#[tokio::test]
async fn an_answer_nobody_reads_ends_with_the_next_poll() {
    let relay = relay().await;
    let mut new = Guest::new("new");
    new.poll(&relay).await;
    // More than the 4 MB that Linux keeps for someone who does not read: each `<` is written with six characters.
    poll(&relay, "old").await;
    let long = format!(r#"{{"type":"x","t":"{}"}}"#, "<".repeat(8000));
    for _ in 0..190 {
        send(&relay, "old", &long).await;
    }
    let whole = 190 * 6 * 8000;
    let mut ask = async || {
        new.place.turn += 1;
        let socket = TcpSocket::new_v4().unwrap();
        socket.set_recv_buffer_size(4096).unwrap();
        let to = (Ipv4Addr::LOCALHOST, relay.port()).into();
        let mut stream = socket.connect(to).await.unwrap();
        let place = new.place;
        let request = format!(
            "GET /r/ROOM/poll?id=new&name=new&v=3.6 HTTP/1.1\r\nX-WT-Fast: {place}\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        // It has begun.
        stream.read_exact(&mut [0; 9]).await.unwrap();
        stream
    };
    let mut first = ask().await;
    let mut second = ask().await;
    let mut all = Vec::new();
    let _ = first.read_to_end(&mut all).await;
    assert!(all.len() < whole, "{}", all.len());
    // The one that counts is still there for whoever reads slowly.
    all.clear();
    second.read_to_end(&mut all).await.unwrap();
    assert!(all.len() > whole, "{}", all.len());
}

#[tokio::test]
async fn what_is_said_twice_is_heard_once() {
    let relay = relay().await;
    poll(&relay, "old").await;
    let mut new = Guest::new("new");
    new.poll(&relay).await;
    poll(&relay, "old").await;
    assert_eq!(new.send(&relay, 1, &chat("1")).await, "204 ");
    assert_eq!(new.send(&relay, 1, &chat("1")).await, "204 ");
    // One that is refused counts too: it would not get better.
    assert_eq!(new.send(&relay, 2, "null").await, "400 bad msg");
    assert_eq!(new.send(&relay, 2, "null").await, "204 ");
    let mut stream = new.stream(&relay).await;
    assert_eq!(stream.got, 2);
    stream.say(&chat("3")).await;
    stream.say("nonsense").await;
    assert_eq!(new.confirm(&mut stream).await, 4);
    // The guest did not hear that the third arrived.
    assert_eq!(new.send(&relay, 3, &chat("3")).await, "204 ");
    let heard = [chat_from("new", "1"), chat_from("new", "3")].join(",");
    assert_eq!(poll(&relay, "old").await, format!("[{heard}]"));

    let stranger = Guest {
        place: Place {
            visit: Some(new.place.visit.unwrap() ^ 1),
            ..new.place
        },
        ..Guest::new("new")
    };
    let refused = stranger.send(&relay, 9, &chat("9")).await;
    assert_eq!(refused, "403 not in room");
    assert_eq!(poll(&relay, "old").await, "[]");
}

#[tokio::test]
async fn the_rules_are_the_same_over_a_stream() {
    let relay = relay().await;
    relay.set_host_id("host");
    poll(&relay, "host").await;
    let mut new = Guest::new("new");
    let mut stream = new.stream(&relay).await;
    new.hear(&mut stream).await;
    poll(&relay, "host").await;

    let pause = r#"{"type":"pause","time":1}"#;
    let paused = r#"{"type":"pause","time":1,"from":"new"}"#;
    // Only the host sends these.
    for kind in HOST_ONLY_TYPES {
        stream.say(&format!(r#"{{"type":"{kind}"}}"#)).await;
    }
    stream.say(pause).await;
    // Whoever says that they are someone else is not believed.
    stream.say(r#"{"type":"seek","from":"host"}"#).await;
    new.confirm(&mut stream).await;
    let seek = r#"{"type":"seek","from":"new"}"#;
    assert_eq!(poll(&relay, "host").await, format!("[{paused},{seek}]"));
    relay.set_admin(true);
    stream.say(pause).await;
    new.confirm(&mut stream).await;
    assert_eq!(poll(&relay, "host").await, "[]");

    // Five in ten seconds, whichever way they come.
    new.send(&relay, 100, &chat("0")).await;
    let mut stream = new.stream(&relay).await;
    for n in 1..9 {
        stream.say(&chat(&n.to_string())).await;
    }
    new.confirm(&mut stream).await;
    new.send(&relay, 200, &chat("9")).await;
    let heard: Vec<_> = (0..5).map(|n| chat_from("new", &n.to_string())).collect();
    assert_eq!(poll(&relay, "host").await, format!("[{}]", heard.join(",")));

    // As long as a send may be, and one longer.
    let mut stream = new.stream(&relay).await;
    let long = |length: usize| format!(r#"{{"type":"x","t":"{}"}}"#, "x".repeat(length - 19));
    stream.say(&long(8192)).await;
    new.confirm(&mut stream).await;
    assert!(poll(&relay, "host").await.len() > 8192);
    stream.write.say(0, &long(8193));
    let _ = stream.write.push().await;
    assert!(stream.is_over().await);
    assert_eq!(poll(&relay, "host").await, "[]");
}

#[tokio::test]
async fn twenty_people_whichever_way_they_come() {
    let relay = relay().await;
    let mut streams = Vec::new();
    for n in 0..20 {
        let who = format!("p{n}");
        if n % 2 == 0 {
            poll(&relay, &who).await;
        } else {
            streams.push(Guest::new(&who).stream(&relay).await);
        }
    }
    let mut late = Guest::new("late");
    assert_eq!(late.refused(&relay).await, Refused::Full);
    assert_eq!(poll(&relay, "late").await, "salon plein");
    let line = "GET /r/ROOM/poll?id=late&name=late&v=3.6";
    let (head, body) = ask(&relay, line, "1; turn=1", "").await;
    assert!(head.starts_with("HTTP/1.1 403 "), "{head}");
    assert_eq!(body, "salon plein");
    // Someone who is in the room already is not one more.
    Guest::new("p0").stream(&relay).await;
}

/// A client id is all it takes to push someone out, as in 3.6. It gives no more than that.
#[tokio::test]
async fn whoever_knows_an_id_gets_what_a_poll_would_give() {
    let relay = relay().await;
    relay.set_host_id("host");
    let mut host = Guest::new("host");
    let mut mine = host.stream(&relay).await;
    host.hear(&mut mine).await;
    poll(&relay, "old").await;
    host.hear(&mut mine).await;
    let heard = host.confirm(&mut mine).await;
    assert_eq!(heard, 0);

    // They may name a visit, or none, as the host did when it came.
    for visit in [Some(1), None] {
        let mut thief = Guest {
            place: Place {
                visit,
                turn: u32::MAX - 1,
                seen: 50,
            },
            ..Guest::new("host")
        };
        let mut theirs = thief.stream(&relay).await;
        assert_ne!(thief.place.visit, host.place.visit);
        assert!(mine.is_over().await);
        assert!(
            theirs.is_quiet().await,
            "what the host has heard is not told again"
        );
        assert_eq!(poll(&relay, "old").await, "[]", "and nobody was told");

        // The host takes its place back with the first thing it does.
        mine = host.stream(&relay).await;
        assert!(theirs.is_over().await);
        send(&relay, "old", &chat("still there?")).await;
        assert_eq!(host.hear(&mut mine).await, chat_from("old", "still there?"));
        host.confirm(&mut mine).await;
    }
}

/// A guest who reads nothing keeps the relay writing. It must still notice that a newer stream has the place.
#[tokio::test]
async fn a_stream_that_is_not_read_ends_with_the_next_one() {
    let relay = relay().await;
    poll(&relay, "old").await;
    let mut new = Guest::new("new");
    let mut stuck = new.stream(&relay).await;
    poll(&relay, "old").await;
    // More than fits in between, and nothing that gets shorter.
    let mut noise = 1u64;
    let mut letter = |_| {
        noise = noise.wrapping_mul(6364136223846793005).wrapping_add(1);
        char::from(b'a' + (noise >> 33) as u8 % 26)
    };
    for _ in 0..3 {
        let text: String = (0..8000).map(&mut letter).collect();
        send(&relay, "old", &format!(r#"{{"type":"x","t":"{text}"}}"#)).await;
    }
    let mut stream = new.stream(&relay).await;
    let ends = async {
        while {
            stuck.write.say(0, &chat("from before"));
            stuck.write.push().await.is_ok()
        } {
            sleep(Duration::from_millis(1)).await;
        }
    };
    timeout(Duration::from_secs(5), ends).await.unwrap();
    new.hear(&mut stream).await;
    assert_eq!(poll(&relay, "old").await, "[]", "nor is it heard");
}

#[tokio::test]
async fn versions() {
    let relay = relay().await;
    // Another version of the messages is refused, whichever way.
    let mut old = Guest::new("a");
    let (here, there) = duplex(4096);
    relay.serve(Box::new(there));
    let (mut read, mut write) = guest_side(here);
    write.hello(&Hello {
        protocol: "3.5".into(),
        ..old.hello()
    });
    write.push().await.unwrap();
    let refused = Answer::Refused(Refused::Version("3.6".into()));
    assert_eq!(read.answer().await.unwrap(), refused);
    // Someone who knows a higher version of ours gets the number of ours, and both use that one.
    let line = "GET /r/ROOM/poll?id=a&name=a&v=3.6";
    let (_, body) = ask(&relay, line, "2; turn=1; hat=9", "").await;
    assert!(body.starts_with("1; visit="), "{body}");
    old.place.visit = Some(numbered(&body).0.visit);
    old.place.seen = 1;
    let (here, there) = duplex(4096);
    relay.serve(Box::new(there));
    let (mut to, mut from) = (here, Vec::new());
    let visit = old.place.visit.unwrap();
    let hello = format!(
        r#"{{"fast":2,"v":"3.6","room":"ROOM","id":"a","name":"a","turn":2,"visit":"{visit:x}","seen":1,"hat":9}}"#
    );
    to.write_all(&[0, 0, hello.len() as u8]).await.unwrap();
    to.write_all(hello.as_bytes()).await.unwrap();
    while !from.ends_with(b"}") {
        to.read_buf(&mut from).await.unwrap();
    }
    let welcome = format!(r#"{{"fast":1,"visit":"{visit:x}","got":0,"time":"#);
    assert!(from[3..].starts_with(welcome.as_bytes()), "{from:?}");
    // A header that says nothing we know is one that is not there.
    let line = "GET /r/ROOM/poll?id=b&name=b&v=3.6";
    let (_, body) = ask(&relay, line, "0; turn=1", "").await;
    assert_eq!(body, format!("[{}]", presence("join", "b", &["a", "b"])));
}

#[tokio::test]
async fn a_websocket_only_for_our_app() {
    let relay = relay().await;
    let connect = async || {
        TcpStream::connect((Ipv4Addr::LOCALHOST, relay.port()))
            .await
            .unwrap()
    };
    let upgrade = "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";
    let ours = "X-WT-Fast: 1\r\n";
    for request in [
        format!("GET /fast HTTP/1.1\r\n{upgrade}\r\n"),
        format!("GET /fast HTTP/1.1\r\n{ours}\r\n"),
        format!("GET /fast HTTP/1.1\r\nX-WT-Fast: 0\r\n{upgrade}\r\n"),
        format!("POST /fast HTTP/1.1\r\n{ours}{upgrade}\r\n"),
        format!("GET /faster HTTP/1.1\r\n{ours}{upgrade}\r\n"),
        "GET /nothing HTTP/1.1\r\n\r\n".to_owned(),
    ] {
        let mut stream = connect().await;
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        assert_eq!(answer, NOT_FOUND, "{request}");
    }

    let mut stream = connect().await;
    let request = format!("GET /fast HTTP/1.1\r\nX-WT-Fast: 2\r\n{upgrade}\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        head.push(stream.read_u8().await.unwrap().into());
    }
    let key = derive_accept_key(b"dGhlIHNhbXBsZSBub25jZQ==");
    assert_eq!(
        head,
        format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {key}\r\nX-WT-Fast: 1\r\n\r\n"
        )
    );
    let mut new = Guest::new("new");
    let socket = WebSocket::client(stream).await;
    let (mut stream, _) = new.say_hello(Box::new(socket)).await.unwrap();
    let joined = presence("join", "new", &["new"]);
    assert_eq!(new.hear(&mut stream).await, joined);
    poll(&relay, "old").await;
    new.hear(&mut stream).await;
    stream.say(&chat("over a socket")).await;
    let mut heard = String::new();
    while !heard.contains("socket") {
        heard = poll(&relay, "old").await;
    }
    drop(relay);
    assert!(stream.is_over().await);
}

/// Nothing here goes over the network, so the time that passes is not real.
#[tokio::test(start_paused = true)]
async fn whoever_does_not_say_who_they_are_is_not_waited_for() {
    let relay = relay().await;
    let open = || {
        let (here, there) = duplex(4096);
        relay.serve(Box::new(there));
        here
    };
    let ends = async |mut stream: DuplexStream| {
        let start = Instant::now();
        assert_eq!(stream.read(&mut [0]).await.unwrap(), 0);
        start.elapsed().as_secs()
    };
    let mut silent: Vec<_> = (0..16).map(|_| open()).collect();
    // Half a hello is none.
    silent[0].write_all(&[0, 0, 90, b'{']).await.unwrap();
    assert_eq!(ends(open()).await, 0, "one too many");
    assert_eq!(ends(silent.remove(0)).await, 10);
    for stream in silent {
        assert_eq!(ends(stream).await, 0);
    }
    // They were in nobody's way for longer than that.
    let mut guest = Guest::new("a");
    let mut stream = guest.stream(&relay).await;
    guest.hear(&mut stream).await;

    // As many as have a place, and one more.
    let mut others = Vec::new();
    for n in 1..64 {
        let mut other = Guest::new(&format!("p{n}"));
        let (here, there) = duplex(4096);
        relay.serve(Box::new(there));
        let mut hello = other.hello();
        hello.room = format!("ROOM{}", n % 8);
        other.place.turn += 1;
        let (read, mut write) = guest_side(here);
        write.hello(&hello);
        write.push().await.unwrap();
        others.push((read, write));
    }
    for (read, _) in &mut others {
        assert!(matches!(read.answer().await, Ok(Answer::Welcome { .. })));
    }
    assert_eq!(Guest::new("late").refused(&relay).await, Refused::Busy);
    others.pop();
    sleep(Duration::from_millis(1)).await;
    Guest::new("late").stream(&relay).await;
}

#[tokio::test(start_paused = true)]
async fn a_silent_stream_ends_and_whoever_comes_back_too_late_is_new() {
    // The relay counts absence with the time of day, which is real here. So nobody may be away at all.
    let relay = relay_with(Duration::ZERO).await;
    let start = Instant::now();
    let mut quiet = Guest::new("quiet");
    let mut silent = quiet.stream(&relay).await;
    quiet.hear(&mut silent).await;
    let mut other = Guest::new("other");
    let mut stream = other.stream(&relay).await;
    other.hear(&mut stream).await;
    quiet.hear(&mut silent).await;
    // Beats keep the other one here.
    let left = async {
        loop {
            sleep(Duration::from_secs(1)).await;
            stream.write.beat(other.place.seen, 0);
            stream.write.push().await.unwrap();
            if let FromRelay::Message { text, .. } = stream.read.next().await.unwrap() {
                return (text, start.elapsed().as_secs());
            }
        }
    };
    let over = async {
        assert!(silent.is_over().await);
        start.elapsed().as_secs()
    };
    let (over, (left, when)) = tokio::join!(over, left);
    assert_eq!(over, 25);
    assert_eq!(left, presence("leave", "quiet", &["other"]));
    assert!(
        (25..=31).contains(&when),
        "somebody looks every 5 s: {when}"
    );

    // They come back as someone new, whatever they think. What they had still to say is not taken from there.
    let before = quiet.place.visit;
    let mut back = quiet.stream(&relay).await;
    assert_ne!(quiet.place.visit, before);
    assert_eq!(back.got, 0);
    let joined = presence("join", "quiet", &["other", "quiet"]);
    assert_eq!(quiet.hear(&mut back).await, joined);
}

#[tokio::test(start_paused = true)]
async fn nobody_is_read_faster_than_a_hundred_a_second() {
    let relay = relay().await;
    let mut listener = Guest::new("listener");
    let mut hears = listener.stream(&relay).await;
    listener.hear(&mut hears).await;
    let mut talker = Guest::new("talker");
    let mut talks = talker.stream(&relay).await;
    listener.hear(&mut hears).await;
    let start = Instant::now();
    let talk = async {
        for n in 0..350 {
            talks.write.say(0, &format!(r#"{{"type":"n","n":{n}}}"#));
        }
        talks.write.push().await.unwrap();
        sleep(Duration::from_secs(1)).await;
    };
    let hear = async {
        for n in 0..350 {
            let text = listener.hear(&mut hears).await;
            assert_eq!(text, format!(r#"{{"type":"n","n":{n},"from":"talker"}}"#));
            if n % 50 == 0 {
                hears.write.beat(listener.place.seen, 0);
                hears.write.push().await.unwrap();
            }
        }
    };
    tokio::join!(talk, hear);
    assert_eq!(start.elapsed().as_secs(), 3);
}

#[tokio::test(start_paused = true)]
async fn messages_say_how_old_they_are() {
    let relay = relay().await;
    let mut a = Guest::new("a");
    let mut from = a.stream(&relay).await;
    let mut b = Guest::new("b");
    let mut to = b.stream(&relay).await;
    b.hear(&mut to).await;
    sleep(Duration::from_secs(100)).await;
    // Both streams have ended by then. The relay's clock goes on.
    let mut from2 = a.stream(&relay).await;
    let mut to = b.stream(&relay).await;
    let _ = from.is_over().await;
    let time = async |stream: &mut Stream| {
        stream.write.beat(0, 0);
        stream.write.push().await.unwrap();
        loop {
            if let FromRelay::Beat { time, .. } = stream.read.next().await.unwrap() {
                return time;
            }
        }
    };
    let now = time(&mut from2).await;
    assert!((99_000..101_000).contains(&now));
    // Believed, too old, and not said yet.
    for (said, heard) in [
        (now - 300, now - 300),
        (now - 90_000, now - 60_000),
        (now + 5000, now),
    ] {
        from2.write.say(said, r#"{"type":"n"}"#);
        from2.write.push().await.unwrap();
        loop {
            if let FromRelay::Message { said, text } = to.read.next().await.unwrap()
                && text.contains(r#""n""#)
            {
                assert_eq!(said, heard);
                break;
            }
        }
    }
}
