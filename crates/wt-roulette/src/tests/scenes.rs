//! Whole evenings on one machine, played by the original in `golden/played` and here over the same script and the same
//! random numbers. What is posted, shown, asked, opened and written must be the same, in the same order.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::time::Instant;
use wt_i18n::Texts;
use wt_ports::{PageError, RoomPort, RoulettePort};
use wt_protocol::{Msg, Value, json};

use super::{FakeCatalogue, Known, golden};
use crate::{Roulette, RouletteConfig, history};

struct Stage {
    began: Instant,
    set: Mutex<Set>,
    said: Mutex<Vec<(u128, String)>>,
}

struct Set {
    host: bool,
    me: String,
    members: Vec<String>,
    history: Value,
    /// What `$winner` and `$some` stand for in a script: the last film drawn, every third film of the last check.
    winner: String,
    some: String,
}

impl Stage {
    fn say(&self, kind: &str, what: &str) {
        let line = (
            self.began.elapsed().as_millis(),
            format!("{kind}\t{}", what.replace("\r\n", "\n")),
        );
        self.said.lock().unwrap().push(line);
    }
}

#[async_trait::async_trait]
impl RoomPort for Stage {
    fn is_host(&self) -> bool {
        self.set.lock().unwrap().host
    }
    fn is_home(&self) -> bool {
        self.is_host()
    }
    fn my_name(&self) -> String {
        self.set.lock().unwrap().me.clone()
    }
    fn members(&self) -> Vec<String> {
        self.set.lock().unwrap().members.clone()
    }
    fn host(&self) -> Option<String> {
        None
    }
    fn post(&self, msg: Msg) {
        self.say("post", &json::write_msg(&msg).unwrap());
        let mut set = self.set.lock().unwrap();
        match msg.kind() {
            Some("roulette-spin") => {
                let winner = msg.get("winner").unwrap().to_i32().unwrap() as usize;
                let film = msg.arr("items").unwrap()[winner].as_obj().unwrap();
                set.winner = film.str("id").unwrap().to_owned();
            }
            Some("roulette-check") => {
                let ids = msg.arr("ids").unwrap().iter().step_by(3).cloned();
                set.some = json::write(&Value::Arr(ids.collect())).unwrap();
            }
            _ => {}
        }
    }
    fn to_page(&self, msg: Msg) {
        self.say("page", &json::write_msg(&msg).unwrap());
    }
    async fn eval(&self, script: &str) -> Result<Value, PageError> {
        assert_eq!(script, history::SCRIPT);
        self.say("eval", "history");
        match self.set.lock().unwrap().history.clone() {
            Value::Str(s) if s == "detached" => Err(PageError::Detached),
            Value::Str(_) => Err(PageError::Timeout),
            history => Ok(history),
        }
    }
}

async fn play(name: &str) -> Vec<(u128, String)> {
    let script = golden(&format!("scenes/{name}.tsv"));
    let steps: Vec<(u64, &str, &str)> = script
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut parts = l.splitn(3, '\t');
            let at = parts.next().unwrap().parse().unwrap();
            (at, parts.next().unwrap(), parts.next().unwrap_or(""))
        })
        .collect();
    let seed = steps.iter().find(|s| s.1 == "seed").unwrap().2;
    let lang = steps.iter().find(|s| s.1 == "lang").unwrap().2;

    let catalogue = FakeCatalogue::start().await;
    let dir = tempfile::tempdir().unwrap();
    let stage = Arc::new(Stage {
        began: Instant::now(),
        set: Mutex::new(Set {
            host: false,
            me: "Ana".to_owned(),
            members: Vec::new(),
            history: Value::Arr(Vec::new()),
            winner: String::new(),
            some: "[]".to_owned(),
        }),
        said: Mutex::default(),
    });
    let opened = stage.clone();
    let config = RouletteConfig {
        data_dir: dir.path().to_owned(),
        catalog: catalogue.url.clone(),
        texts: Texts::new(lang),
        open_url: Arc::new(move |url| opened.say("url", url)),
    };
    let rng = Known(seed.parse().unwrap());
    let roulette = Roulette::with_rng(config, stage.clone(), Box::new(rng));

    for (at, step, argument) in steps {
        tokio::time::sleep_until(stage.began + Duration::from_millis(at)).await;
        let argument = {
            let set = stage.set.lock().unwrap();
            argument
                .replace("$winner", &set.winner)
                .replace("$some", &set.some)
        };
        let value = || json::parse(&argument).unwrap();
        let message = || {
            let msg = json::parse_msg(&argument).unwrap().unwrap();
            (msg.kind().unwrap().to_owned(), msg)
        };
        match step {
            "seed" | "lang" => {}
            "me" => stage.set.lock().unwrap().me = argument,
            "host" => stage.set.lock().unwrap().host = true,
            "members" => {
                let Value::Arr(members) = value() else {
                    panic!("{argument}")
                };
                stage.set.lock().unwrap().members = crate::catalog::strings(&members);
            }
            "history" => stage.set.lock().unwrap().history = value(),
            "answer" => catalogue.answer_first(&argument),
            "file" => {
                let (file, content) = argument.split_once('\t').unwrap();
                std::fs::write(dir.path().join(file), content).unwrap();
            }
            "watched" => roulette.on_watched(&argument),
            "page" => {
                let (kind, msg) = message();
                roulette.on_page(&kind, msg);
            }
            "room" => {
                let (kind, msg) = message();
                roulette.on_room(&kind, msg);
            }
            "end" => {
                let files = std::fs::read_dir(dir.path()).unwrap();
                let mut files: Vec<_> = files.map(|f| f.unwrap().path()).collect();
                files.sort();
                for file in files {
                    let name = file.file_name().unwrap().to_str().unwrap().to_owned();
                    let content = std::fs::read_to_string(file).unwrap();
                    stage.say("file", &format!("{name}\t{content}"));
                }
                let mut asked = catalogue.asked.lock().unwrap().clone();
                asked.sort();
                asked.iter().for_each(|path| stage.say("get", path));
                break;
            }
            _ => panic!("unknown step {step}"),
        }
    }
    std::mem::take(&mut *stage.said.lock().unwrap())
}

/// `genres.json` is in the order in which the answers came, which changes from one time to the next.
fn comparable(line: &str) -> String {
    match line.strip_prefix("file\tgenres.json\t") {
        Some(content) => {
            let known = json::parse_msg(content).unwrap().unwrap();
            let known: BTreeMap<&str, &Value> = known.iter().collect();
            format!("genres.json {known:?}")
        }
        None => line.to_owned(),
    }
}

async fn same_as_the_original(name: &str) {
    let ours = play(name).await;
    let played = golden(&format!("played/{name}.tsv"));
    let theirs: Vec<(u128, &str)> = played
        .lines()
        .map(|l| {
            let (at, line) = l.split_once('\t').unwrap();
            (at.parse().unwrap(), line)
        })
        .collect();
    for (i, (at, line)) in ours.iter().enumerate() {
        let Some((their_at, theirs)) = theirs.get(i) else {
            panic!("{name}, line {}: only ours, at {at}: {line}", i + 1);
        };
        assert!(
            comparable(line) == comparable(theirs),
            "{name}, line {}\n  original at {their_at}: {theirs}\n  ours at {at}: {line}",
            i + 1
        );
        // The original ran in real time, so it is late. But who has answered is only looked at every 200 ms, and what
        // its lookups took moves that: it can also be up to one look earlier.
        assert!(
            *at <= their_at + 250 && *their_at <= at + 1000,
            "{name}, line {}: the original at {their_at}, ours at {at}: {line}",
            i + 1
        );
    }
    assert!(
        ours.len() == theirs.len(),
        "{name}: only the original says {:?}",
        theirs[ours.len()]
    );
}

macro_rules! scenes {
    ($($test:ident $name:literal)*) => {
        $(#[tokio::test(start_paused = true)]
        async fn $test() {
            same_as_the_original($name).await;
        })*

        #[test]
        fn all_scenes_are_played() {
            let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/scenes");
            let mut there: Vec<String> = std::fs::read_dir(dir)
                .unwrap()
                .map(|f| f.unwrap().path().file_stem().unwrap().to_str().unwrap().to_owned())
                .collect();
            there.sort();
            let mut played = vec![$($name),*];
            played.sort();
            assert_eq!(there, played);
        }
    };
}

scenes! {
    classic "classic"
    silent "silent"
    battle "battle"
    modes "modes"
    modes_nobody "modes-nobody"
    fallback "fallback"
    list "list"
    list_full "list-full"
    list_odd "list-odd"
    guest "guest"
    down "down"
    detached "detached"
    page_stuck "page-stuck"
    guest_stuck "guest-stuck"
    round_zero "round-zero"
    slow "slow"
    leaving "leaving"
    crowd "crowd"
    plenty "plenty"
}
