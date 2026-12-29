//! A listener on the line between one person and the relay. It passes every byte on as it came and writes down what was said,
//! and it can cut the line.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::io;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, duplex, sink};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::sleep;
use wt_fast::frames::{Answer, FromGuest, FromRelay, guest_side, relay_side};
use wt_fast::notes::Answered;
use wt_fast::websocket::{self, WebSocket};
use wt_protocol::{Msg, Value, json};

use crate::http::{Request, find};
use crate::log::{Book, Log, Outcome};
use crate::text::js;

pub struct Tap {
    pub port: u16,
    line: Arc<Line>,
    server: JoinHandle<()>,
}

/// Where a stream breaks: after so many bytes one way, the request and its answer included.
#[derive(Clone, Copy, Debug)]
pub enum Break {
    ToRelay(usize),
    ToPerson(usize),
}

struct Line {
    book: Arc<Book>,
    who: String,
    relay: u16,
    whole: AtomicBool,
    /// What everything takes each way, in milliseconds.
    lag: AtomicU64,
    /// Whether a WebSocket gets through.
    streams: AtomicBool,
    /// For the next streams, one each.
    breaks: Mutex<VecDeque<Break>>,
    /// Said to every request instead of the relay's answer.
    stand_in: Mutex<Option<String>>,
    cut: watch::Sender<()>,
    /// The same for streams alone.
    cut_streams: watch::Sender<()>,
    posts: Log,
    told: Log,
    heads: Mutex<Vec<String>>,
    /// Bodies that are not written the way .NET writes JSON.
    odd: Mutex<Vec<String>>,
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl Tap {
    pub async fn start(book: &Arc<Book>, who: &str, relay: u16) -> Outcome<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await;
        let listener = listener.map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let line = Arc::new(Line {
            book: book.clone(),
            who: who.to_owned(),
            relay,
            whole: AtomicBool::new(true),
            lag: AtomicU64::new(0),
            streams: AtomicBool::new(true),
            breaks: Mutex::default(),
            stand_in: Mutex::default(),
            cut: watch::Sender::new(()),
            cut_streams: watch::Sender::new(()),
            posts: Log::new(book, format!("{who} relay ->")),
            told: Log::new(book, format!("{who} relay <-")),
            heads: Mutex::default(),
            odd: Mutex::default(),
        });
        let server = tokio::spawn({
            let line = line.clone();
            async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let _ = stream.set_nodelay(true);
                    if line.whole.load(Ordering::SeqCst) {
                        let line = line.clone();
                        tokio::spawn(async move {
                            let mut cut = line.cut.subscribe();
                            tokio::select! {
                                _ = cut.changed() => {}
                                _ = line.pass(stream) => {}
                            }
                        });
                    }
                }
            }
        });
        Ok(Self { port, line, server })
    }

    /// Messages this person sent, by a `send` or over a stream.
    pub fn posts(&self) -> &Log {
        &self.line.posts
    }

    /// Messages that polls or a stream brought them. A refusal is noted as `{"status":…,"body":…}`.
    pub fn told(&self) -> &Log {
        &self.line.told
    }

    /// The head of every request so far.
    pub fn heads(&self) -> Vec<String> {
        self.line.heads.lock().unwrap().clone()
    }

    pub fn odd(&self) -> Vec<String> {
        self.line.odd.lock().unwrap().clone()
    }

    /// Hangs up on everything, and on whatever comes until [`Tap::mend`].
    pub fn cut(&self) {
        self.line.whole.store(false, Ordering::SeqCst);
        self.line.cut.send_replace(());
    }

    /// From now on everything takes this long each way, as it does between two homes.
    pub fn far(&self, ms: u64) {
        self.line.lag.store(ms, Ordering::SeqCst);
    }

    /// From now on no WebSocket gets through, as behind some proxies.
    pub fn only_requests(&self) {
        self.line.streams.store(false, Ordering::SeqCst);
        self.line.cut_streams.send_replace(());
    }

    /// The next streams end like this, one after the other. Those after them hold.
    pub fn break_streams(&self, breaks: &[Break]) {
        self.line.breaks.lock().unwrap().extend(breaks);
    }

    /// From now on answers for the relay, such as one of another version. A poll that is held is still the relay's.
    pub fn answer_instead(&self, status: &str, body: &str) {
        let length = body.len();
        *self.line.stand_in.lock().unwrap() = Some(format!(
            "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
        ));
        self.line.cut_streams.send_replace(());
    }

    /// The line works again, and the relay itself answers.
    pub fn mend(&self) {
        *self.line.stand_in.lock().unwrap() = None;
        self.line.whole.store(true, Ordering::SeqCst);
    }
}

impl Line {
    async fn pass(&self, mut person: TcpStream) -> Option<()> {
        let request = Request::read(&mut person).await?;
        self.heads.lock().unwrap().push(request.head());
        if request.method() == "POST" {
            self.note(&self.posts, &request.body());
        }
        let stand_in = self.stand_in.lock().unwrap().clone();
        if let Some(answer) = stand_in {
            self.note_answer(answer.as_bytes());
            return person.write_all(answer.as_bytes()).await.ok();
        }
        if request.path() == websocket::PATH {
            if !self.streams.load(Ordering::SeqCst) {
                let answer =
                    "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                return person.write_all(answer.as_bytes()).await.ok();
            }
            let mut cut = self.cut_streams.subscribe();
            tokio::select! {
                _ = cut.changed() => {}
                _ = self.pass_stream(&request, person) => {}
            }
            return Some(());
        }
        let mut relay = TcpStream::connect(("127.0.0.1", self.relay)).await.ok()?;
        let _ = relay.set_nodelay(true);
        self.travel().await;
        relay.write_all(&request.bytes).await.ok()?;
        let mut answer = Vec::new();
        let (mut from_relay, mut from_person) = ([0; 4096], [0; 16]);
        loop {
            tokio::select! {
                n = relay.read(&mut from_relay) => {
                    let n = n.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    answer.extend_from_slice(&from_relay[..n]);
                }
                // Someone who gives up on a poll must be seen to do so by the relay.
                n = person.read(&mut from_person) => if n.unwrap_or(0) == 0 { return None },
            }
        }
        self.travel().await;
        self.note_answer(&answer);
        person.write_all(&answer).await.ok()
    }

    async fn travel(&self) {
        let lag = self.lag.load(Ordering::SeqCst);
        if lag > 0 {
            sleep(Duration::from_millis(lag)).await;
        }
    }

    /// Both ways at once, until one side hangs up or it is time to break. What is said is read from a copy.
    async fn pass_stream(&self, request: &Request, mut person: TcpStream) -> Option<()> {
        let mut relay = TcpStream::connect(("127.0.0.1", self.relay)).await.ok()?;
        let _ = relay.set_nodelay(true);
        let (to_relay, to_person) = match self.breaks.lock().unwrap().pop_front() {
            None => (usize::MAX, usize::MAX),
            Some(Break::ToRelay(most)) => (most, usize::MAX),
            Some(Break::ToPerson(most)) => (usize::MAX, most),
        };
        self.write("opens a stream");
        let (said, said_copy) = duplex(1 << 16);
        let (told, told_copy) = duplex(1 << 16);
        let open = AtomicBool::new(true);
        let (sent, got) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let pass = async {
            let (from_person, person) = person.split();
            let (from_relay, relay) = relay.split();
            tokio::select! {
                () = self.copy(request.bytes.chain(from_person), relay, said, to_relay, &sent) => {}
                () = self.copy(from_relay, person, told, to_person, &got) => {}
            }
            open.store(false, Ordering::SeqCst);
        };
        tokio::join!(
            pass,
            self.note_all(self.note_posts(said_copy), &open),
            self.note_all(self.note_told(told_copy), &open),
        );
        let (sent, got) = (sent.into_inner(), got.into_inner());
        self.write(&format!(
            "has no stream any more: {sent} bytes went out, {got} came in"
        ));
        Some(())
    }

    /// Not to be read is a fault, unless it is because the stream broke.
    async fn note_all(
        &self,
        notes: impl Future<Output = io::Result<Infallible>>,
        open: &AtomicBool,
    ) {
        let Err(why) = notes.await;
        if open.load(Ordering::SeqCst) {
            self.odd.lock().unwrap().push(format!("a stream: {why}"));
        }
    }

    async fn note_posts(&self, mut copy: DuplexStream) -> io::Result<Infallible> {
        skip_head(&mut copy).await?;
        let (mut said, _) = relay_side(WebSocket::server(tokio::io::join(copy, sink())).await);
        said.hello().await?;
        loop {
            if let FromGuest::Message { body, .. } = said.next().await? {
                self.note(&self.posts, &String::from_utf8_lossy(&body));
            }
        }
    }

    async fn note_told(&self, mut copy: DuplexStream) -> io::Result<Infallible> {
        skip_head(&mut copy).await?;
        let (mut told, _) = guest_side(WebSocket::client(tokio::io::join(copy, sink())).await);
        if let Answer::Refused(why) = told.answer().await? {
            let refusal = Msg::new().with("status", "refused");
            self.told
                .add(&js(&refusal.with("body", format!("{why:?}")).into()));
        }
        loop {
            if let FromRelay::Message { text, .. } = told.next().await? {
                self.note(&self.told, &text);
            }
        }
    }

    /// Passes on what comes, no more than `most` bytes, with a copy for whoever writes it down.
    async fn copy(
        &self,
        from: impl AsyncRead,
        mut to: impl AsyncWrite + Unpin,
        mut copy: DuplexStream,
        most: usize,
        passed: &AtomicUsize,
    ) {
        let mut from = pin!(from);
        let mut buffer = [0; 4096];
        while passed.load(Ordering::SeqCst) < most {
            let left = most - passed.load(Ordering::SeqCst);
            let n = from.read(&mut buffer).await.unwrap_or(0).min(left);
            self.travel().await;
            let _ = copy.write_all(&buffer[..n]).await;
            if n == 0 || to.write_all(&buffer[..n]).await.is_err() {
                return;
            }
            passed.fetch_add(n, Ordering::SeqCst);
        }
    }

    fn write(&self, what: &str) {
        self.book.write(&format!("{} {what}", self.who));
    }

    fn note(&self, log: &Log, text: &str) {
        let again = json::parse(text).ok().and_then(|v| json::write(&v).ok());
        if again.as_deref() != Some(text) {
            self.odd.lock().unwrap().push(text.to_owned());
        }
        log.add(text);
    }

    fn note_answer(&self, answer: &[u8]) {
        let end = find(answer, b"\r\n\r\n").unwrap_or(answer.len());
        let head = String::from_utf8_lossy(&answer[..end]).into_owned();
        let body = String::from_utf8_lossy(answer.get(end + 4..).unwrap_or_default()).into_owned();
        let status = head.lines().next().unwrap_or_default();
        let status = status.strip_prefix("HTTP/1.1 ").unwrap_or(status);
        if status == "204 No Content" {
            return;
        }
        // To one of our apps our relay answers with a line about the messages, and then one line for each.
        let mut lines = body.split('\n');
        if status == "200 OK" && lines.next().and_then(Answered::read).is_some() {
            return lines.for_each(|message| self.note(&self.told, message));
        }
        match json::parse(&body) {
            Ok(Value::Arr(messages)) if status == "200 OK" => {
                if json::write(&Value::Arr(messages.clone())).as_deref() != Ok(&body) {
                    self.odd.lock().unwrap().push(body);
                }
                for message in &messages {
                    self.told.add(&js(message));
                }
            }
            _ => {
                let refusal = Msg::new().with("status", status).with("body", body);
                self.told.add(&js(&refusal.into()));
            }
        }
    }
}

async fn skip_head(stream: &mut DuplexStream) -> io::Result<()> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await?);
    }
    Ok(())
}
