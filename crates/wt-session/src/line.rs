//! The way to the relay. One task has all of it: what waits to be said, what was heard, and the one connection that
//! counts right now. That is a poll and a `send` as in 3.6, or a stream (`docs/FAST.md`).

use std::collections::VecDeque;
use std::future::{Future, pending};
use std::io;
use std::iter::repeat;
use std::pin::Pin;
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{
    CONNECTION, CONTENT_TYPE, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION,
    UPGRADE,
};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep, sleep_until, timeout};
use tracing::{debug, info, warn};
use wt_fast::clock::{Clock, RelayClock, since};
use wt_fast::frames::{Answer, FromRelay, Hello, Refused, guest_side};
use wt_fast::notes::{Answered, HEADER, Numbered, Place};
use wt_fast::websocket::{self, WebSocket};
use wt_ports::{BoxStream, Fatal};
use wt_protocol::text::{cut_utf16, escape_url};
use wt_protocol::{MAX_BODY, MAX_NAME, Msg, PROTOCOL_VERSION, json};

use crate::core::unix_ms;
use crate::http::Http;

/// The relay answers after 25 s at the latest.
const POLL_TIMEOUT: Duration = Duration::from_secs(40);
const RETRY_AFTER: Duration = Duration::from_millis(1500);
/// In 3.6 a message given up is lost, those behind it are not. The original has no limit, but its posts do not wait
/// for each other.
const POST_TIMEOUT: Duration = Duration::from_secs(10);

const OPEN_TIMEOUT: Duration = Duration::from_secs(10);
const WELCOME_TIMEOUT: Duration = Duration::from_secs(5);
/// How long to wait before each try to open a WebSocket. The last one repeats.
const OPEN_AFTER: [Duration; 5] = [
    Duration::ZERO,
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(300),
];
/// After a stream that lasted this long, the waits start again.
const HELD: Duration = Duration::from_secs(120);
const BEAT_EVERY: Duration = Duration::from_secs(15);
/// Messages after which the relay should know that they arrived. It keeps no more than 200.
const BEAT_AFTER: u32 = 50;
/// A stream is dead when a beat is not answered and nothing else arrives either.
const DEAD_AFTER: Duration = Duration::from_secs(5);
/// With no address to poll, we are disconnected after this long without a stream.
const ALONE_AFTER: Duration = Duration::from_secs(5);
/// And after this long someone should know that waiting may not help.
const UNREACHABLE_AFTER: Duration = Duration::from_secs(60);

pub(crate) struct Post {
    pub kind: String,
    pub body: String,
    pub said: Instant,
    /// Dropped with the message, when it was sent, refused or given up.
    pub _done: oneshot::Sender<()>,
}

pub(crate) enum News {
    /// We are in the room, and this was said there. Each has the time of day that the page wants as `receivedAt`.
    Messages(Vec<(Msg, i64)>),
    Failed(String),
    /// We were in the room, there has been no way back for a while, and we go on trying. Once for each time.
    Lost,
    /// Nothing comes after it.
    Fatal(Fatal),
}

/// Who we are and how to get there. At least one of `server` and `streams`.
pub(crate) struct Way {
    pub http: Http,
    pub server: Option<String>,
    pub streams: Option<mpsc::UnboundedReceiver<BoxStream>>,
    pub room: String,
    pub client_id: String,
    pub name: String,
}

/// What the relay speaks.
#[derive(Clone, Copy, PartialEq)]
enum Speaks {
    /// It has not answered yet.
    Unknown,
    Original,
    Fast,
}

pub(crate) struct Line {
    way: Way,
    /// Comes when it is time to join. Messages can be sent before that.
    go: oneshot::Receiver<()>,
    joining: bool,
    posts: mpsc::UnboundedReceiver<Post>,
    news: mpsc::UnboundedSender<News>,
    speaks: Speaks,
    place: Place,
    /// The last of our messages that the relay has. The first in `outbox` is the one after it.
    got: u32,
    outbox: VecDeque<Post>,
    clock: Clock,
    /// WebSockets opened or not since a stream held.
    tries: usize,
    was_in: bool,
    /// With no address to poll: when to say that the room can't be reached.
    unreachable_at: Option<Instant>,
}

type Work<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Waits for it and takes it away. Can be dropped halfway.
async fn finish<T>(work: &mut Option<Work<T>>) -> T {
    let Some(working) = work else {
        return pending().await;
    };
    let result = working.await;
    *work = None;
    result
}

/// The newest one that was handed over.
async fn next_stream(streams: &mut Option<mpsc::UnboundedReceiver<BoxStream>>) -> BoxStream {
    if let Some(open) = streams {
        if let Some(mut stream) = open.recv().await {
            while let Ok(newer) = open.try_recv() {
                stream = newer;
            }
            return stream;
        }
        *streams = None;
    }
    pending().await
}

async fn at(time: Option<Instant>) {
    match time {
        Some(time) => sleep_until(time).await,
        None => pending().await,
    }
}

enum Polled {
    Answer(Vec<Msg>, Option<Answered>),
    Failed(String),
    Fatal(Fatal),
}

enum Sent {
    /// As in 3.6: whatever became of it, it is not sent again.
    Once,
    /// The relay has it, by its number.
    Got,
    Again,
}

impl Line {
    pub fn new(
        way: Way,
        go: oneshot::Receiver<()>,
        posts: mpsc::UnboundedReceiver<Post>,
        news: mpsc::UnboundedSender<News>,
    ) -> Self {
        Self {
            way,
            go,
            joining: false,
            posts,
            news,
            speaks: Speaks::Unknown,
            place: Place::default(),
            got: 0,
            outbox: VecDeque::new(),
            clock: Clock::start(),
            tries: 0,
            was_in: false,
            unreachable_at: None,
        }
    }

    pub async fn run(mut self) {
        let mut stream = self.over_http().await;
        loop {
            stream = match self.over_stream(stream).await {
                Some(newer) => newer,
                None => self.over_http().await,
            };
        }
    }

    fn tell(&self, news: News) {
        let _ = self.news.send(news);
    }

    /// From now on we are in no room. A stream that is refused doesn't change since when.
    fn is_out(&mut self) {
        if self.way.server.is_none() {
            self.unreachable_at = Some(Instant::now() + UNREACHABLE_AFTER);
        }
    }

    async fn give_up(&self, fatal: Fatal) -> ! {
        self.tell(News::Fatal(fatal));
        pending().await
    }

    fn take(&mut self, post: Post) {
        // The original relay says 400 to these, ours would have to close a stream.
        if self.speaks == Speaks::Fast && post.body.len() > MAX_BODY as usize {
            warn!("post {}: too long", post.kind);
        } else {
            self.outbox.push_back(post);
        }
    }

    /// The relay has our messages up to this number. How many were still here.
    fn got(&mut self, got: u32) -> usize {
        let arrived = got.saturating_sub(self.got) as usize;
        let arrived = arrived.min(self.outbox.len());
        self.outbox.drain(..arrived);
        self.got = got;
        arrived
    }

    /// Whether an earlier stay in the room is over: we were away for so long that the others saw us leave. What was
    /// still to be said in it is dropped.
    fn stay(&mut self, visit: u64) -> bool {
        let before = self.place.visit.replace(visit);
        if before == Some(visit) {
            return false;
        }
        (self.place.seen, self.got) = (0, 0);
        if before.is_some() {
            self.outbox.clear();
        }
        before.is_some()
    }

    // ---- Requests ----

    /// Until there is a stream to change to.
    async fn over_http(&mut self) -> BoxStream {
        let (mut polling, mut posting, mut opening) = (None, None, None);
        let (mut poll_after, mut post_after) = (Duration::ZERO, Duration::ZERO);
        let mut numbered = false;
        let stream = loop {
            if self.joining && polling.is_none() {
                polling = Some(self.poll(poll_after));
            }
            if posting.is_none() {
                numbered = self.speaks == Speaks::Fast;
                posting = self.send(post_after);
            }
            if self.speaks == Speaks::Fast && opening.is_none() {
                opening = self.open();
            }
            tokio::select! {
                _ = &mut self.go, if !self.joining => {
                    self.joining = true;
                    self.is_out();
                }
                Some(post) = self.posts.recv() => self.take(post),
                sent = finish(&mut posting) => {
                    post_after = self.sent(sent);
                }
                polled = finish(&mut polling) => {
                    poll_after = Duration::ZERO;
                    match polled {
                        Polled::Answer(messages, note) => {
                            if self.answered(messages, note) {
                                (posting, post_after) = (None, Duration::ZERO);
                            }
                        }
                        Polled::Failed(why) => {
                            self.tell(News::Failed(why));
                            poll_after = RETRY_AFTER;
                        }
                        Polled::Fatal(fatal) => self.give_up(fatal).await,
                    }
                }
                opened = finish(&mut opening) => {
                    self.tries += 1;
                    match opened {
                        Ok(stream) => break stream,
                        Err(why) => debug!("no stream: {why}"),
                    }
                }
                stream = next_stream(&mut self.way.streams), if self.joining => break stream,
                () = at(self.unreachable_at) => {
                    self.unreachable_at = None;
                    // Whoever watches a film with the others doesn't lose it because the relay's computer slept.
                    if !self.was_in {
                        self.give_up(Fatal::Unreachable).await;
                    }
                    self.tell(News::Lost);
                }
            }
        };
        // Without a number, a message is lost if we drop it and it did not arrive, and there twice if we say it again
        // and it did.
        if !numbered && posting.is_some() {
            self.sent(finish(&mut posting).await);
        }
        stream
    }

    /// How long to wait before the next one.
    fn sent(&mut self, sent: Sent) -> Duration {
        match sent {
            Sent::Once => drop(self.outbox.pop_front()),
            Sent::Got => drop(self.got(self.got + 1)),
            Sent::Again => return RETRY_AFTER,
        }
        Duration::ZERO
    }

    /// Whether an earlier stay in the room is over.
    fn answered(&mut self, messages: Vec<Msg>, note: Option<Answered>) -> bool {
        let now = unix_ms();
        let Some(Answered { visit, last, ago }) = note else {
            self.speaks = Speaks::Original;
            let messages = messages.into_iter().map(|msg| (msg, now)).collect();
            self.tell(News::Messages(messages));
            return false;
        };
        self.speaks = Speaks::Fast;
        let left = self.stay(visit);
        self.place.seen = last;
        let said = ago.into_iter().map(|ago| now - i64::from(ago));
        let messages = messages.into_iter().zip(said.chain(repeat(now)));
        self.tell(News::Messages(messages.collect()));
        left
    }

    fn poll(&mut self, after: Duration) -> Work<Polled> {
        let Some(server) = &self.way.server else {
            return Box::pin(async move {
                sleep(after + ALONE_AFTER).await;
                Polled::Failed("no connection to the relay".to_owned())
            });
        };
        let url = format!(
            "{server}/r/{}/poll?id={}&name={}&v={PROTOCOL_VERSION}",
            self.way.room,
            self.way.client_id,
            escape_url(&self.way.name),
        );
        let mut request = self.way.http.get(&url);
        if self.speaks != Speaks::Original {
            self.place.turn += 1;
            request = request.header(HEADER, self.place.to_string());
        }
        Box::pin(async move {
            sleep(after).await;
            poll(request).await
        })
    }

    /// The next message, if there is one and somewhere to send it.
    fn send(&self, after: Duration) -> Option<Work<Sent>> {
        let (post, server) = (self.outbox.front()?, self.way.server.as_ref()?);
        let url = format!(
            "{server}/r/{}/send?id={}",
            self.way.room, self.way.client_id
        );
        let request = self
            .way
            .http
            .post(&url)
            .header(CONTENT_TYPE, "application/json; charset=utf-8")
            .body(post.body.clone());
        let visit = self.place.visit.filter(|_| self.speaks == Speaks::Fast);
        let (kind, said, number) = (post.kind.clone(), post.said, self.got + 1);
        Some(Box::pin(async move {
            sleep(after).await;
            let Some(visit) = visit else {
                if let Err((_, why)) = send(request).await {
                    warn!("post {kind}: {why}");
                }
                return Sent::Once;
            };
            let ago = said.elapsed().as_millis() as u32;
            let note = Numbered { visit, number, ago };
            match send(request.header(HEADER, note.to_string())).await {
                Ok(()) => Sent::Got,
                Err((Some(StatusCode::BAD_REQUEST), why)) => {
                    warn!("post {kind}: {why}");
                    Sent::Got
                }
                Err((_, why)) => {
                    debug!("post {kind}, again soon: {why}");
                    Sent::Again
                }
            }
        }))
    }

    fn open(&self) -> Option<Work<Result<BoxStream, String>>> {
        let url = format!("{}{}", self.way.server.as_ref()?, websocket::PATH);
        let http = self.way.http.clone();
        let after = OPEN_AFTER[self.tries.min(OPEN_AFTER.len() - 1)];
        Some(Box::pin(async move {
            sleep(after).await;
            let opening = timeout(OPEN_TIMEOUT, open(http, url));
            opening
                .await
                .unwrap_or_else(|_| Err("no answer in time".to_owned()))
        }))
    }

    // ---- A stream ----

    /// Until it ends, or a newer one is there to go on with.
    async fn over_stream(&mut self, stream: BoxStream) -> Option<BoxStream> {
        let (mut read, mut write) = guest_side(stream);
        self.place.turn += 1;
        write.hello(&Hello {
            protocol: PROTOCOL_VERSION.to_owned(),
            room: self.way.room.clone(),
            id: self.way.client_id.clone(),
            name: cut_utf16(&self.way.name, MAX_NAME),
            place: self.place,
        });
        let greeted = self.clock.now();
        let greeting = timeout(WELCOME_TIMEOUT, async {
            write.push().await?;
            read.answer().await
        });
        let (visit, got, time) = match greeting.await {
            Ok(Ok(Answer::Welcome { visit, got, time })) => (visit, got, time),
            Ok(Ok(Answer::Refused(why))) => {
                self.refused(why).await;
                return None;
            }
            Ok(Err(e)) => {
                debug!("no welcome: {e}");
                return None;
            }
            Err(_) => {
                debug!("no welcome in time");
                return None;
            }
        };
        info!("the stream is open");
        self.was_in = true;
        let mut relay = RelayClock::default();
        relay.answered(greeted, time, self.clock.now());
        self.speaks = Speaks::Fast;
        self.stay(visit);
        self.got(got);
        self.tell(News::Messages(Vec::new()));

        let start = Instant::now();
        // Of the outbox, how many went out here. Then messages since our last beat, and beats without an answer.
        let (mut told, mut heard, mut asked) = (0, 0, 0u32);
        let mut beat_at = start + BEAT_EVERY;
        let mut dead_at = start;
        let end = loop {
            let now = Instant::now();
            let mut beat = heard >= BEAT_AFTER || now >= beat_at;
            for post in self.outbox.iter().skip(told) {
                write.say(relay.there(self.clock.at(post.said)), &post.body);
                beat = true;
            }
            told = self.outbox.len();
            if beat {
                write.beat(self.place.seen, self.clock.at(now));
                if asked == 0 {
                    dead_at = now + DEAD_AFTER;
                }
                (heard, asked, beat_at) = (0, asked + 1, now + BEAT_EVERY);
            }
            let next = tokio::select! {
                pushed = write.push(), if !write.is_idle() => match pushed {
                    Ok(()) => continue,
                    Err(e) => break e,
                },
                Some(post) = self.posts.recv() => {
                    self.take(post);
                    continue;
                }
                () = sleep_until(beat_at) => continue,
                () = sleep_until(dead_at), if asked > 0 => break io::ErrorKind::TimedOut.into(),
                newer = next_stream(&mut self.way.streams) => {
                    self.is_out();
                    return Some(newer);
                }
                next = read.next() => match next {
                    Ok(next) => next,
                    Err(e) => break e,
                },
            };
            dead_at = Instant::now() + DEAD_AFTER;
            match next {
                FromRelay::Beat { got, clock, time } => {
                    asked = asked.saturating_sub(1);
                    relay.answered(clock, time, self.clock.now());
                    told = told.saturating_sub(self.got(got));
                }
                FromRelay::Message { said, text } => {
                    self.place.seen += 1;
                    heard += 1;
                    let ago = since(relay.there(self.clock.now()), said);
                    match json::parse_msg(&text) {
                        Ok(Some(msg)) => {
                            let said = unix_ms() - i64::from(ago);
                            self.tell(News::Messages(vec![(msg, said)]));
                        }
                        _ => warn!("message from the room dropped: unreadable"),
                    }
                }
            }
        };
        info!("the stream ended: {end}");
        self.is_out();
        if start.elapsed() >= HELD {
            self.tries = 0;
        }
        None
    }

    async fn refused(&self, why: Refused) {
        debug!(?why, "refused");
        let fatal = match why {
            Refused::Full => Fatal::RoomFull,
            Refused::Version(host) => Fatal::Version { host },
            Refused::Busy | Refused::Late => return,
        };
        // Otherwise a poll will say so.
        if self.way.server.is_none() {
            self.give_up(fatal).await;
        }
    }
}

async fn poll(request: reqwest::RequestBuilder) -> Polled {
    let answer = timeout(POLL_TIMEOUT, async {
        let answer = request.send().await?;
        let status = answer.status();
        let note = answer.headers().get(HEADER);
        let note = note.and_then(|note| Answered::read(note.to_str().ok()?));
        Ok((status, note, answer.text().await?))
    });
    match answer.await {
        Err(_) => Polled::Failed("no answer in time".to_owned()),
        Ok(Err(e)) => Polled::Failed(reason(e)),
        Ok(Ok((StatusCode::CONFLICT, _, body))) => Polled::Fatal(Fatal::Version {
            host: body.trim().to_owned(),
        }),
        Ok(Ok((StatusCode::FORBIDDEN, _, body))) if body.contains("plein") => {
            Polled::Fatal(Fatal::RoomFull)
        }
        Ok(Ok((status, ..))) if !status.is_success() => Polled::Failed(status.to_string()),
        Ok(Ok((_, note, body))) => match json::parse_msgs(&body) {
            Ok(messages) => Polled::Answer(messages, note),
            Err(e) => Polled::Failed(e.to_string()),
        },
    }
}

/// An error has the relay's answer, if there was one, and the reason in words.
async fn send(request: reqwest::RequestBuilder) -> Result<(), (Option<StatusCode>, String)> {
    let sending = timeout(POST_TIMEOUT, async {
        let answer = request.send().await?;
        let status = answer.status();
        // Read to the end, or the connection cannot be used again.
        answer.bytes().await?;
        Ok(status)
    });
    match sending.await {
        Ok(Ok(status)) if status.is_success() => Ok(()),
        Ok(Ok(status)) => Err((Some(status), status.to_string())),
        Ok(Err(e)) => Err((None, reason(e))),
        Err(_) => Err((None, "no answer in time".to_owned())),
    }
}

/// A WebSocket handshake. That the relay is ours is known by then.
async fn open(http: Http, url: String) -> Result<BoxStream, String> {
    let key = websocket::generate_key();
    let request = http
        .get(&url)
        .header(HEADER, wt_fast::VERSION.to_string())
        .header(CONNECTION, "Upgrade")
        .header(UPGRADE, "websocket")
        .header(SEC_WEBSOCKET_VERSION, "13")
        .header(SEC_WEBSOCKET_KEY, &key);
    let answer = request.send().await.map_err(reason)?;
    let accept = answer.headers().get(SEC_WEBSOCKET_ACCEPT);
    if answer.status() != StatusCode::SWITCHING_PROTOCOLS
        || accept.is_none_or(|accept| accept != &websocket::derive_accept_key(key.as_bytes()))
    {
        return Err(answer.status().to_string());
    }
    let stream = answer.upgrade().await.map_err(reason)?;
    Ok(Box::new(WebSocket::client(stream).await))
}

/// Without the address, which holds our client id.
fn reason(e: reqwest::Error) -> String {
    let e = e.without_url();
    let mut text = e.to_string();
    let mut cause = std::error::Error::source(&e);
    while let Some(e) = cause {
        text = format!("{text}: {e}");
        cause = e.source();
    }
    text
}
