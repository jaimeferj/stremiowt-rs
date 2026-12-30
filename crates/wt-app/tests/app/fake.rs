//! Stremio, the desktop and a web server, as the tests need them.

use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::timeout;
use wt_app::{Answer, Desktop, Problem, Stremio};
use wt_ports::{Page, PageError, PageEvent};
use wt_protocol::{Msg, Value, json};

/// Waits until it is so, and gives what it then is.
pub async fn until<T: Clone>(
    what: &str,
    seen: &mut watch::Receiver<T>,
    is_so: impl FnMut(&T) -> bool,
) -> T {
    match timeout(Duration::from_secs(20), seen.wait_for(is_so)).await {
        Ok(Ok(now)) => now.clone(),
        Ok(Err(_)) => panic!("over before this came: {what}"),
        Err(_) => panic!("never came: {what}"),
    }
}

// ---- Stremio ----

#[derive(Clone, Default)]
pub struct Now {
    pub open: bool,
    /// Our script is in its page.
    pub attached: bool,
    /// Loads the page as soon as it is started or told to load it again. Otherwise the test calls `attach`.
    pub by_itself: bool,
    pub released: bool,
    pub starts: usize,
    pub reloads: usize,
    /// It takes its time to start, until this is false.
    pub slow: bool,
    /// It does not let go of its page, until this is false.
    pub stuck: bool,
    /// Ours from last time is still open.
    pub old: bool,
    /// Nobody can tell whether it is.
    pub unclear: bool,
    /// Somebody's own is open too.
    pub another: bool,
    /// Why it does not start.
    pub problem: Option<Problem>,
    /// How often the panel opened by itself.
    pub panel_opened: usize,
    // From here on, what this page was told. The next one starts empty.
    pub panel: Option<Msg>,
    pub told: Vec<Msg>,
}

impl Now {
    pub fn was_told(&self, kind: &str, key: &str, value: &str) -> bool {
        self.told
            .iter()
            .any(|msg| msg.kind() == Some(kind) && msg.str(key).is_some_and(|v| v.contains(value)))
    }
}

#[derive(Clone)]
pub struct FakeStremio {
    now: Arc<watch::Sender<Now>>,
    events: mpsc::UnboundedSender<PageEvent>,
}

impl FakeStremio {
    pub fn new() -> (Self, mpsc::UnboundedReceiver<PageEvent>) {
        let (events, received) = mpsc::unbounded_channel();
        let now = Now {
            by_itself: true,
            ..Now::default()
        };
        let now = Arc::new(watch::channel(now).0);
        (FakeStremio { now, events }, received)
    }

    pub fn now(&self) -> Now {
        self.now.borrow().clone()
    }

    pub fn change(&self, change: impl FnOnce(&mut Now)) {
        self.now.send_modify(change);
    }

    pub async fn until(&self, what: &str, is_so: impl FnMut(&Now) -> bool) -> Now {
        until(what, &mut self.now.subscribe(), is_so).await
    }

    /// The panel, once it is as it should be.
    pub async fn panel(&self, what: &str, is_so: impl Fn(&Msg) -> bool) -> Msg {
        let now = self
            .until(what, |now| now.panel.as_ref().is_some_and(&is_so))
            .await;
        now.panel.unwrap()
    }

    fn emit(&self, event: PageEvent) {
        let _ = self.events.send(event);
    }

    pub fn attach(&self) {
        self.change(|now| {
            now.attached = true;
            now.panel = None;
            now.told.clear();
        });
        self.emit(PageEvent::Attached);
    }

    fn detach(&self, closed: bool) {
        self.change(|now| {
            now.attached = false;
            now.open &= !closed;
            now.panel = None;
        });
        self.emit(PageEvent::Detached { closed });
    }

    /// The person closes it.
    pub fn close(&self) {
        // The real one often says it like this.
        self.detach(false);
        self.detach(true);
    }

    /// The person loads the page again, or it does so itself.
    pub fn load_again(&self) {
        self.detach(false);
        if self.now().by_itself {
            self.attach();
        }
    }

    /// Something from the script in the page.
    pub fn says(&self, msg: &str) {
        let msg = json::parse_msg(msg).unwrap().unwrap();
        self.emit(PageEvent::Message(msg));
    }
}

#[async_trait]
impl Stremio for FakeStremio {
    fn page(&self) -> Arc<dyn Page> {
        Arc::new(self.clone())
    }

    async fn ours_is_open(&self) -> io::Result<bool> {
        let now = self.now();
        match now.unclear {
            true => Err(io::Error::other("no /proc")),
            false => Ok(now.old),
        }
    }

    async fn another_is_open(&self) -> bool {
        self.now().another
    }

    async fn start(&self) -> Result<(), Problem> {
        self.until("no more waiting", |now| !now.slow).await;
        if let Some(problem) = self.now().problem {
            return Err(problem);
        }
        assert!(!self.now().open, "started while it was open");
        self.change(|now| {
            now.open = true;
            now.starts += 1;
        });
        if self.now().by_itself {
            self.attach();
        }
        Ok(())
    }

    fn reload(&self) {
        self.change(|now| now.reloads += 1);
        if self.now().attached {
            self.load_again();
        }
    }

    async fn release(&self) {
        self.until("let go", |now| !now.stuck).await;
        self.change(|now| {
            now.released = true;
            now.attached = false;
        });
    }
}

#[async_trait]
impl Page for FakeStremio {
    async fn eval(&self, js: &str) -> Result<Value, PageError> {
        // The answer takes a trip.
        tokio::task::yield_now().await;
        if !self.now().attached {
            return Err(PageError::Detached);
        }
        let argument = |start: &str| {
            let argument = js.strip_prefix(start)?.strip_suffix(")")?;
            json::parse_msg(argument).unwrap()
        };
        if let Some(panel) = argument("window.__wt.panel(") {
            self.change(|now| {
                now.panel_opened += usize::from(panel.flag("open"));
                now.panel = Some(panel);
            });
            return Ok(Value::Null);
        }
        if let Some(msg) = argument("window.__wt && window.__wt.onNode(") {
            self.change(|now| now.told.push(msg));
            return Ok(Value::Null);
        }
        let ping = "window.__wt && window.__wt.ping ? window.__wt.ping.show(";
        if let Some(ping) = js
            .strip_prefix(ping)
            .and_then(|js| js.strip_suffix(") : 0"))
        {
            let ping = json::parse_msg(ping).unwrap().unwrap();
            self.change(|now| now.told.push(ping.with("type", "ping")));
            return Ok(Value::Null);
        }
        match js {
            // Nothing is playing.
            "window.__wt && window.__wt.state()" => Ok(Value::Null),
            "window.__wt ? String(window.__wt.shell) : null" => Ok("5".into()),
            "window.__wt && window.__wt.duration ? window.__wt.duration() : 0" => {
                Ok(Value::Double(0.0))
            }
            // The pictures of a call: how wide each is shown.
            _ if js.starts_with("window.__wt && window.__wt.cameras ?") => Ok(Value::Int(426)),
            _ => panic!("the page has no such thing: {js}"),
        }
    }
}

// ---- The desktop ----

#[derive(Clone, Default)]
pub struct Shown {
    pub notifications: Vec<String>,
    /// The one that is waiting for an answer, and its buttons.
    pub question: Option<(String, Vec<String>)>,
    pub copied: Vec<String>,
}

pub struct FakeDesktop {
    shown: watch::Sender<Shown>,
    reply: Mutex<Option<oneshot::Sender<Answer>>>,
    pub has_notifications: bool,
    pub has_clipboard: bool,
}

impl FakeDesktop {
    pub fn new() -> Self {
        FakeDesktop {
            shown: watch::channel(Shown::default()).0,
            reply: Mutex::default(),
            has_notifications: true,
            has_clipboard: true,
        }
    }

    pub fn shown(&self) -> Shown {
        self.shown.borrow().clone()
    }

    pub async fn until(&self, what: &str, is_so: impl FnMut(&Shown) -> bool) -> Shown {
        until(what, &mut self.shown.subscribe(), is_so).await
    }

    pub async fn answer(&self, answer: Answer) {
        self.until("a question", |shown| shown.question.is_some())
            .await;
        let _ = self.reply.lock().unwrap().take().unwrap().send(answer);
    }
}

/// Takes the question away when nobody waits for its answer any more.
struct Question<'a>(&'a FakeDesktop);

impl Drop for Question<'_> {
    fn drop(&mut self) {
        self.0.shown.send_modify(|shown| shown.question = None);
    }
}

#[async_trait]
impl Desktop for FakeDesktop {
    async fn notify(&self, text: &str) {
        self.shown
            .send_modify(|shown| shown.notifications.push(text.to_owned()));
    }

    async fn ask(&self, text: &str, buttons: &[&str]) -> Answer {
        if !self.has_notifications {
            return Answer::Nobody;
        }
        let (reply, answer) = oneshot::channel();
        *self.reply.lock().unwrap() = Some(reply);
        let buttons = buttons.iter().map(|b| (*b).to_owned()).collect();
        let _question = Question(self);
        self.shown
            .send_modify(|shown| shown.question = Some((text.to_owned(), buttons)));
        answer.await.unwrap_or(Answer::Dismissed)
    }

    async fn copy(&self, text: &str) -> bool {
        if self.has_clipboard {
            self.shown
                .send_modify(|shown| shown.copied.push(text.to_owned()));
        }
        self.has_clipboard
    }
}

// ---- A web server ----

/// Answers every request with the same status and text, and keeps what was asked: method, target, body.
pub struct Web {
    pub port: u16,
    asked: watch::Receiver<Vec<String>>,
}

impl Web {
    pub async fn start(status: &'static str, text: impl Into<String>) -> Web {
        let (listener, text) = (TcpListener::bind("127.0.0.1:0").await.unwrap(), text.into());
        let port = listener.local_addr().unwrap().port();
        let (seen, asked) = watch::channel(Vec::new());
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let mut stream = BufReader::new(stream);
                let (mut first, mut length) = (String::new(), 0);
                let _ = stream.read_line(&mut first).await;
                loop {
                    let mut line = String::new();
                    let read = stream.read_line(&mut line).await;
                    let line = line.trim().to_lowercase();
                    if let Some(value) = line.strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    if line.is_empty() || read.is_err() {
                        break;
                    }
                }
                let mut body = vec![0; length];
                let _ = stream.read_exact(&mut body).await;
                let target = first.trim().trim_end_matches(" HTTP/1.1");
                let body = String::from_utf8_lossy(&body);
                seen.send_modify(|asked| asked.push(format!("{target} {body}").trim().to_owned()));
                let answer = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                );
                let _ = stream.write_all(answer.as_bytes()).await;
            }
        });
        Web { port, asked }
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }

    pub async fn until_asked(&mut self, what: &str) {
        until(what, &mut self.asked, |asked| {
            asked.iter().any(|a| a.contains(what))
        })
        .await;
    }
}
