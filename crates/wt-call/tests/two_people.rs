//! Two people in one call on this computer, with the host's relay between them: the program three times, spoken to as
//! `stremiowt-rs` does it. The sound and the picture are made up, so it needs no microphone, camera or loudspeaker.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const TOKEN: &str = "a word";
const PATIENCE: Duration = Duration::from_secs(60);

struct Program {
    who: &'static str,
    child: Child,
    input: Option<ChildStdin>,
    output: Receiver<String>,
}

impl Program {
    fn start(who: &'static str, part: &str) -> Self {
        Self::start_from(env!("CARGO_BIN_EXE_stremiowt-rs-call"), who, part)
    }

    fn start_from(program: &str, who: &'static str, part: &str) -> Self {
        let mut child = Command::new(program)
            .arg(part)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let (send, output) = channel();
        std::thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                let _ = send.send(line);
            }
        });
        Self {
            who,
            input: child.stdin.take(),
            child,
            output,
        }
    }

    fn tell(&mut self, what: Value) {
        writeln!(self.input.as_ref().unwrap(), "{what}").unwrap();
    }

    /// Reads on until it says something that is `like` this: with at least these fields.
    fn says(&self, like: Value) -> Value {
        self.until(&like, |_| {})
    }

    fn until(&self, like: &Value, mut check: impl FnMut(&Value)) -> Value {
        let end = Instant::now() + PATIENCE;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let Ok(line) = self.output.recv_timeout(left) else {
                panic!("{} never said {like}", self.who);
            };
            println!("{}: {line}", self.who);
            let said: Value = serde_json::from_str(&line).unwrap();
            check(&said);
            let mut fields = like.as_object().unwrap().iter();
            if fields.all(|(name, value)| said[name] == *value) {
                return said;
            }
        }
    }

    /// Closing its input is how `stremiowt-rs` ends it.
    fn ends(mut self) {
        drop(self.input.take());
        let end = Instant::now() + Duration::from_secs(10);
        while self.child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < end, "{} goes on", self.who);
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(self.child.wait().unwrap().success(), "{}", self.who);
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Call {
    relay: Program,
    ana: Program,
    bea: Program,
    ana_is: Value,
    bea_is: Value,
}

fn call() -> Call {
    call_from(env!("CARGO_BIN_EXE_stremiowt-rs-call"))
}

/// Ana has this program. Bea always has the one we test.
fn call_from(program: &str) -> Call {
    let mut relay = Program::start("relay", "relay");
    relay.tell(json!({"token": TOKEN}));
    let port = &relay.says(json!({"is": "relay"}))["port"];
    let url = format!("http://127.0.0.1:{port}");
    let [ana, bea] = ["Ana", "Bea"].map(|who| {
        let mut person = match who {
            "Ana" => Program::start_from(program, who, "call"),
            _ => Program::start(who, "call"),
        };
        person.tell(json!({
            "do": "join", "direct": false, "relay": {"url": url, "token": TOKEN},
            "title": "A call", "name": who, "sound": "test:tone", "picture": "test:bounce",
        }));
        let id = person.says(json!({"is": "ready"}))["id"].clone();
        (person, id)
    });
    let ((mut ana, ana_is), (mut bea, bea_is)) = (ana, bea);
    relay.tell(json!({"do": "people", "list": [ana_is, bea_is]}));
    ana.tell(json!({"do": "people", "list": [bea_is], "names": ["Bea"]}));
    bea.tell(json!({"do": "people", "list": [ana_is], "names": ["Ana"]}));
    ana.says(json!({"is": "person", "id": bea_is, "way": "relay"}));
    bea.says(json!({"is": "person", "id": ana_is, "way": "relay"}));
    Call {
        relay,
        ana,
        bea,
        ana_is,
        bea_is,
    }
}

impl Call {
    fn ends(self) {
        self.ana.ends();
        self.bea.ends();
        self.relay.ends();
    }
}

#[test]
#[ignore = "plays a tone if a speaker is available"]
fn they_hear_each_other() {
    let mut call = call();
    call.ana.tell(json!({"do": "mic", "on": true}));
    call.ana.says(json!({"is": "mic", "on": true}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "talks": true}));
    call.bea.tell(json!({"do": "mic", "on": true}));
    call.ana
        .says(json!({"is": "person", "id": call.bea_is, "talks": true}));
    call.ana.tell(json!({"do": "mic", "on": false}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "talks": false}));
    call.ends();
}

/// GitHub's Windows machines have no hardware H.264 encoder, and our download for Linux has none at all.
#[test]
#[ignore = "needs a machine without an encoder"]
fn without_an_encoder_voice_still_works() {
    let mut call = call();
    call.ana.tell(json!({"do": "camera", "on": true}));
    let mut shown = false;
    let mut started = false;
    let off = call
        .ana
        .until(&json!({"is": "camera", "on": false}), |event| {
            if event["is"] == "pictures" {
                shown = event["shown"] == true;
            } else if event["is"] == "camera" && event["on"] == true {
                assert!(shown, "camera started before its window opened");
                started = true;
            }
        });
    call.ana.tell(json!({"do": "mic", "on": true}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "talks": true}));
    call.ends();
    assert!(started, "did not get past the preview: {off}");
    assert_eq!(off["error"], "no-encoder", "{off}");
}

/// Ana's program is another build, which has an encoder.
#[test]
#[ignore = "needs STREMIOWT_CALL_WITH_PICTURES, a build with an encoder, and a program without a decoder"]
fn without_a_decoder_voice_still_works() {
    let mut call = call_from(&std::env::var("STREMIOWT_CALL_WITH_PICTURES").unwrap());
    call.ana.tell(json!({"do": "camera", "on": true}));
    call.ana.says(json!({"is": "camera", "on": true}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": true}));
    // Nobody asked to see it yet, so nothing is wrong yet.
    call.bea.tell(json!({"do": "pictures"}));
    let sorry = call
        .bea
        .says(json!({"is": "pictures", "error": "no-decoder"}));
    assert_eq!(sorry["shown"], false, "{sorry}");
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": false}));
    call.ana.tell(json!({"do": "mic", "on": true}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "talks": true}));
    call.bea.tell(json!({"do": "mic", "on": true}));
    call.ana
        .says(json!({"is": "person", "id": call.bea_is, "talks": true}));
    call.ends();
}

/// Only where a window can open: two of them do. It does not look at the pictures that arrive.
#[test]
#[ignore = "needs a video encoder and opens two windows"]
fn both_cameras_start() {
    let mut call = call();
    call.ana.tell(json!({"do": "camera", "on": true}));
    call.ana.says(json!({"is": "pictures", "shown": true}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": true}));
    call.bea.tell(json!({"do": "camera", "on": true}));
    call.bea.says(json!({"is": "pictures", "shown": true}));
    call.ana
        .says(json!({"is": "person", "id": call.bea_is, "camera": true}));
    call.ana
        .tell(json!({"do":"quality", "upload":64, "download":256, "height":180, "receive":true}));
    call.ana
        .says(json!({"is":"camera", "on":false, "error":"budget"}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": false}));
    call.ana
        .tell(json!({"do":"quality", "upload":256, "download":256, "height":180, "receive":true}));
    call.ana.tell(json!({"do":"mic", "on":true}));
    call.bea
        .says(json!({"is":"person", "id":call.ana_is, "talks":true, "camera":false}));
    call.ends();
}
