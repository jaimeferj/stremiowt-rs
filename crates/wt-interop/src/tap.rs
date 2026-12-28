//! A listener on the line between one person and the relay. It passes every byte on as it came and writes down what was said,
//! and it can cut the line.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use wt_protocol::{Msg, Value, json};

use crate::http::{Request, find};
use crate::log::{Book, Log, Outcome};
use crate::text::js;

pub struct Tap {
    pub port: u16,
    line: Arc<Line>,
    server: JoinHandle<()>,
}

struct Line {
    relay: u16,
    whole: AtomicBool,
    /// Said to every request instead of the relay's answer.
    stand_in: Mutex<Option<String>>,
    cut: watch::Sender<()>,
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
            relay,
            whole: AtomicBool::new(true),
            stand_in: Mutex::default(),
            cut: watch::Sender::new(()),
            posts: Log::new(book, format!("{who} relay ->")),
            told: Log::new(book, format!("{who} relay <-")),
            heads: Mutex::default(),
            odd: Mutex::default(),
        });
        let server = tokio::spawn({
            let line = line.clone();
            async move {
                while let Ok((stream, _)) = listener.accept().await {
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

    /// Bodies this person sent, one per `send`.
    pub fn posts(&self) -> &Log {
        &self.line.posts
    }

    /// Messages this person's polls brought. A refusal is noted as `{"status":…,"body":…}`.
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

    /// From now on answers for the relay, such as one of another version.
    pub fn answer_instead(&self, status: &str, body: &str) {
        let length = body.len();
        *self.line.stand_in.lock().unwrap() = Some(format!(
            "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
        ));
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
        let mut relay = TcpStream::connect(("127.0.0.1", self.relay)).await.ok()?;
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
        self.note_answer(&answer);
        person.write_all(&answer).await.ok()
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
