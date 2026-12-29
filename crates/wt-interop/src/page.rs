//! One person's Stremio: the [`Script`] on the real clock, with everything it heard and said on record.
//!
//! It has three fronts: [`crate::devtools`] for the original, [`crate::direct`] for our session and [`crate::native`] for our whole
//! program.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::watch;
use tokio::task::JoinHandle;
use wt_protocol::{Msg, Value};

use crate::log::{Book, Log, Outcome};
use crate::script::{Answer, Script, Shell, message_in};

/// The date in a room with made-up time, like the session's.
pub static MADE_UP_DATE: OnceLock<fn() -> i64> = OnceLock::new();

pub fn unix_ms() -> i64 {
    if let Some(date) = MADE_UP_DATE.get() {
        return date();
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_millis() as i64)
}

/// Where the script's messages go while someone is linked to the page.
pub type Sink = Box<dyn Fn(&str) + Send>;

/// Whether Stremio runs, and how often every link to it was cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presence {
    pub open: bool,
    pub cuts: u32,
}

pub struct FakePage {
    state: Arc<State>,
    clock: JoinHandle<()>,
}

struct State {
    script: Mutex<Script>,
    on_new_document: Mutex<Option<String>>,
    sink: Mutex<Option<Sink>>,
    presence: watch::Sender<Presence>,
    /// Messages for the page.
    heard: Log,
    /// Messages from the page.
    said: Log,
}

impl State {
    fn with<T>(&self, act: impl FnOnce(&mut Script, i64) -> T) -> T {
        // Held until everything is handed over, so that two threads cannot swap messages.
        let mut script = self.script.lock().unwrap();
        let result = act(&mut script, unix_ms());
        for text in script.take_said() {
            self.said.add(&text);
            if let Some(sink) = self.sink.lock().unwrap().as_ref() {
                sink(&text);
            }
        }
        result
    }
}

impl Drop for FakePage {
    fn drop(&mut self) {
        self.clock.abort();
    }
}

impl FakePage {
    pub fn new(book: &Arc<Book>, who: &str, shell: Shell) -> Arc<Self> {
        let state = Arc::new(State {
            script: Mutex::new(Script::new(shell, unix_ms())),
            on_new_document: Mutex::default(),
            sink: Mutex::default(),
            presence: watch::Sender::new(Presence {
                open: true,
                cuts: 0,
            }),
            heard: Log::new(book, format!("{who} page  <-")),
            said: Log::new(book, format!("{who} page  ->")),
        });
        let clock = tokio::spawn({
            let state = state.clone();
            async move {
                loop {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    state.with(|script, now| script.run(now));
                }
            }
        });
        Arc::new(Self { state, clock })
    }

    // For the scenarios.

    pub fn heard(&self) -> &Log {
        &self.state.heard
    }

    pub fn said(&self) -> &Log {
        &self.state.said
    }

    /// Looks at the script, or changes how its made-up Stremio behaves.
    pub fn script<T>(&self, act: impl FnOnce(&mut Script) -> T) -> T {
        self.state.with(|script, now| {
            script.run(now);
            act(script)
        })
    }

    pub fn go(&self, hash: &str) {
        self.state.with(|script, now| script.go(now, hash));
    }

    pub fn pause(&self) {
        self.state.with(|script, now| script.pause(now, true));
    }

    pub fn play(&self) {
        self.state.with(|script, now| script.pause(now, false));
    }

    pub fn seek(&self, to: f64) {
        self.state.with(|script, now| script.seek(now, to));
    }

    pub fn stall(&self, stalled: bool) {
        self.state.with(|script, now| script.stall(now, stalled));
    }

    pub fn drift(&self, ms: f64) {
        self.state.with(|script, now| script.drift(now, ms));
    }

    pub fn ahead(&self, ms: f64) {
        self.state.with(|script, now| script.ahead(now, ms));
    }

    /// A button of the script's own, such as the chat's or the roulette's.
    pub fn send(&self, msg: Msg) {
        self.state.with(|script, now| script.send(now, msg));
    }

    pub fn chat(&self, text: &str) {
        self.send(Msg::typed("chat").with("text", text));
    }

    /// Waits until the page is as described.
    pub async fn is(&self, what: &str, test: impl Fn(&Script) -> bool) -> Outcome {
        for _ in 0..400 {
            if self.script(|s| test(s)) {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let (at, paused, time) =
            self.script(|s| (s.location().to_owned(), s.paused(), s.time().round()));
        Err(format!(
            "the page never was {what}: it is on {at}, paused: {paused}, at {time} ms"
        ))
    }

    /// The user closes Stremio.
    pub fn close(&self) {
        self.state.sink.lock().unwrap().take();
        self.state.presence.send_modify(|p| {
            p.open = false;
            p.cuts += 1;
        });
    }

    /// The user starts Stremio again: a new page, on its home screen.
    pub fn reopen(&self) {
        self.state.with(|script, now| {
            script.go(now, "#/");
            script.reload(now, None);
        });
        self.state.on_new_document.lock().unwrap().take();
        self.state.presence.send_modify(|p| p.open = true);
    }

    /// The link to the page breaks, Stremio stays.
    pub fn cut_link(&self) {
        self.state.sink.lock().unwrap().take();
        self.state.presence.send_modify(|p| p.cuts += 1);
    }

    // For the fronts.

    pub fn presence(&self) -> watch::Receiver<Presence> {
        self.state.presence.subscribe()
    }

    /// From now on, what the script sends goes here.
    pub fn link(&self, sink: Sink) {
        *self.state.sink.lock().unwrap() = Some(sink);
    }

    pub fn eval(&self, js: &str) -> Answer {
        self.state.with(|script, now| {
            if let Some(msg) = message_in(js) {
                // `timed` is only between our program and our own script. What is on record is compared with what the original
                // says to its page.
                self.state.heard.add(&msg.replace(r#","timed":true"#, ""));
            }
            script.eval(now, js)
        })
    }

    pub fn evaluate_on_new_document(&self, source: &str) {
        *self.state.on_new_document.lock().unwrap() = Some(source.to_owned());
    }

    pub fn reload(&self) {
        let source = self.state.on_new_document.lock().unwrap().clone();
        self.state
            .with(|script, now| script.reload(now, source.as_deref()));
    }

    /// `Runtime.evaluate`'s `result`.
    pub fn remote_object(&self, js: &str) -> String {
        match self.eval(js) {
            Answer::Undefined => r#"{"type":"undefined"}"#.to_owned(),
            Answer::Value(json) => format!(r#"{{"type":"object","value":{json}}}"#),
        }
    }
}

impl From<Answer> for Value {
    fn from(answer: Answer) -> Self {
        match answer {
            Answer::Undefined => Value::Null,
            Answer::Value(text) => wt_protocol::json::parse(&text).unwrap_or(Value::Null),
        }
    }
}
