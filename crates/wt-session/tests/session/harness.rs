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
use wt_fast::frames::{Answer as Greeting, FromGuest, GuestReader, GuestWriter, Hello, relay_side};
use wt_fast::websocket::{WebSocket, derive_accept_key};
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
        // Only a test that fails waits this long. A busy computer has taken more than ten seconds for a few megabytes.
        () = real_time(Duration::from_secs(60)) => panic!("nothing came"),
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
    /// Our header.
    pub note: String,
    pub body: String,
}

#[derive(Default)]
struct Script {
    post_fates: VecDeque<PostFate>,
    /// Path → status and body, for all but the room. Others wait until there is one.
    pages: HashMap<String, (u16, String)>,
    /// Whether it opens WebSockets.
    sockets: bool,
}

pub struct Server {
    pub url: String,
    pub polls: UnboundedReceiver<String>,
    /// Our header on each of these.
    pub notes: UnboundedReceiver<String>,
    /// Those that were opened.
    pub streams: UnboundedReceiver<BoxStream>,
    pub posts: UnboundedReceiver<Seen>,
    /// Everything that is not about the room.
    pub others: UnboundedReceiver<String>,
    answers: UnboundedSender<Answer>,
    script: Arc<Mutex<Script>>,
    new_page: Arc<Notify>,
}

struct Shared {
    polls: UnboundedSender<String>,
    notes: UnboundedSender<String>,
    streams: UnboundedSender<BoxStream>,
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
        let (notes_in, notes) = unbounded_channel();
        let (streams_in, streams) = unbounded_channel();
        let (posts_in, posts) = unbounded_channel();
        let (others_in, others) = unbounded_channel();
        let (answers, answers_out) = unbounded_channel();
        let script = Arc::new(Mutex::new(Script::default()));
        let new_page = Arc::new(Notify::new());
        let shared = Arc::new(Shared {
            polls: polls_in,
            notes: notes_in,
            streams: streams_in,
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
            notes,
            streams,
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

    /// The same as a relay of ours, which says this first.
    pub fn say_as(&self, note: &str, messages: &[&str]) {
        self.reply(200, &[&[note], messages].concat().join("\n"));
    }

    pub fn open_sockets(&self, yes: bool) {
        self.script.lock().unwrap().sockets = yes;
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
        while self.notes.try_recv().is_ok() {}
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
    // Written without spaces when it was in the address.
    let in_address = target.split_once("&fast=").map(|(_, note)| note.to_owned());
    let note = in_address.unwrap_or_else(|| header(&head, "x-wt-fast"));
    let answer = if path == "/fast" && shared.script.lock().unwrap().sockets {
        let accept = derive_accept_key(header(&head, "sec-websocket-key").as_bytes());
        let answer = format!(
            "HTTP/1.1 101 X\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        stream.write_all(answer.as_bytes()).await.unwrap();
        let socket = WebSocket::server(stream).await;
        let _ = shared.streams.send(Box::new(socket));
        return;
    } else if path == "/fast" {
        let _ = shared.others.send(target);
        Some((404, String::new()))
    } else if path.ends_with("/poll") {
        let _ = shared.notes.send(note);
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
            note,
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

// ---- The relay's end of a stream ----

/// The visit that streams are welcomed to.
pub const VISIT: u64 = 0xa;
/// What time it is there when the stream begins.
const RELAY_TIME: u32 = 100_000;

pub struct Stream {
    pub hello: Hello,
    read: GuestReader<BoxStream>,
    write: GuestWriter<BoxStream>,
    began: Instant,
    /// The number of the last message that arrived.
    pub got: u32,
    /// What the last beat said that the guest has.
    pub seen: u32,
}

impl Stream {
    /// Hears who comes, and says nothing yet.
    pub async fn open(stream: BoxStream) -> Self {
        let (mut read, write) = relay_side(stream);
        let hello = now(read.hello()).await.unwrap();
        Self {
            seen: hello.place.seen,
            hello,
            read,
            write,
            began: Instant::now(),
            got: 0,
        }
    }

    fn time(&self) -> u32 {
        RELAY_TIME + self.began.elapsed().as_millis() as u32
    }

    /// As a relay that has the guest's messages up to `got`.
    pub async fn welcome(&mut self, visit: u64, got: u32) {
        self.got = got;
        let time = self.time();
        self.answer(&Greeting::Welcome { visit, got, time }).await;
    }

    pub async fn answer(&mut self, answer: &Greeting) {
        self.write.answer(answer);
        self.write.push().await.unwrap();
    }

    /// Something said this many milliseconds ago.
    pub async fn tell(&mut self, ago: u32, text: &str) {
        self.write.tell(self.time() - ago, text);
        self.write.push().await.unwrap();
    }

    /// The next message, beats before it answered.
    pub async fn heard(&mut self) -> String {
        loop {
            if let Some(body) = now(self.next(true)).await.expect("the stream is over") {
                return body;
            }
        }
    }

    /// A message, or a beat and nothing. `None` when the stream is over.
    pub async fn next(&mut self, answer: bool) -> Option<Option<String>> {
        match self.read.next().await.ok()? {
            FromGuest::Message { body, .. } => {
                self.got += 1;
                Some(Some(String::from_utf8(body).unwrap()))
            }
            FromGuest::Beat { seen, clock } => {
                self.seen = seen;
                if answer {
                    self.write.beat(self.got, clock, self.time());
                    let _ = self.write.push().await;
                }
                Some(None)
            }
        }
    }

    /// Answers beats until everything that was sent has been read.
    pub async fn quiet(&mut self) {
        for _ in 0..3 {
            settle().await;
            while let Ok(next) = tokio::time::timeout(Duration::ZERO, self.next(true)).await {
                assert_eq!(next, Some(None), "more than beats");
            }
        }
    }
}

// ---- The page ----

pub struct FakePage {
    /// Messages the page was given, and `?state`, `?shell` or `?duration` when it was asked something.
    log: UnboundedSender<String>,
    pub attached: Mutex<bool>,
    pub shell: Mutex<Option<String>>,
    pub state: Mutex<Option<String>>,
    pub duration: Mutex<f64>,
    /// Whoever holds this keeps it from answering.
    pub frozen: tokio::sync::Mutex<()>,
    /// How long it takes to hear something.
    pub trip: Mutex<Duration>,
    /// It hangs, and hears this once it goes on.
    pub hangs: Mutex<Option<Vec<String>>>,
    /// Like the real one, it does not act twice on what is `said` twice.
    pub heard: Mutex<HashSet<String>>,
    /// How many there were before it.
    older: Mutex<u32>,
    replaced: Notify,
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
        *self.older.lock().unwrap() += 1;
        self.replaced.notify_waiters();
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
        let older = *self.older.lock().unwrap();
        drop(self.frozen.lock().await);
        let trip = *self.trip.lock().unwrap();
        tokio::time::sleep(trip).await;
        // As a real one: the answer takes a trip.
        tokio::task::yield_now().await;
        if *self.older.lock().unwrap() != older {
            return Err(PageError::Detached);
        }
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
            let replaced = tokio::time::timeout(secs(15.0), self.replaced.notified());
            return Err(match replaced.await {
                Ok(()) => PageError::Detached,
                Err(_) => PageError::Timeout,
            });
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

pub struct FakeRoulette {
    said: UnboundedSender<String>,
    /// `None` while the wheel turns.
    refused: Refused,
    room: Changes,
}

pub type Refused = Arc<Mutex<Option<Vec<String>>>>;
/// Who came in and left, and when the host was named.
pub type Changes = Arc<Mutex<Vec<String>>>;

impl RoulettePort for FakeRoulette {
    fn on_room(&self, kind: &str, msg: Msg) {
        let msg = json::write_msg(&msg).unwrap();
        let _ = self.said.send(format!("room {kind} {msg}"));
    }
    fn on_page(&self, kind: &str, msg: Msg) {
        let msg = json::write_msg(&msg).unwrap();
        let _ = self.said.send(format!("page {kind} {msg}"));
    }
    fn on_watched(&self, imdb: &str) {
        let _ = self.said.send(format!("watched {imdb}"));
    }
    fn hand_over(&self) -> Option<Vec<String>> {
        self.refused.lock().unwrap().clone()
    }
    fn take_over(&self, refused: &[String]) {
        let _ = self.said.send(format!("take over {refused:?}"));
    }
    fn on_presence(&self, who: &str, joined: bool) {
        let how = if joined { "came in" } else { "left" };
        self.room.lock().unwrap().push(format!("{who} {how}"));
    }
    fn on_host_is(&self) {
        self.room.lock().unwrap().push("host".to_owned());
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
    /// What the roulette hands over.
    pub refused: Refused,
    pub changes: Changes,
    pub port: Arc<dyn RoomPort>,
    /// Hands over a stream to the relay.
    pub hand: UnboundedSender<BoxStream>,
    _still: Still,
}

impl Someone {
    /// Started, with nothing attached yet.
    pub async fn new(name: &str, host: bool, gifs: bool) -> Self {
        Self::reaching(name, host, gifs, true, false).await
    }

    /// A guest who can be handed streams, with or without the relay's address.
    pub async fn with_streams(address: bool) -> Self {
        Self::reaching("Invite", false, false, address, true).await
    }

    /// `streams`: whether any can be handed over.
    pub async fn reaching(
        name: &str,
        host: bool,
        gifs: bool,
        address: bool,
        streams: bool,
    ) -> Self {
        let still = Still::new();
        let server = Server::start().await;
        let (hand, handed) = unbounded_channel();
        let (log_in, log) = unbounded_channel();
        let page = Arc::new(FakePage {
            log: log_in,
            attached: Mutex::new(false),
            shell: Mutex::new(Some("5".to_owned())),
            state: Mutex::new(None),
            duration: Mutex::new(0.0),
            frozen: Default::default(),
            trip: Mutex::default(),
            hangs: Mutex::default(),
            heard: Mutex::default(),
            older: Mutex::default(),
            replaced: Notify::new(),
        });
        let relay = Arc::new(FakeRelay::default());
        let (link, link_out) = unbounded_channel();
        let (heard, roulette) = unbounded_channel();
        let refused: Refused = Arc::new(Mutex::new(Some(vec![])));
        let changes = Changes::default();
        let fake = FakeRoulette {
            said: heard,
            refused: refused.clone(),
            room: changes.clone(),
        };
        let port: Arc<OnceLock<Arc<dyn RoomPort>>> = Default::default();
        let given = port.clone();
        let config = SessionConfig {
            server: address.then(|| server.url.clone()),
            streams: streams.then_some(handed),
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
                Arc::new(fake)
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
            refused,
            changes,
            port,
            hand,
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
    pub async fn settled(&mut self) {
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
