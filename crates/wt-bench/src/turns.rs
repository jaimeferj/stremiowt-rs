//! A room in memory where everyone has their turn on one thread, so that the processor time of each can be told apart.
//! The sessions, the relay and the streams between them are the real ones; under a stream is a pipe, not a socket.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use async_trait::async_trait;
use nix::time::{ClockId, clock_gettime};
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream, ReadBuf, duplex};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::mpsc;
use tokio::task::yield_now;
use tokio::time::{Instant, advance};
use wt_fast::websocket::WebSocket;
use wt_interop::script::video_key;
use wt_ports::{Page, PageError, PageEvent, RelayControl, RoomPort};
use wt_protocol::{Msg, Value, json};
use wt_relay::{Relay, RelayConfig, Timings};
use wt_session::Session;

use crate::clock::unix_ms;
use crate::room::{FILM, Way, sit_down};

/// How often the tasks of one person are asked whether they have something left to do. Each time they do all they can.
const ASKED: u32 = 8;

#[derive(Default)]
struct Bytes {
    sent: AtomicU64,
    received: AtomicU64,
}

impl Bytes {
    fn sent(&self) -> u64 {
        self.sent.load(Ordering::Relaxed)
    }

    fn received(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }
}

/// One person's end of the pipe.
struct Counted {
    pipe: DuplexStream,
    bytes: Arc<Bytes>,
}

impl AsyncRead for Counted {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        out: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = out.filled().len();
        let done = Pin::new(&mut self.pipe).poll_read(cx, out);
        let count = out.filled().len() - before;
        self.bytes
            .received
            .fetch_add(count as u64, Ordering::Relaxed);
        done
    }
}

impl AsyncWrite for Counted {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let done = Pin::new(&mut self.pipe).poll_write(cx, bytes);
        if let Poll::Ready(Ok(count)) = done {
            self.bytes.sent.fetch_add(count as u64, Ordering::Relaxed);
        }
        done
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.pipe).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.pipe).poll_shutdown(cx)
    }
}

/// Answers at once: what Stremio itself needs is not ours to measure.
struct QuickPage {
    born: Instant,
    says: mpsc::UnboundedSender<PageEvent>,
}

impl QuickPage {
    /// Its film stands where the room starts, with enough loaded.
    fn line_up(&self, js: &str) {
        let msg = js.split_once("onNode(").and_then(|(_, msg)| {
            let msg = json::parse_msg(msg.strip_suffix(')')?);
            msg.ok().flatten()
        });
        let Some(mut msg) = msg else { return };
        msg.set("what", "ready");
        let _ = self.says.send(PageEvent::Message(msg));
    }
}

pub fn with_source(msg: Msg, source: &str) -> Msg {
    msg.with("hash", video_key(source)).with("v5", source)
}

/// What the page says about a film that has been playing for this long.
pub fn playing_for(time: Duration) -> Msg {
    // Real players do not stop at whole milliseconds, and those digits travel too.
    let time = (1_234_567_089 + time.as_millis() as i64 * 1000) as f64 / 1000.0;
    with_source(Msg::new(), FILM)
        .with("paused", false)
        .with("time", time)
        .with("length", 8_520_512.0)
}

#[async_trait]
impl Page for QuickPage {
    async fn eval(&self, js: &str) -> Result<Value, PageError> {
        Ok(match js {
            "window.__wt && window.__wt.state()" => playing_for(self.born.elapsed()).into(),
            "window.__wt ? String(window.__wt.shell) : null" => "5".into(),
            _ => {
                if js.contains(r#""what":"prepare""#) {
                    self.line_up(js);
                }
                Value::Null
            }
        })
    }
}

/// What makes someone's program send a message.
pub enum Act {
    /// Their page says this.
    Page(Msg),
    /// Another part of the program does.
    Post(Msg),
    /// So many seconds pass.
    Time(f64),
    /// They ask the person with this name to be the host.
    Ask(&'static str),
    SayYes,
    GiveBack,
}

/// What one message cost: bytes, and processor time in µs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cost {
    /// By whoever says it, with the relay's answer.
    pub sent: f64,
    pub received: f64,
    pub sender: f64,
    pub relay: f64,
    pub receiver: f64,
}

struct Person {
    // Before its runtime, which it needs to end.
    session: Session,
    port: Arc<dyn RoomPort>,
    page: mpsc::UnboundedSender<PageEvent>,
    bytes: Arc<Bytes>,
    runtime: Runtime,
}

pub struct Room {
    people: Vec<Person>,
    _relay: Arc<Relay>,
    relay_runtime: Runtime,
    /// What a turn costs in which nobody has anything to do, in µs.
    idle: f64,
}

/// What this thread has used of the processor so far. Other programs do not count.
fn used() -> Duration {
    let clock = clock_gettime(ClockId::CLOCK_THREAD_CPUTIME_ID);
    clock.expect("Linux has this clock").into()
}

fn turn(runtime: &Runtime, act: impl AsyncFnOnce()) -> f64 {
    let before = used();
    runtime.block_on(async {
        act().await;
        for _ in 0..ASKED {
            yield_now().await;
        }
    });
    (used() - before).as_secs_f64() * 1e6
}

pub fn median(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    let half = all.len() / 2;
    if all.len().is_multiple_of(2) {
        (all[half - 1] + all[half]) / 2.0
    } else {
        all[half]
    }
}

impl Person {
    async fn act(&self, act: Act) {
        match act {
            Act::Page(msg) => drop(self.page.send(PageEvent::Message(msg))),
            Act::Post(msg) => self.port.post(msg),
            Act::Time(seconds) => advance(Duration::from_secs_f64(seconds)).await,
            Act::Ask(name) => self.session.pass_host(Some(name)),
            Act::SayYes => self.session.answer_host(true),
            Act::GiveBack => drop(self.session.give_back()),
        }
    }
}

impl Room {
    /// Everyone is in it, the host first.
    pub fn new(people: usize) -> Result<Self, String> {
        wt_session::MADE_UP_DATE.get_or_init(|| {
            // Dates start here for every room.
            unix_ms();
            unix_ms
        });
        let runtime = || {
            let mut builder = Builder::new_current_thread();
            let built = builder.enable_all().start_paused(true).build();
            built.map_err(|e| e.to_string())
        };
        let relay_runtime = runtime()?;
        let config = RelayConfig {
            port: 0,
            lan: false,
            timings: Timings::default(),
        };
        let relay = relay_runtime.block_on(Relay::start(config));
        let relay = Arc::new(relay.map_err(|e| e.to_string())?);
        let mut room = Self {
            people: Vec::new(),
            _relay: relay.clone(),
            relay_runtime,
            idle: 0.0,
        };
        for index in 0..people {
            let runtime = runtime()?;
            let (pipe, theirs) = duplex(1 << 20);
            room.relay_runtime.block_on(async {
                relay.serve(Box::new(WebSocket::server(theirs).await));
            });
            let bytes = Arc::<Bytes>::default();
            let (page, events) = mpsc::unbounded_channel();
            let _ = page.send(PageEvent::Attached);
            let (session, port) = runtime.block_on(async {
                let bytes = bytes.clone();
                let stream = WebSocket::client(Counted { pipe, bytes }).await;
                let control = (index == 0).then(|| relay.clone() as Arc<dyn RelayControl>);
                let born = Instant::now();
                let says = page.clone();
                let page = Arc::new(QuickPage { born, says });
                sit_down(index, Way::Stream(Box::new(stream)), control, page, events)
            });
            room.people.push(Person {
                session,
                port,
                page,
                bytes,
                runtime,
            });
            room.settle();
        }
        room.pass(1.0);
        for person in &room.people {
            let state = person.session.state();
            if !state.connected || state.members.len() != people {
                return Err(format!("{} is not in the room", state.name));
            }
        }
        let idle = (0..100).map(|_| turn(&room.people[0].runtime, async || ()));
        room.idle = median(idle.collect());
        Ok(room)
    }

    pub fn last(&self) -> usize {
        self.people.len() - 1
    }

    fn all_bytes(&self) -> u64 {
        let of = |person: &Person| person.bytes.sent() + person.bytes.received();
        self.people.iter().map(of).sum()
    }

    /// Until nobody has anything left to say. No time passes.
    fn settle(&self) {
        let mut before = None;
        while before != Some(self.all_bytes()) {
            before = Some(self.all_bytes());
            turn(&self.relay_runtime, async || ());
            for person in &self.people {
                turn(&person.runtime, async || ());
            }
        }
    }

    pub fn pass(&self, seconds: f64) {
        self.pass_without(None, seconds);
    }

    fn pass_without(&self, one: Option<usize>, seconds: f64) {
        let time = Duration::from_secs_f64(seconds);
        turn(&self.relay_runtime, async || advance(time).await);
        for (index, person) in self.people.iter().enumerate() {
            if one != Some(index) {
                turn(&person.runtime, async || advance(time).await);
            }
        }
        self.settle();
    }

    /// Something happens that nobody measures.
    pub fn act(&self, who: usize, act: Act) -> u64 {
        let person = &self.people[who];
        let before = person.bytes.sent();
        turn(&person.runtime, async || person.act(act).await);
        self.settle();
        person.bytes.sent() - before
    }

    /// `from` says one message and `to` hears it. Whatever others make of it comes later, and is not in here.
    pub fn say(&self, from: usize, to: usize, act: Act) -> Cost {
        if let Act::Time(seconds) = act {
            self.pass_without(Some(from), seconds);
        }
        let (sender, receiver) = (&self.people[from], &self.people[to]);
        let of_sender = || sender.bytes.sent() + sender.bytes.received();
        let (sent, received) = (of_sender(), receiver.bytes.received());
        let said = turn(&sender.runtime, async || sender.act(act).await);
        let relay = turn(&self.relay_runtime, async || ());
        let heard = turn(&receiver.runtime, async || ());
        let answered = turn(&sender.runtime, async || ());
        let cost = Cost {
            sent: (of_sender() - sent) as f64,
            received: (receiver.bytes.received() - received) as f64,
            sender: said + answered - 2.0 * self.idle,
            relay: relay - self.idle,
            receiver: heard - self.idle,
        };
        self.settle();
        cost
    }
}
