//! The server, the page, the roulette and the clock of the tests.
//!
//! Session time stands still unless a test moves it with [`pass`] or [`flow`]. Tokio would otherwise jump to the
//! next timer whenever everyone waits for a socket, and every request would time out at once.

use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex, OnceLock, mpsc as std_mpsc};
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;
use wt_i18n::Texts;
use wt_ports::*;
use wt_protocol::{Msg, Value, json};
use wt_session::{Session, SessionConfig};

pub const HOST_ID: &str = "00000000000040aa";
pub const GUEST_ID: &str = "00000000000040bb";

// ---- The clock ----

/// Tokio never moves a paused clock by itself while a blocking task runs, so this one runs until it is dropped.
struct Still(#[allow(dead_code)] std_mpsc::Sender<()>);

impl Still {
    fn new() -> Self {
        let (alive, gone) = std_mpsc::channel::<()>();
        tokio::task::spawn_blocking(move || gone.recv());
        Still(alive)
    }
}

async fn real_time(time: Duration) {
    let (_alive, gone) = std_mpsc::channel::<()>();
    let _ = tokio::task::spawn_blocking(move || gone.recv_timeout(time)).await;
}

/// Lets sockets and tasks finish what they are doing. Session time stands still.
pub async fn settle() {
    for _ in 0..3 {
        real_time(Duration::from_micros(500)).await;
    }
}

/// `what` must come without any session time passing.
pub async fn now<T>(what: impl Future<Output = T>) -> T {
    tokio::select! {
        biased;
        got = what => got,
        () = real_time(Duration::from_secs(10)) => panic!("nothing came"),
    }
}

/// Lets session time pass, in small steps so that everything due on the way happens.
pub async fn pass(time: Duration) {
    let step = Duration::from_millis(100);
    let mut left = time;
    settle().await;
    while !left.is_zero() {
        let step = step.min(left);
        tokio::time::advance(step).await;
        left -= step;
        settle().await;
    }
}

/// Lets session time pass until `what` is there. Also says how much passed, to a tenth of a second.
pub async fn flow<T>(what: impl Future<Output = T>) -> (T, Duration) {
    let started = Instant::now();
    let mut what = pin!(what);
    while started.elapsed() < Duration::from_secs(120) {
        tokio::select! {
            biased;
            got = &mut what => return (got, started.elapsed()),
            () = settle() => tokio::time::advance(Duration::from_millis(100)).await,
        }
    }
    panic!("nothing came in two minutes of session time");
}

pub fn secs(s: f64) -> Duration {
    Duration::from_secs_f64(s)
}

// ---- The server ----

enum Answer {
    Reply(u16, String),
    HangUp,
}

#[derive(Clone, Copy)]
pub enum PostFate {
    Refused(u16),
    NeverAnswered,
}

/// A request that reached the server.
pub struct Seen {
    pub target: String,
    pub content_type: String,
    pub body: String,
}

#[derive(Default)]
struct Script {
    post_fates: VecDeque<PostFate>,
    /// Path → status and body, for all but the room. Others wait until there is one.
    pages: HashMap<String, (u16, String)>,
}

pub struct Server {
    pub url: String,
    pub polls: UnboundedReceiver<String>,
    pub posts: UnboundedReceiver<Seen>,
    /// Everything that is not about the room.
    pub others: UnboundedReceiver<String>,
    answers: UnboundedSender<Answer>,
    script: Arc<Mutex<Script>>,
    new_page: Arc<Notify>,
}

struct Shared {
    polls: UnboundedSender<String>,
    posts: UnboundedSender<Seen>,
    others: UnboundedSender<String>,
    answers: tokio::sync::Mutex<UnboundedReceiver<Answer>>,
    script: Arc<Mutex<Script>>,
    new_page: Arc<Notify>,
}

impl Server {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (polls_in, polls) = unbounded_channel();
        let (posts_in, posts) = unbounded_channel();
        let (others_in, others) = unbounded_channel();
        let (answers, answers_out) = unbounded_channel();
        let script = Arc::new(Mutex::new(Script::default()));
        let new_page = Arc::new(Notify::new());
        let shared = Arc::new(Shared {
            polls: polls_in,
            posts: posts_in,
            others: others_in,
            answers: answers_out.into(),
            script: script.clone(),
            new_page: new_page.clone(),
        });
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve(stream, shared.clone()));
            }
        });
        Server {
            url,
            polls,
            posts,
            others,
            answers,
            script,
            new_page,
        }
    }

    /// Answers a poll, the one waiting or the next, with these messages.
    pub fn say(&self, messages: &[&str]) {
        self.reply(200, &format!("[{}]", messages.join(",")));
    }

    pub fn reply(&self, status: u16, body: &str) {
        let _ = self.answers.send(Answer::Reply(status, body.to_owned()));
    }

    /// Cuts the connection of a poll.
    pub fn hang_up(&self) {
        let _ = self.answers.send(Answer::HangUp);
    }

    /// What happens to the next posts, one each; then they succeed again.
    pub fn next_posts(&self, fates: &[PostFate]) {
        self.script.lock().unwrap().post_fates.extend(fates);
    }

    /// Leaves out the polls so far, the one now waiting included.
    pub async fn forget_polls(&mut self) {
        settle().await;
        while self.polls.try_recv().is_ok() {}
    }

    pub fn serve_page(&self, path: &str, status: u16, body: &str) {
        let mut script = self.script.lock().unwrap();
        script
            .pages
            .insert(path.to_owned(), (status, body.to_owned()));
        self.new_page.notify_waiters();
    }

    /// The next message posted to the room, as written but for [`readable`].
    pub async fn posted(&mut self) -> String {
        readable(&self.posts.recv().await.unwrap().body)
    }
}

async fn serve(mut stream: TcpStream, shared: Arc<Shared>) {
    let mut data = Vec::new();
    let (head, body) = loop {
        if stream.read_buf(&mut data).await.unwrap_or(0) == 0 {
            return;
        }
        let text = String::from_utf8_lossy(&data).into_owned();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let length = header(head, "content-length").parse().unwrap_or(0);
        if body.len() >= length {
            break (head.to_owned(), body.to_owned());
        }
    };
    let target = head.split(' ').nth(1).unwrap().to_owned();
    let path = target.split('?').next().unwrap().to_owned();
    let answer = if path.ends_with("/poll") {
        let _ = shared.polls.send(target);
        let mut gone = [0];
        tokio::select! {
            answer = async { shared.answers.lock().await.recv().await } => match answer {
                Some(Answer::Reply(status, body)) => Some((status, body)),
                Some(Answer::HangUp) | None => return,
            },
            // The client gave up: the answer is for its next poll.
            _ = stream.read(&mut gone) => return,
        }
    } else if path.ends_with("/send") {
        let fate = shared.script.lock().unwrap().post_fates.pop_front();
        let _ = shared.posts.send(Seen {
            target,
            content_type: header(&head, "content-type"),
            body,
        });
        match fate {
            None => Some((200, "ok".to_owned())),
            Some(PostFate::Refused(status)) => Some((status, String::new())),
            Some(PostFate::NeverAnswered) => None,
        }
    } else {
        let _ = shared.others.send(target);
        let page = async {
            loop {
                let new_page = shared.new_page.notified();
                let page = shared.script.lock().unwrap().pages.get(&path).cloned();
                match page {
                    Some(page) => return page,
                    None => new_page.await,
                }
            }
        };
        let mut gone = [0];
        tokio::select! {
            page = page => Some(page),
            _ = stream.read(&mut gone) => return,
        }
    };
    let Some((status, body)) = answer else {
        // Until the client gives up.
        let _ = stream.read(&mut [0]).await;
        return;
    };
    let answer = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(answer.as_bytes()).await;
}

fn header(head: &str, name: &str) -> String {
    head.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim().to_owned())
        .unwrap_or_default()
}

// ---- The page ----

pub struct FakePage {
    /// Messages the page was given, and `?state`, `?shell` or `?duration` when it was asked something.
    log: UnboundedSender<String>,
    pub attached: Mutex<bool>,
    pub shell: Mutex<Option<String>>,
    pub state: Mutex<Option<String>>,
    pub duration: Mutex<f64>,
    /// How long it takes to hear something.
    pub trip: Mutex<Duration>,
    /// It hangs, and hears this once it goes on.
    pub hangs: Mutex<Option<Vec<String>>>,
    /// Like the real one, it does not act twice on what is `said` twice.
    pub heard: Mutex<HashSet<String>>,
}

impl FakePage {
    pub fn goes_on(&self) {
        let missed = self.hangs.lock().unwrap().take();
        missed.iter().flatten().for_each(|msg| self.hear(msg));
    }

    /// Another one in its place.
    pub fn is_new(&self) {
        *self.hangs.lock().unwrap() = None;
        self.heard.lock().unwrap().clear();
    }

    fn hear(&self, msg: &str) {
        let mut parts = msg.split(r#","said":"#);
        let (msg, said) = (parts.next().unwrap(), parts.next());
        let Some(said) = said else {
            let _ = self.log.send(msg.to_owned());
            return;
        };
        if self.heard.lock().unwrap().insert(said.to_owned()) {
            let _ = self.log.send(format!("{msg}}}"));
        }
    }
}

#[async_trait]
impl Page for FakePage {
    async fn eval(&self, js: &str) -> Result<Value, PageError> {
        if !*self.attached.lock().unwrap() {
            return Err(PageError::Detached);
        }
        let trip = *self.trip.lock().unwrap();
        tokio::time::sleep(trip).await;
        // As a real one: the answer takes a trip.
        tokio::task::yield_now().await;
        let told = js
            .strip_prefix("window.__wt && window.__wt.onNode(")
            .and_then(|js| js.strip_suffix(")"));
        let hangs = match &mut *self.hangs.lock().unwrap() {
            Some(missed) => {
                missed.extend(told.map(str::to_owned));
                true
            }
            None => false,
        };
        if hangs {
            tokio::time::sleep(secs(15.0)).await;
            return Err(PageError::Timeout);
        }
        if let Some(msg) = told {
            self.hear(msg);
            return Ok(Value::Null);
        }
        let (asked, answer) = match js {
            "window.__wt && window.__wt.state()" => {
                let state = self.state.lock().unwrap().clone();
                ("?state", state.map(|s| json::parse(&s).unwrap()))
            }
            "window.__wt ? String(window.__wt.shell) : null" => {
                let shell = self.shell.lock().unwrap().clone();
                ("?shell", shell.map(Value::Str))
            }
            "window.__wt && window.__wt.duration ? window.__wt.duration() : 0" => {
                let duration = *self.duration.lock().unwrap();
                ("?duration", Some(Value::Double(duration)))
            }
            _ => panic!("a script the original does not run: {js}"),
        };
        let _ = self.log.send(asked.to_owned());
        Ok(answer.unwrap_or(Value::Null))
    }
}

// ---- The relay and the roulette ----

#[derive(Default)]
pub struct FakeRelay {
    pub host_id: Mutex<String>,
    pub admin: Mutex<Vec<bool>>,
}

impl RelayControl for FakeRelay {
    fn set_host_id(&self, id: &str) {
        *self.host_id.lock().unwrap() = id.to_owned();
    }
    fn set_admin(&self, on: bool) {
        self.admin.lock().unwrap().push(on);
    }
}

pub struct FakeRoulette(UnboundedSender<String>);

impl RoulettePort for FakeRoulette {
    fn on_room(&self, kind: &str, msg: Msg) {
        let msg = json::write_msg(&msg).unwrap();
        let _ = self.0.send(format!("room {kind} {msg}"));
    }
    fn on_page(&self, kind: &str, msg: Msg) {
        let msg = json::write_msg(&msg).unwrap();
        let _ = self.0.send(format!("page {kind} {msg}"));
    }
    fn on_watched(&self, imdb: &str) {
        let _ = self.0.send(format!("watched {imdb}"));
    }
}

// ---- One person ----

pub struct Someone {
    pub session: Session,
    pub events: UnboundedReceiver<SessionEvent>,
    pub server: Server,
    pub page: Arc<FakePage>,
    pub log: UnboundedReceiver<String>,
    pub link: UnboundedSender<PageEvent>,
    pub relay: Arc<FakeRelay>,
    pub roulette: UnboundedReceiver<String>,
    pub port: Arc<dyn RoomPort>,
    _still: Still,
}

impl Someone {
    /// Started, with nothing attached yet.
    pub async fn new(name: &str, host: bool, gifs: bool) -> Self {
        let still = Still::new();
        let server = Server::start().await;
        let (log_in, log) = unbounded_channel();
        let page = Arc::new(FakePage {
            log: log_in,
            attached: Mutex::new(false),
            shell: Mutex::new(Some("5".to_owned())),
            state: Mutex::new(None),
            duration: Mutex::new(0.0),
            trip: Mutex::default(),
            hangs: Mutex::default(),
            heard: Mutex::default(),
        });
        let relay = Arc::new(FakeRelay::default());
        let (link, link_out) = unbounded_channel();
        let (heard, roulette) = unbounded_channel();
        let port: Arc<OnceLock<Arc<dyn RoomPort>>> = Default::default();
        let given = port.clone();
        let config = SessionConfig {
            server: server.url.clone(),
            room: "ABC123".to_owned(),
            name: name.to_owned(),
            relay: host.then(|| relay.clone() as Arc<dyn RelayControl>),
            client_id: Some(if host { HOST_ID } else { GUEST_ID }.to_owned()),
            texts: Texts::new("fr"),
            gif_server: gifs.then(|| format!("{}/gif", server.url)),
            streaming_server: server.url.clone(),
        };
        let (session, events) = Session::start(
            config,
            page.clone(),
            link_out,
            Box::new(move |room| {
                let _ = given.set(room);
                Arc::new(FakeRoulette(heard))
            }),
        );
        let port = port.get().expect("start makes the roulette").clone();
        Someone {
            session,
            events,
            server,
            page,
            log,
            link,
            relay,
            roulette,
            port,
            _still: still,
        }
    }

    pub fn attach(&self) {
        *self.page.attached.lock().unwrap() = true;
        self.link.send(PageEvent::Attached).unwrap();
    }

    pub fn detach(&self, closed: bool) {
        *self.page.attached.lock().unwrap() = false;
        self.link.send(PageEvent::Detached { closed }).unwrap();
    }

    /// "Hote" hosting for `members`, everything about the start already read.
    pub async fn host_of(members: &[&str]) -> Self {
        let mut me = Someone::new("Hote", true, false).await;
        me.join(members).await;
        me
    }

    /// "Invite" in the room of "Hote".
    pub async fn guest() -> Self {
        let mut me = Someone::new("Invite", false, false).await;
        me.join(&["Hote", "Invite"]).await;
        me
    }

    pub async fn join(&mut self, members: &[&str]) {
        self.attach();
        let name = self.session.state().name;
        let list = members.join("\",\"");
        self.server.say(&[&format!(
            r#"{{"type":"presence","event":"join","who":"{name}","members":["{list}"]}}"#
        )]);
        assert_eq!(self.posted().await, r#"{"type":"info","shell":"5"}"#);
        if !self.session.state().is_host {
            let (post, after) = flow(self.server.posted()).await;
            assert_eq!(post, r#"{"type":"need-sync"}"#);
            assert!((0.3..0.5).contains(&after.as_secs_f64()), "{after:?}");
        }
        self.settled().await;
        assert_eq!(self.session.state().members, members);
        while self.log.try_recv().is_ok() {}
        while self.events.try_recv().is_ok() {}
    }

    pub fn page_says(&self, msg: &str) {
        let msg = json::parse_msg(msg).unwrap().unwrap();
        self.link.send(PageEvent::Message(msg)).unwrap();
    }

    pub async fn posted(&mut self) -> String {
        now(self.server.posted()).await
    }

    /// The next thing the page was told or asked. A `receivedAt` is checked, then left out.
    pub async fn shown(&mut self) -> String {
        let msg = now(self.log.recv()).await.unwrap();
        without_received_at(&readable(&msg))
    }

    pub async fn event(&mut self) -> SessionEvent {
        now(self.events.recv()).await.unwrap()
    }

    /// The next event that is not just [`SessionEvent::State`].
    pub async fn news(&mut self) -> SessionEvent {
        loop {
            match self.event().await {
                SessionEvent::State => {}
                event => return event,
            }
        }
    }

    /// Everything said so far has been dealt with: a message from the page and one from the room, sent after it,
    /// came out at the other end. Panics if something else was still on its way.
    pub async fn nothing_more(&mut self) {
        for i in 0..2 {
            settle().await;
            let seek = format!(r#"{{"type":"seek","time":{i}}}"#);
            self.page_says(&seek);
            assert_eq!(self.posted().await, seek);
            let mark = format!(r#"{{"type":"mark","n":{i}}}"#);
            self.server.say(&[&mark]);
            assert_eq!(self.shown().await, mark);
        }
    }

    /// The same, for the start: throws away what was on its way to the page.
    async fn settled(&mut self) {
        self.server.say(&[r#"{"type":"mark"}"#]);
        while self.shown().await != r#"{"type":"mark"}"# {}
    }
}

/// With `\u00E9` and the like as the characters they stand for: how they are written is tested in `wt-protocol`.
pub fn readable(msg: &str) -> String {
    let mut parts = msg.split("\\u");
    let mut units: Vec<u16> = parts.next().unwrap().encode_utf16().collect();
    for part in parts {
        units.push(u16::from_str_radix(&part[..4], 16).unwrap());
        units.extend(part[4..].encode_utf16());
    }
    String::from_utf16(&units).unwrap()
}

pub fn without_received_at(msg: &str) -> String {
    let Some((rest, at)) = msg.split_once(r#","receivedAt":"#) else {
        return msg.to_owned();
    };
    let at: u128 = at
        .strip_suffix('}')
        .and_then(|at| at.parse().ok())
        .unwrap_or_else(|| panic!("receivedAt is not the last key: {msg}"));
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    assert!(unix.unwrap().as_millis().abs_diff(at) < 60_000, "{msg}");
    format!("{rest}}}")
}
