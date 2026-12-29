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
use wt_fast::notes::{Answered, HEADER, Numbered, Place, in_address};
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

impl Post {
    /// A replay on another connection can still be a pause, but not a clock agreement.
    fn without_clock(&mut self) -> bool {
        if self.kind == "rs-clock" {
            return false;
        }
        if self.body.contains(r#""rsClock":"#)
            && let Ok(Some(mut msg)) = json::parse_msg(&self.body)
            && msg.contains("rsClock")
        {
            msg.remove("rsClock");
            self.body = json::write_msg(&msg).expect("already written");
        }
        true
    }
}

/// When a message was said, by the time of day here.
#[derive(Clone, Copy)]
pub(crate) struct When {
    pub at: i64,
    /// False if that is not all: nobody told us how long it was on its way.
    pub known: bool,
}

impl When {
    /// So many milliseconds ago.
    fn ago(ms: u32) -> Self {
        let at = unix_ms() - i64::from(ms);
        Self { at, known: true }
    }
}

pub(crate) enum News {
    Clock(Option<crate::meeting::Trip>),
    /// We are in the room, and this was said there.
    Messages(Vec<(Msg, When)>),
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
    /// What is long and can be asked for again. Without numbers it travels beside the others, which do not wait for it.
    long: mpsc::UnboundedReceiver<Post>,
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
    /// As in 3.6.
    Answer(Vec<Msg>),
    /// From a relay of ours: with how long ago each was said.
    Numbered {
        visit: u64,
        last: u32,
        messages: Vec<(Msg, u32)>,
    },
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
        long: mpsc::UnboundedReceiver<Post>,
        news: mpsc::UnboundedSender<News>,
    ) -> Self {
        Self {
            way,
            go,
            joining: false,
            posts,
            long,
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
            let next = self.over_stream(stream).await;
            self.tell(News::Clock(None));
            stream = match next {
                Some(newer) => newer,
                None => self.over_http().await,
            };
        }
    }

    fn answered(&self, relay: &mut RelayClock, sent: u32, there: u32) {
        let now = self.clock.now();
        relay.answered(sent, there, now);
        self.tell(News::Clock(relay.best_rtt().map(|best| {
            crate::meeting::Trip {
                best,
                latest: since(now, sent),
            }
        })));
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

    /// The original relay says 400 to these, ours would have to close a stream. Not while a message without a number
    /// is on its way: the first one has to stay.
    fn drop_too_long(&mut self) {
        self.outbox.retain(|post| {
            let fits = post.body.len() <= MAX_BODY as usize;
            if !fits {
                warn!("post {}: too long", post.kind);
            }
            fits
        });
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
        // Lost when a stream takes over: whoever needs it asks again.
        let mut beside: Option<Work<()>> = None;
        let (mut poll_after, mut post_after) = (Duration::ZERO, Duration::ZERO);
        let mut numbered = false;
        let stream = loop {
            if self.joining && polling.is_none() {
                polling = Some(self.poll(poll_after));
            }
            if posting.is_none() {
                numbered = self.speaks == Speaks::Fast;
                if numbered {
                    self.drop_too_long();
                }
                // Until resuming, keep the numbers of posts already sent on the dead stream.
                while self.outbox.front_mut().is_some_and(|p| !p.without_clock()) {
                    self.outbox.pop_front();
                    if numbered {
                        self.got += 1;
                    }
                }
                posting = self
                    .outbox
                    .front()
                    .and_then(|post| self.send(post, post_after));
            }
            if self.speaks == Speaks::Fast && opening.is_none() {
                opening = self.open();
            }
            tokio::select! {
                _ = &mut self.go, if !self.joining => {
                    self.joining = true;
                    self.is_out();
                }
                Some(post) = self.posts.recv() => self.outbox.push_back(post),
                Some(post) = self.long.recv(), if beside.is_none() => match self.speaks {
                    Speaks::Fast => self.outbox.push_back(post),
                    _ => beside = self.send(&post, Duration::ZERO).map(|sending| -> Work<()> {
                        Box::pin(async move { drop((sending.await, post)) })
                    }),
                },
                () = finish(&mut beside) => {}
                sent = finish(&mut posting) => {
                    post_after = self.sent(sent);
                }
                polled = finish(&mut polling) => {
                    poll_after = Duration::ZERO;
                    match polled {
                        Polled::Answer(messages) => {
                            self.speaks = Speaks::Original;
                            let now = When {
                                at: unix_ms(),
                                known: false,
                            };
                            let messages = messages.into_iter().map(|msg| (msg, now)).collect();
                            self.tell(News::Messages(messages));
                        }
                        Polled::Numbered { visit, last, messages } => {
                            self.speaks = Speaks::Fast;
                            if self.stay(visit) {
                                (posting, post_after) = (None, Duration::ZERO);
                            }
                            self.place.seen = last;
                            // As old as it was when the relay wrote the answer. Nobody knows how long that was on its way.
                            let said = |(msg, ago)| (msg, When { known: false, ..When::ago(ago) });
                            self.tell(News::Messages(messages.into_iter().map(said).collect()));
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

    fn poll(&mut self, after: Duration) -> Work<Polled> {
        let Some(server) = &self.way.server else {
            return Box::pin(async move {
                sleep(after + ALONE_AFTER).await;
                Polled::Failed("no connection to the relay".to_owned())
            });
        };
        let mut url = format!(
            "{server}/r/{}/poll?id={}&name={}&v={PROTOCOL_VERSION}",
            self.way.room,
            self.way.client_id,
            escape_url(&self.way.name),
        );
        if self.speaks != Speaks::Original {
            self.place.turn += 1;
        }
        if self.speaks == Speaks::Fast {
            url += &in_address(&self.place);
        }
        let mut request = self.way.http.get(&url);
        if self.speaks == Speaks::Unknown {
            request = request.header(HEADER, self.place.to_string());
        }
        Box::pin(async move {
            sleep(after).await;
            poll(request).await
        })
    }

    /// None when there is nowhere to send it.
    fn send(&self, post: &Post, after: Duration) -> Option<Work<Sent>> {
        let server = self.way.server.as_ref()?;
        let url = format!(
            "{server}/r/{}/send?id={}",
            self.way.room, self.way.client_id
        );
        let (http, body) = (self.way.http.clone(), post.body.clone());
        let request = move |url: &str| {
            http.post(url)
                .header(CONTENT_TYPE, "application/json; charset=utf-8")
                .body(body)
        };
        let visit = self.place.visit.filter(|_| self.speaks == Speaks::Fast);
        let (kind, said, number) = (post.kind.clone(), post.said, self.got + 1);
        Some(Box::pin(async move {
            sleep(after).await;
            let Some(visit) = visit else {
                if let Err((_, why)) = send(request(&url)).await {
                    warn!("post {kind}: {why}");
                }
                return Sent::Once;
            };
            let ago = said.elapsed().as_millis() as u32;
            let note = Numbered { visit, number, ago };
            match send(request(&(url + &in_address(&note)))).await {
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
            place: Place {
                version: wt_fast::frames::VERSION,
                ..self.place
            },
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
        self.answered(&mut relay, greeted, time);
        self.speaks = Speaks::Fast;
        self.stay(visit);
        self.got(got);
        self.outbox.retain_mut(Post::without_clock);
        let mut together = false;
        self.tell(News::Messages(Vec::new()));

        let start = Instant::now();
        // Of the outbox, how many went out here. Then messages since our last beat, and beats without an answer.
        let (mut told, mut heard, mut asked) = (0, 0, 0u32);
        let mut beat_at = start + BEAT_EVERY;
        let mut dead_at = start;
        let end = loop {
            let now = Instant::now();
            let mut beat = heard >= BEAT_AFTER || now >= beat_at;
            self.drop_too_long();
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
                Some(mut post) = self.posts.recv() => {
                    if together || post.without_clock() { self.outbox.push_back(post); }
                    continue;
                }
                Some(post) = self.long.recv() => {
                    self.outbox.push_back(post);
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
                    self.answered(&mut relay, clock, time);
                    told = told.saturating_sub(self.got(got));
                }
                FromRelay::Message { said, text } => {
                    self.place.seen += 1;
                    heard += 1;
                    let ago = since(relay.there(self.clock.now()), said);
                    if let Some(msg) = readable(&text) {
                        if wt_fast::host::HostIs::read(&msg).is_some() {
                            together = msg.flag("rsClock");
                        }
                        self.tell(News::Messages(vec![(msg, When::ago(ago))]));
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
        // It is the same relay as at the address, which may be out of reach.
        self.give_up(fatal).await;
    }
}

async fn poll(request: reqwest::RequestBuilder) -> Polled {
    let answer = timeout(POLL_TIMEOUT, async {
        let answer = request.send().await?;
        Ok((answer.status(), answer.text().await?))
    });
    match answer.await {
        Err(_) => Polled::Failed("no answer in time".to_owned()),
        Ok(Err(e)) => Polled::Failed(reason(e)),
        Ok(Ok((StatusCode::CONFLICT, body))) => Polled::Fatal(Fatal::Version {
            host: body.trim().to_owned(),
        }),
        Ok(Ok((StatusCode::FORBIDDEN, body))) if body.contains("plein") => {
            Polled::Fatal(Fatal::RoomFull)
        }
        Ok(Ok((status, _))) if !status.is_success() => Polled::Failed(status.to_string()),
        Ok(Ok((_, body))) => numbered(&body).unwrap_or_else(|| match json::parse_msgs(&body) {
            Ok(messages) => Polled::Answer(messages),
            Err(e) => Polled::Failed(e.to_string()),
        }),
    }
}

/// None when it is an answer of 3.6, which is an array.
fn numbered(body: &str) -> Option<Polled> {
    let mut lines = body.split('\n');
    let Answered { visit, last, ago } = Answered::read(lines.next()?)?;
    let messages = lines
        .zip(ago.into_iter().chain(repeat(0)))
        .filter_map(|(text, ago)| Some((readable(text)?, ago)))
        .collect();
    Some(Polled::Numbered {
        visit,
        last,
        messages,
    })
}

/// One that cannot be read is no reason to ask for it again.
fn readable(text: &str) -> Option<Msg> {
    let msg = json::parse_msg(text).ok().flatten();
    if msg.is_none() {
        warn!("message from the room dropped: unreadable");
    }
    msg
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
