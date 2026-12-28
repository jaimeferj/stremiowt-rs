//! What is asked of a relay, over raw sockets, and a transcript of every byte it answers and of how it closes.
//! `interop/relay.sh` runs this against the original and against ours; `tests/conformance.rs` replays the original's
//! recorded answers against ours. Linux only: how a reset shows is up to the system.

mod cases;
#[allow(dead_code)]
pub mod fuzz;
mod slow;
#[allow(dead_code)]
pub mod start;

#[allow(unused_imports)]
pub use slow::{REAL_TIME, TIMED};

use std::fmt::Write;
use std::io::ErrorKind;
use std::net::Ipv4Addr;
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::TcpStream;
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use wt_ports::RelayControl;
use wt_relay::Relay;

/// A relay to question: ours in this process, or a program that follows `interop/dotnet/relay/Harness.cs`.
// Each of the two programs that share this file makes only one of them.
#[allow(dead_code)]
pub enum Peer {
    Local(Relay),
    Program {
        port: u16,
        stdin: ChildStdin,
        stdout: Lines<BufReader<ChildStdout>>,
        _child: Box<Child>,
    },
}

impl Peer {
    pub async fn spawn(command: &[String], args: &[&str]) -> Peer {
        let mut child = Command::new(&command[0])
            .args(&command[1..])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("the relay program starts");
        let stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
        let first = stdout.next_line().await.unwrap();
        let first = first.expect("the relay program says its port");
        let port = first.strip_prefix("port ").unwrap().parse().unwrap();
        Peer::Program {
            port,
            stdin,
            stdout,
            _child: Box::new(child),
        }
    }

    pub fn port(&self) -> u16 {
        match self {
            Peer::Local(relay) => relay.port(),
            Peer::Program { port, .. } => *port,
        }
    }

    async fn command(&mut self, line: &str) -> String {
        let Peer::Program { stdin, stdout, .. } = self else {
            unreachable!("only for programs");
        };
        stdin
            .write_all(format!("{line}\n").as_bytes())
            .await
            .unwrap();
        stdout.next_line().await.unwrap().unwrap()
    }

    pub async fn host(&mut self, id: &str) {
        match self {
            Peer::Local(relay) => relay.set_host_id(id),
            _ => assert_eq!(self.command(&format!("host {id}")).await, "ok"),
        }
    }

    pub async fn admin(&mut self, on: bool) {
        match self {
            Peer::Local(relay) => relay.set_admin(on),
            _ => {
                let line = if on { "admin on" } else { "admin off" };
                assert_eq!(self.command(line).await, "ok");
            }
        }
    }

    /// Does the peer's own check find a relay on this port?
    pub async fn answers(&mut self, port: u16) -> bool {
        match self {
            Peer::Local(_) => wt_relay::answers(port).await,
            _ => self.command(&format!("answers {port}")).await == "True",
        }
    }
}

/// The original's 25, 45 and 5 seconds are 25, 45 and 5 of `unit`.
#[derive(Clone, Copy)]
pub struct Pace {
    pub unit: Duration,
    /// How late something may be.
    pub slack: Duration,
}

impl Pace {
    pub const REAL: Pace = Pace {
        unit: Duration::from_secs(1),
        slack: Duration::from_millis(500),
    };

    fn hold(self) -> Duration {
        self.unit * 25
    }
}

/// Runs everything and gives one transcript per case, always in the same order. `slow` is the relay whose time
/// passes at `pace`; cases that shorter times cannot show are left out unless it is the real one.
pub async fn run(mut fast: Peer, mut slow: Peer, pace: Pace) -> Vec<(String, String)> {
    slow.host("host").await;
    let (mut quick, long) = tokio::join!(cases::all(&mut fast), slow::all(slow.port(), pace));
    quick.extend(long);
    quick
}

pub fn write_up(cases: &[(String, String)]) -> String {
    cases
        .iter()
        .map(|(name, text)| format!("### {name}\n{text}\n"))
        .collect()
}

/// The other way round.
#[allow(dead_code)]
pub fn read_back(text: &str) -> Vec<(String, String)> {
    text.split("### ")
        .skip(1)
        .map(|case| {
            let (name, text) = case.split_once('\n').unwrap();
            (name.to_owned(), text.strip_suffix('\n').unwrap().to_owned())
        })
        .collect()
}

/// Cases of one relay, all at the same time.
struct Batch {
    port: u16,
    pace: Pace,
    names: Vec<String>,
    running: JoinSet<(usize, String)>,
}

impl Batch {
    fn new(port: u16, pace: Pace) -> Self {
        Self {
            port,
            pace,
            names: Vec::new(),
            running: JoinSet::new(),
        }
    }

    fn add<F>(&mut self, name: &str, script: impl FnOnce(Case) -> F)
    where
        F: Future<Output = Case> + Send + 'static,
    {
        let at = self.names.len();
        self.names.push(name.to_owned());
        let run = script(Case::new(self.port, self.pace));
        self.running.spawn(async move { (at, run.await.text) });
    }

    async fn finish(self) -> Vec<(String, String)> {
        let mut texts = self.running.join_all().await;
        texts.sort();
        self.names
            .into_iter()
            .zip(texts.into_iter().map(|(_, text)| text))
            .collect()
    }
}

struct Case {
    port: u16,
    pace: Pace,
    text: String,
}

/// A request on its way.
struct Asked {
    stream: TcpStream,
    at: Instant,
}

struct Answer {
    bytes: Vec<u8>,
    /// Since the request was sent.
    after: Duration,
    end: &'static str,
}

impl Case {
    fn new(port: u16, pace: Pace) -> Self {
        Self {
            port,
            pace,
            text: String::new(),
        }
    }

    fn note(&mut self, line: &str) {
        writeln!(self.text, "- {line}").unwrap();
    }

    async fn send(&mut self, request: impl AsRef<[u8]>) -> Asked {
        writeln!(self.text, "> {}", shorten(&show(request.as_ref()))).unwrap();
        self.send_quietly(request).await
    }

    async fn send_quietly(&self, request: impl AsRef<[u8]>) -> Asked {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port))
            .await
            .unwrap();
        stream.set_nodelay(true).unwrap();
        let at = Instant::now();
        // The relay may refuse before it has read everything.
        let _ = stream.write_all(request.as_ref()).await;
        Asked { stream, at }
    }

    /// One request that is answered at once.
    async fn ask(&mut self, request: impl AsRef<[u8]>) -> Answer {
        let asked = self.send(request).await;
        self.answer(asked).await
    }

    /// The same, saying that nothing more will come.
    async fn ask_and_stop(&mut self, request: impl AsRef<[u8]>) -> Answer {
        let mut asked = self.send(request).await;
        asked.stream.shutdown().await.unwrap();
        self.answer(asked).await
    }

    async fn answer(&mut self, asked: Asked) -> Answer {
        let answer = asked.end().await;
        let soon = Duration::from_secs(2).min(self.pace.hold() / 2);
        let when = if answer.after < soon {
            "at once".to_owned()
        } else {
            format!("after {:?}", answer.after)
        };
        self.log(&answer, &when);
        answer
    }

    /// Asks for a poll and makes sure that it is held.
    async fn hold(&mut self, request: impl AsRef<[u8]>) -> Asked {
        let asked = self.send(request).await;
        let quiet = timeout(Duration::from_millis(150), asked.stream.peek(&mut [0])).await;
        self.note(if quiet.is_err() { "held" } else { "not held!" });
        asked
    }

    /// The answer of a held poll that something has just let go.
    async fn let_go(&mut self, asked: Asked) -> Answer {
        let from = Instant::now();
        let answer = asked.end().await;
        let when = if from.elapsed() < Duration::from_secs(2).min(self.pace.hold() / 2) {
            "let go".to_owned()
        } else {
            format!("let go after {:?}", from.elapsed())
        };
        self.log(&answer, &when);
        answer
    }

    /// The answer of a poll expected `from` to `to` units after `since`.
    async fn answer_between(&mut self, asked: Asked, since: Instant, from: u32, to: u32) -> Answer {
        let answer = asked.end().await;
        let took = since.elapsed();
        let when = if took >= self.pace.unit * from && took <= self.pace.unit * to + self.pace.slack
        {
            format!("{from} to {to} s later")
        } else {
            format!("{took:?} later, not {from} to {to} s")
        };
        self.log(&answer, &when);
        answer
    }

    fn log(&mut self, answer: &Answer, when: &str) {
        let bytes = if answer.bytes.is_empty() {
            "(nothing)".to_owned()
        } else {
            show(&answer.bytes)
        };
        writeln!(self.text, "< {bytes}\n= {when}, {}", answer.end).unwrap();
    }

    async fn units(&self, n: u32) {
        sleep(self.pace.unit * n).await;
    }
}

impl Asked {
    /// The whole answer, for requests of which only the outcome is written down.
    async fn quietly(mut self) -> String {
        let mut bytes = Vec::new();
        self.stream.read_to_end(&mut bytes).await.unwrap();
        String::from_utf8(bytes).unwrap()
    }

    async fn end(mut self) -> Answer {
        let mut bytes = Vec::new();
        let read = self.stream.read_to_end(&mut bytes).await;
        let after = self.at.elapsed();
        let end = match read {
            Ok(_) if self.reset_follows().await => "closed then reset",
            Ok(_) => "closed",
            Err(e) if e.kind() == ErrorKind::ConnectionReset => "reset",
            Err(e) => panic!("{e}"),
        };
        Answer { bytes, after, end }
    }

    /// A relay that leaves something unread resets the connection right after ending it. Reading does not show it,
    /// but the socket keeps the error.
    async fn reset_follows(&self) -> bool {
        for _ in 0..10 {
            if self.stream.take_error().unwrap().is_some() {
                return true;
            }
            sleep(Duration::from_millis(5)).await;
        }
        false
    }
}

/// Printable ASCII as it is, the rest escaped.
fn show(bytes: &[u8]) -> String {
    bytes
        .escape_ascii()
        .to_string()
        .replace("\\\"", "\"")
        .replace("\\'", "'")
}

/// For requests: answers are always whole.
fn shorten(text: &str) -> String {
    if text.len() <= 400 {
        return text.to_owned();
    }
    let (start, end) = (&text[..160], &text[text.len() - 60..]);
    format!("{start} […{} more…] {end}", text.len() - 220)
}

fn get(target: &str) -> String {
    format!("GET {target} HTTP/1.1\r\n\r\n")
}

fn poll(room: &str, id: &str, name: &str) -> String {
    get(&format!("/r/{room}/poll?id={id}&name={name}&v=3.6"))
}

fn post(room: &str, id: &str, body: impl AsRef<[u8]>) -> Vec<u8> {
    let body = body.as_ref();
    let length = body.len().to_string();
    post_with(room, id, &format!("Content-Length: {length}\r\n"), body)
}

fn post_with(room: &str, id: &str, headers: &str, body: impl AsRef<[u8]>) -> Vec<u8> {
    let mut request = format!("POST /r/{room}/send?id={id} HTTP/1.1\r\n{headers}\r\n").into_bytes();
    request.extend_from_slice(body.as_ref());
    request
}

fn typed(kind: &str) -> String {
    format!(r#"{{"type":"{kind}"}}"#)
}
