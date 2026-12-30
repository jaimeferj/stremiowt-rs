//! Two people in one call on this computer, with the host's relay between them: the program three times, spoken to as
//! `stremiowt-rs` does it. The sound and the picture are made up, so it needs no microphone, camera or loudspeaker.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const TOKEN: &str = "a word";
const PATIENCE: Duration = Duration::from_secs(60);

struct Program {
    who: &'static str,
    child: Child,
    input: Input,
    output: Receiver<Value>,
    /// Whether they can see the pictures: Stremio is not minimized.
    looks: Arc<AtomicBool>,
}

type Input = Arc<Mutex<Option<ChildStdin>>>;

fn write(input: &Input, what: &Value) {
    if let Some(input) = input.lock().unwrap().as_mut() {
        let _ = writeln!(input, "{what}");
    }
}

impl Program {
    fn start(who: &'static str, part: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_stremiowt-rs-call"))
            .arg(part)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let (send, output) = channel();
        let input = Arc::new(Mutex::new(child.stdin.take()));
        let looks = Arc::new(AtomicBool::new(true));
        let (answers, seen) = (input.clone(), looks.clone());
        std::thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                let said: Value = serde_json::from_str(&line).unwrap();
                if said["is"] == "picture" {
                    let width = if seen.load(Ordering::Relaxed) { 426 } else { 0 };
                    let drawn = json!({"do": "drawn", "id": said["id"], "width": width});
                    write(&answers, &drawn);
                }
                let _ = send.send(said);
            }
        });
        Self {
            who,
            child,
            input,
            output,
            looks,
        }
    }

    fn tell(&self, what: Value) {
        write(&self.input, &what);
    }

    /// Reads on until it says something that is `like` this: with at least these fields.
    fn says(&self, like: Value) -> Value {
        self.until(&like, |_| {})
    }

    fn until(&self, like: &Value, mut check: impl FnMut(&Value)) -> Value {
        let end = Instant::now() + PATIENCE;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let Ok(said) = self.output.recv_timeout(left) else {
                panic!("{} never said {like}", self.who);
            };
            if said["is"] != "picture" {
                println!("{}: {said}", self.who);
            }
            check(&said);
            let mut fields = like.as_object().unwrap().iter();
            if fields.all(|(name, value)| said[name] == *value) {
                return said;
            }
        }
    }

    /// Closing its input is how `stremiowt-rs` ends it.
    fn ends(mut self) {
        drop(self.input.lock().unwrap().take());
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

/// Cisco's file, on Linux. Windows has a codec of its own.
fn codec() -> Option<String> {
    std::env::var("STREMIOWT_CODEC").ok()
}

/// With the codec that Ana has, and Bea's.
fn call(anas: Option<String>, beas: Option<String>) -> Call {
    let relay = Program::start("relay", "relay");
    relay.tell(json!({"token": TOKEN}));
    let port = &relay.says(json!({"is": "relay"}))["port"];
    let url = format!("http://127.0.0.1:{port}");
    let [ana, bea] = [("Ana", anas), ("Bea", beas)].map(|(who, codec)| {
        let person = Program::start(who, "call");
        person.tell(json!({
            "do": "join", "direct": false, "relay": {"url": url, "token": TOKEN},
            "name": who, "preview": true, "sound": "test:tone", "picture": "test:bounce",
            "codec": codec,
        }));
        let id = person.says(json!({"is": "ready"}))["id"].clone();
        (person, id)
    });
    let ((ana, ana_is), (bea, bea_is)) = (ana, bea);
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
    let call = call(None, None);
    call.ana.tell(json!({"do": "mic", "on": true}));
    call.ana.says(json!({"is": "mic", "on": true}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "talks": true}));
    call.bea.tell(json!({"do": "mic", "on": true}));
    call.ana
        .says(json!({"is": "person", "id": call.bea_is, "talks": true}));
    // Bea does not want to hear Ana, and still sees when they talk.
    call.bea
        .tell(json!({"do": "people", "list": [call.ana_is], "names": ["Ana"], "volumes": [0]}));
    for on in [false, true, false] {
        call.ana.tell(json!({"do": "mic", "on": on}));
        call.bea
            .says(json!({"is": "person", "id": call.ana_is, "talks": on}));
    }
    call.ends();
}

/// What Ana's panel shows of a call with two cameras.
#[test]
#[ignore = "needs a video encoder and a decoder: on Linux, Cisco's codec in STREMIOWT_CODEC"]
fn the_numbers_of_a_call() {
    let call = call(codec(), codec());
    for person in [&call.ana, &call.bea] {
        person.tell(json!({"do": "camera", "on": true}));
    }
    for person in [&call.ana, &call.bea] {
        person.says(json!({"is": "picture", "of": 1}));
    }
    // It takes a while until there is an average of each.
    let measured = (0..40).find_map(|_| {
        std::thread::sleep(Duration::from_millis(250));
        call.ana.tell(json!({"do": "numbers"}));
        let said = call.ana.says(json!({"is": "numbers"}));
        let is_all = said["up"].is_u64()
            && said["down"].is_u64()
            && said["camera"][0]["kbps"].is_u64()
            && said["people"][0]["picture"].is_object();
        is_all.then_some(said)
    });
    let measured = measured.expect("not all of it was measured");
    let bea = &measured["people"][0];
    assert_eq!(bea["id"], call.bea_is);
    // There is only one other person.
    assert_eq!(bea["down"], measured["down"]);
    assert!(bea["rtt"].is_u64(), "{measured}");
    for picture in [&measured["camera"][0], &bea["picture"]] {
        for what in ["width", "height", "fps"] {
            assert!(picture[what].as_u64().unwrap() > 0, "{measured}");
        }
    }
    let [up, video] =
        [&measured["up"], &measured["camera"][0]["kbps"]].map(|n| n.as_u64().unwrap());
    assert!(up > 0 && video > 0, "{measured}");
    call.ends();
}

/// GitHub's Windows machines have no hardware H.264 encoder. On Linux, Ana's file is not Cisco's.
#[test]
#[ignore = "needs a machine without an encoder"]
fn without_an_encoder_voice_still_works() {
    let call = call(Some(file!().into()), None);
    call.ana.tell(json!({"do": "camera", "on": true}));
    let mut shown = false;
    let mut started = false;
    let off = call
        .ana
        .until(&json!({"is": "camera", "on": false}), |event| {
            if event["is"] == "picture" {
                shown |= event["jpeg"].is_string();
            } else if event["is"] == "camera" && event["on"] == true {
                assert!(shown, "camera started before its picture was shown");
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

/// Bea has not downloaded the codec. Then they do.
#[test]
#[ignore = "needs Linux, and Cisco's codec in STREMIOWT_CODEC"]
fn without_a_decoder_voice_still_works() {
    let beas = concat!(env!("CARGO_TARGET_TMPDIR"), "/beas-codec.so");
    let _ = std::fs::remove_file(beas);
    let call = call(codec(), Some(beas.into()));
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
    // They say no to the download, and ask to see Ana again.
    call.bea.tell(json!({"do": "codec"}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": true}));
    call.bea.tell(json!({"do": "pictures"}));
    call.bea
        .says(json!({"is": "pictures", "error": "no-decoder"}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": false}));
    call.ana.tell(json!({"do": "mic", "on": true}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "talks": true}));
    call.bea.tell(json!({"do": "mic", "on": true}));
    call.ana
        .says(json!({"is": "person", "id": call.bea_is, "talks": true}));
    std::fs::copy(codec().unwrap(), beas).unwrap();
    call.bea.tell(json!({"do": "codec"}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": true}));
    call.bea.tell(json!({"do": "pictures"}));
    call.bea.says(json!({"is": "pictures", "shown": true}));
    call.ana.tell(json!({"do": "mic", "on": false}));
    let quiet = json!({"is": "person", "id": call.ana_is, "talks": false});
    call.bea.until(&quiet, |said| {
        assert_ne!(said["error"], "no-decoder");
    });
    call.ends();
    // GitHub keeps what is in this folder for the next run, and Cisco's file must not be in it.
    std::fs::remove_file(beas).unwrap();
}

/// The servers that say what we look like from outside may not answer. Our own picture has nothing to do with them.
#[test]
fn our_own_picture_waits_for_no_server() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    let ana = Program::start("Ana", "call");
    ana.tell(json!({
        "do": "join", "direct": true,
        "finders": [{"url": format!("http://127.0.0.1:{port}"), "udp_port": port}],
        "name": "Ana", "preview": true, "sound": "test:tone", "picture": "test:bounce",
    }));
    ana.says(json!({"is": "ready"}));
    let asked = Instant::now();
    ana.tell(json!({"do": "camera", "on": true}));
    ana.says(json!({"is": "pictures", "shown": true}));
    let took = asked.elapsed();
    assert!(took < Duration::from_millis(4500), "{took:?}");
    ana.ends();
}

#[test]
#[ignore = "needs a video encoder and a decoder: on Linux, Cisco's codec in STREMIOWT_CODEC"]
fn both_cameras_start() {
    let call = call(codec(), codec());
    // Stremio shows nothing, so her camera does not even open.
    call.ana.looks.store(false, Ordering::Relaxed);
    call.ana.tell(json!({"do": "camera", "on": true}));
    let off = call.ana.until(&json!({"is": "camera"}), |event| {
        assert!(event["jpeg"].is_null(), "it filmed");
    });
    let why = json!({"is": "camera", "on": false, "error": "unseen"});
    assert_eq!(off, why);
    call.ana.looks.store(true, Ordering::Relaxed);

    call.ana.tell(json!({"do": "camera", "on": true}));
    call.ana.says(json!({"is": "pictures", "shown": true}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": true}));
    call.bea.tell(json!({"do": "camera", "on": true}));
    call.ana
        .says(json!({"is": "person", "id": call.bea_is, "camera": true}));
    for (person, other) in [(&call.ana, "Bea"), (&call.bea, "Ana")] {
        let theirs = person.says(json!({"is": "picture", "of": 1}));
        assert_eq!(theirs["name"], other);
        // How a JPEG begins.
        assert!(theirs["jpeg"].as_str().unwrap().starts_with("/9j/"));
    }
    // Nobody could see that she films.
    call.ana.looks.store(false, Ordering::Relaxed);
    call.ana.says(json!({"is": "camera", "paused": true}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": false}));
    call.ana.looks.store(true, Ordering::Relaxed);
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": true}));
    call.ana.tell(json!({"do": "camera", "on": false}));
    call.ana.says(json!({"is": "no-picture", "of": 0}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": false}));
    call.ana.tell(json!({"do": "camera", "on": true}));
    call.bea
        .says(json!({"is": "person", "id": call.ana_is, "camera": true}));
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
