//! The call of a room. The program that carries it is played by the test, and what the people's programs say to each other
//! about it goes through a real room.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::time::timeout;
use wt_app::{Part, Program};
use wt_invite::Invite;
use wt_protocol::{Msg, Value, json};

use crate::host::{is_asked, is_the_host};
use crate::{ADDRESS, Person};

/// A part of the program that carries the call.
struct Fake {
    part: Part,
    told: mpsc::UnboundedReceiver<String>,
    says: mpsc::UnboundedSender<String>,
}

impl Fake {
    fn says(&self, line: &str) {
        self.says.send(line.to_owned()).unwrap();
    }

    async fn hears(&mut self) -> Option<Msg> {
        let line = timeout(Duration::from_secs(20), self.told.recv()).await;
        let line = line.expect("it is not told anything");
        line.map(|line| json::parse_msg(&line).unwrap().unwrap())
    }

    async fn is_told(&mut self, what: &str) -> Msg {
        let msg = self.hears().await.unwrap();
        assert_eq!(msg.str("do"), Some(what), "{msg:?}");
        msg
    }

    /// Reads on until it was told of these people, a letter each, and of a relay if it does not have one yet.
    async fn knows(&mut self, people: &str, mut has_relay: bool) {
        let mut knows = false;
        while !(knows && has_relay) {
            let msg = self.hears().await.expect("it was ended");
            match msg.str("do") {
                Some("relay") => has_relay = true,
                Some("people") => {
                    let list = msg.arr("list").unwrap().iter();
                    let ids = list.map(|id| id.as_str().unwrap().to_owned());
                    // The relay is told of its own computer last.
                    let ids: BTreeSet<String> = ids.collect();
                    knows = ids.into_iter().eq(people.chars().map(id));
                }
                other => panic!("{other:?}"),
            }
        }
    }
}

fn id(letter: char) -> String {
    letter.to_string().repeat(64)
}

type Started = mpsc::UnboundedReceiver<Fake>;

async fn person(name: &str, first: &str) -> (Person, Started) {
    let (start, started) = mpsc::unbounded_channel();
    let person = Person::start_with(name, first, |setup| {
        setup.options.call_program = Ok(Arc::new(move |part| {
            let (tell, told) = mpsc::unbounded_channel();
            let (say, says) = mpsc::unbounded_channel();
            let fake = Fake {
                part,
                told,
                says: say,
            };
            start.send(fake).unwrap();
            Ok(Program { tell, says })
        }));
    });
    (person.await, started)
}

async fn next(started: &mut Started, part: Part) -> Fake {
    let fake = timeout(Duration::from_secs(20), started.recv()).await;
    let fake = fake.expect("it does not start").unwrap();
    assert_eq!(fake.part, part);
    fake
}

/// Joins the call. Their `id` is this letter.
async fn joins(person: &Person, started: &mut Started, letter: char) -> Fake {
    person.types("call on").await.unwrap();
    let mut fake = next(started, Part::Call).await;
    fake.is_told("join").await;
    fake.says(&format!(r#"{{"is":"ready","id":"{}"}}"#, id(letter)));
    fake
}

impl Person {
    async fn call(&self, what: &str, is_so: impl Fn(&Msg) -> bool) -> Msg {
        let panel = self
            .stremio
            .panel(what, |panel| panel.obj("call").is_some_and(&is_so));
        panel.await.obj("call").unwrap().clone()
    }
}

/// The names of the others in the call.
fn names(call: &Msg) -> Vec<String> {
    let people = call.arr("people").unwrap().iter();
    let names = people.map(|person| match person {
        Value::Obj(person) => person.str("name").unwrap().to_owned(),
        other => panic!("{other:?}"),
    });
    names.collect()
}

#[tokio::test]
async fn two_people_call() {
    let (ana, mut anas) = person("Ana", "host").await;
    let code = ana.invite().await;
    let (bea, mut beas) = person("Bea", &format!("join {code}")).await;
    ana.is_with(2).await;
    bea.is_with(2).await;
    assert!(
        ana.types("mic on")
            .await
            .unwrap_err()
            .contains("not in the call")
    );
    let printed = ana.types("call off").await.unwrap();
    assert_eq!(printed, ["You are not in the call."]);

    // Bea starts. Only then the host's computer runs a relay for calls, although Ana is not in it.
    assert!(anas.is_empty() && beas.is_empty());
    let printed = bea.types("call on").await.unwrap();
    assert!(
        printed[0].contains("microphone and camera stay off"),
        "{printed:?}"
    );
    let mut b = next(&mut beas, Part::Call).await;
    let join = b.is_told("join").await;
    // The people in this test do not connect directly.
    assert!(!join.flag("direct"));
    let (id_a, id_b) = (id('a'), id('b'));
    b.says(&format!(r#"{{"is":"ready","id":"{id_b}"}}"#));
    let mut relay = next(&mut anas, Part::Relay).await;
    let invite = Invite::parse(&code).unwrap();
    assert_eq!(
        relay.hears().await.unwrap().str("token"),
        Some(&*invite.room)
    );

    // It lets nobody else in.
    let people = |msg: &Msg| json::write_msg(msg).unwrap();
    let now = people(&relay.is_told("people").await);
    assert_eq!(now, format!(r#"{{"do":"people","list":["{id_b}"]}}"#));

    // What comes for the relay goes through the room's own server.
    let behind = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = behind.local_addr().unwrap().port();
    relay.says(&format!(r#"{{"is":"relay","port":{port}}}"#));
    let told = b.is_told("relay").await;
    let url = told.str("url").unwrap().to_owned();
    assert_eq!(told.str("token"), Some(&*invite.room));
    let server = invite
        .server
        .unwrap()
        .replace(&ADDRESS.to_string(), "127.0.0.1");
    assert_eq!(url, format!("{server}/call/"));
    let upgrade = async |url: &str| {
        let address = url.strip_prefix("http://").unwrap();
        let (address, _) = address.split_once('/').unwrap();
        let mut stream = TcpStream::connect(address).await.unwrap();
        let head = "GET /call/relay HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n";
        stream.write_all(head.as_bytes()).await.unwrap();
        stream
    };
    let _through = upgrade(&url).await;
    timeout(Duration::from_secs(20), behind.accept())
        .await
        .unwrap()
        .unwrap();
    let old = bea
        .call("Bea is in", |call| call.str("joined") == Some("yes"))
        .await;
    assert!(!old.contains("quality"));

    // Ana sees that and joins from the panel.
    let call = ana.call("Bea calls", |call| names(call) == ["Bea"]).await;
    assert!(call.str("hint").is_some());
    assert_eq!(call.str("joined"), Some("no"));
    ana.clicks(r#""action":"call","on":true"#);
    let mut a = next(&mut anas, Part::Call).await;
    let join = a.is_told("join").await;
    let defaults = join.obj("quality").unwrap();
    assert_eq!(defaults.get("upload"), Some(&Value::Int(256)));
    assert_eq!(defaults.get("download"), Some(&Value::Int(256)));
    assert_eq!(defaults.get("height"), Some(&Value::Int(240)));
    assert_eq!(defaults.get("fps"), Some(&Value::Int(15)));
    assert_eq!(defaults.get("bitrate"), Some(&Value::Int(0)));
    assert!(!defaults.flag("hevc") && defaults.flag("adaptive"));
    assert!(defaults.flag("receive"));
    a.is_told("relay").await;
    a.says(&format!(r#"{{"is":"ready","id":"{id_a}","quality":true}}"#));
    assert!(people(&a.is_told("people").await).contains(&id_b));
    assert!(people(&b.is_told("people").await).contains(&id_a));
    let now = people(&relay.is_told("people").await);
    assert!(now.contains(&id_a) && now.contains(&id_b), "{now}");

    ana.call("settings offered", |call| call.contains("quality"))
        .await;
    ana.clicks(r#""action":"camera-quality","key":"upload","value":-1"#);
    ana.clicks(r#""action":"camera-quality","key":"download","value":128"#);
    let changed = a.is_told("quality").await;
    assert_eq!(changed.get("download"), Some(&Value::Int(128)));
    assert_eq!(changed.get("upload"), Some(&Value::Int(256)));
    let off = ana
        .call("settings applied", |call| {
            call.obj("quality")
                .and_then(|quality| quality.get("download"))
                == Some(&Value::Int(128))
        })
        .await;
    assert!(!off.flag("mic") && !off.flag("camera"));

    a.says(r#"{"is":"devices","what":"mic","list":[{"id":"private-1","name":"Desk Mic"}]}"#);
    let choices = ana
        .call("microphones", |c| {
            c.get("selectedMic") == Some(&Value::Int(0))
        })
        .await;
    assert_eq!(
        choices.arr("microphones").unwrap()[1].as_str(),
        Some("Desk Mic")
    );
    assert!(!json::write_msg(&choices).unwrap().contains("private-1"));
    ana.clicks(r#""action":"use-mic","name":"Desk Mic""#);
    ana.call("chosen but still off", |c| {
        !c.flag("mic") && c.get("selectedMic") == Some(&Value::Int(1))
    })
    .await;
    assert!(
        ana.types("mic list")
            .await
            .unwrap()
            .iter()
            .any(|s| s == "* Desk Mic")
    );
    ana.clicks(r#""action":"mic","on":true"#);
    assert_eq!(a.is_told("use").await.str("id"), Some("private-1"));
    a.says(r#"{"is":"mic","on":true,"id":"private-1","error":null}"#);
    ana.call("the microphone", |call| call.flag("mic")).await;
    ana.clicks(r#""action":"camera","on":true"#);
    assert!(a.is_told("camera").await.flag("on"));
    a.says(r#"{"is":"camera","on":true,"error":null}"#);
    ana.call("the camera", |call| call.flag("camera")).await;
    ana.clicks(r#""action":"camera-quality","key":"height","value":144"#);
    let live = a.is_told("quality").await;
    assert_eq!(live.get("height"), Some(&Value::Int(144)));
    assert_eq!(live.get("download"), Some(&Value::Int(128)));
    for (key, value) in [
        ("fps", "10"),
        ("bitrate", "75"),
        ("hevc", "true"),
        ("adaptive", "false"),
    ] {
        ana.clicks(&format!(
            r#""action":"camera-quality","key":"{key}","value":{value}"#
        ));
        let changed = a.is_told("quality").await;
        assert_eq!(changed.get("fps"), Some(&Value::Int(10)));
        if key == "adaptive" {
            assert!(changed.flag("hevc") && !changed.flag("adaptive"));
            assert_eq!(changed.get("bitrate"), Some(&Value::Int(75)));
        }
    }
    a.says(r#"{"is":"sending","profile":"H.264 · 144p · 10 fps · 75 kbit/s"}"#);
    ana.call("only the active profile", |call| {
        call.obj("quality")
            .and_then(|quality| quality.str("sending"))
            == Some("H.264 · 144p · 10 fps · 75 kbit/s")
    })
    .await;
    ana.call("quality while live", |call| {
        call.flag("camera")
            && call.flag("mic")
            && call
                .obj("quality")
                .and_then(|quality| quality.get("height"))
                == Some(&Value::Int(144))
    })
    .await;
    b.says(&format!(
        r#"{{"is":"person","id":"{id_a}","way":"relay","talks":true,"camera":true}}"#
    ));
    bea.call("Ana's camera", |call| call.flag("hiddenCameras"))
        .await;
    bea.clicks(r#""action":"cameras""#);
    b.is_told("pictures").await;
    bea.clicks(r#""action":"close-camera","n":1"#);
    let told = b.is_told("close").await;
    assert_eq!(told.get("of"), Some(&Value::Int(1)));
    bea.view("Ana talks", |view| {
        let call = view.room().and_then(|room| room.call.as_ref());
        call.is_some_and(|call| call.people.iter().any(|who| who.talks))
    })
    .await;
    let status = bea.types("status --json").await.unwrap();
    let callers =
        r#""callers":[{"name":"Ana","way":"relay","talks":true,"camera":true,"volume":null}]"#;
    assert!(status[0].contains(callers), "{status:?}");

    // Whoever leaves the room leaves the call.
    bea.types("leave").await.unwrap();
    assert!(b.hears().await.is_none());
    let list = a.is_told("people").await;
    assert!(list.arr("list").unwrap().is_empty());
    let now = people(&relay.is_told("people").await);
    assert_eq!(now, format!(r#"{{"do":"people","list":["{id_a}"]}}"#));
    ana.types("call off").await.unwrap();
    assert!(a.hears().await.is_none());
    assert!(relay.hears().await.is_none());
    let mut refused = String::new();
    upgrade(&url)
        .await
        .read_to_string(&mut refused)
        .await
        .unwrap();
    assert!(refused.starts_with("HTTP/1.1 404"), "{refused}");
}

/// The relay for calls stays on the computer that opened the room, whoever the host is.
#[tokio::test]
async fn the_call_goes_on_with_another_host() {
    let (ana, mut anas) = person("Ana", "host").await;
    let join = format!("join {}", ana.invite().await);
    let (bea, mut beas) = person("Bea", &join).await;
    ana.is_with(2).await;
    bea.is_with(2).await;
    let mut a = joins(&ana, &mut anas, 'a').await;
    let mut relay = next(&mut anas, Part::Relay).await;
    assert!(relay.hears().await.unwrap().contains("token"));
    relay.says(r#"{"is":"relay","port":1}"#);
    let mut b = joins(&bea, &mut beas, 'b').await;
    b.knows("a", false).await;
    a.knows("b", false).await;

    ana.types("pass Bea").await.unwrap();
    bea.stremio.panel("the question", is_asked).await;
    bea.types("accept").await.unwrap();
    is_the_host(&bea, &ana, "Bea").await;
    let (carla, mut carlas) = person("Carla", &join).await;
    carla.is_with(3).await;
    let mut c = joins(&carla, &mut carlas, 'c').await;
    c.knows("ab", false).await;
    a.knows("bc", true).await;
    b.knows("ac", true).await;
    relay.knows("abc", true).await;
    assert!(anas.is_empty() && beas.is_empty(), "nothing starts again");

    // Bea has two things to say before she goes.
    bea.types("leave").await.unwrap();
    is_the_host(&ana, &carla, "Ana").await;
    a.knows("c", true).await;
    c.knows("a", true).await;
    relay.knows("ac", true).await;
}

#[tokio::test]
async fn the_film_does_not_care() {
    let (ana, mut anas) = person("Ana", "host").await;
    ana.is_with(1).await;
    ana.clicks(r#""action":"call","on":true"#);
    // The program that carries it ends by itself.
    drop(next(&mut anas, Part::Call).await);
    ana.terminal_says("The call stopped").await;
    ana.is_with(1).await;
    ana.call("it is over", |call| call.str("joined") == Some("no"))
        .await;
}

#[tokio::test]
async fn no_room_no_call() {
    let (ana, _anas) = person("Ana", "").await;
    for line in ["call on", "call off", "mic on", "camera show"] {
        assert_eq!(ana.types(line).await.unwrap_err(), "No room at the moment.");
    }
}

#[tokio::test]
async fn without_the_program_nothing_shows_that_there_are_calls() {
    let ana = Person::start_with("Ana", "host", |setup| {
        setup.options.call_program = Err("not there".to_owned());
    });
    let ana = ana.await;
    ana.is_with(1).await;
    ana.view("a room without calls", |view| {
        view.room().is_some_and(|room| room.call.is_none())
    })
    .await;
    let why = ana.types("call on").await.unwrap_err();
    assert!(
        why.contains("stremiowt-rs-call") && why.contains("not there"),
        "{why}"
    );
}
