//! What every part of a session shares: its state, its two ordered queues, its tasks, and its loop.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::task::{Context, Waker};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use reqwest::StatusCode;
use reqwest::header::CONTENT_TYPE;
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{Instant, sleep, timeout};
use tracing::{debug, info, warn};
use wt_i18n::Texts;
use wt_ports::{
    Fatal, Page, PageError, PageEvent, RelayControl, RoomPort, RoomState, RoulettePort,
    SessionEvent,
};
use wt_protocol::text::{escape_url, sort_names};
use wt_protocol::{Msg, PROTOCOL_VERSION, Value, json, page, room};

use crate::SessionConfig;
use crate::health::Torrent;
use crate::http::Http;
use crate::subtitles::Shared;
use crate::waiting::{WaitTurn, Waiting};

/// The relay answers after 25 s at the latest.
const POLL_TIMEOUT: Duration = Duration::from_secs(40);
const RETRY_AFTER: Duration = Duration::from_millis(1500);
const NEED_SYNC_AFTER: Duration = Duration::from_millis(300);
const SYNC_EVERY: Duration = Duration::from_secs(5);
/// A message given up is lost, those behind it are not. The original has no limit, but its posts do not wait for
/// each other.
const POST_TIMEOUT: Duration = Duration::from_secs(10);

/// Why a message was dropped. The original drops one when reading it throws.
#[derive(Debug)]
pub(crate) struct Unreadable;

impl<E: std::error::Error> From<E> for Unreadable {
    fn from(_: E) -> Self {
        Unreadable
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub connected: bool,
    pub admin: bool,
    pub stremio_down: bool,
    pub members: Vec<String>,
    pub my_shell: Option<String>,
    pub shells: BTreeMap<String, String>,
    pub shell_warned: HashSet<String>,
    pub last_chat: Option<Instant>,
    pub gif_search: Option<AbortHandle>,
    /// Film → name → rating.
    pub ratings: HashMap<String, HashMap<String, f64>>,
    pub slow_shown: HashMap<String, Instant>,
    pub torrent: Torrent,
    pub waiting: Waiting,
    pub subtitle: Option<Shared>,
    /// The last `open` of the room, and its last `wait` or `go`, until our page has heard them.
    unheard: Vec<Said>,
    said: i64,
}

/// What our page must hear, also when it is away.
#[derive(Clone)]
struct Said {
    number: i64,
    is_open: bool,
    js: String,
    /// Already in the queue to be said again.
    again: bool,
}

struct Post {
    kind: String,
    body: String,
    done: oneshot::Sender<()>,
}

enum PageCall {
    Eval {
        js: String,
        reply: oneshot::Sender<Result<Value, PageError>>,
    },
    Say(Said),
    /// By the time it is its turn, the page may have heard it, or the room have said something newer.
    SayAgain(i64),
}

enum Polled {
    Messages(Vec<Msg>),
    Failed(String),
    Fatal(Fatal),
}
type NextPoll = Pin<Box<dyn Future<Output = Polled> + Send>>;

pub(crate) struct Core {
    pub room: String,
    pub name: String,
    pub is_host: bool,
    pub texts: Texts,
    pub gif_server: Option<String>,
    pub streaming_server: String,
    pub http: Http,
    pub relay: Option<Arc<dyn RelayControl>>,
    pub wait_turn: tokio::sync::Mutex<WaitTurn>,
    poll_url: String,
    state: Mutex<State>,
    events: mpsc::UnboundedSender<SessionEvent>,
    posts: mpsc::UnboundedSender<Post>,
    long_posts: mpsc::UnboundedSender<Post>,
    calls: mpsc::UnboundedSender<PageCall>,
    roulette: OnceLock<Arc<dyn RoulettePort>>,
    pub runtime: Handle,
    /// `None` once the session is over.
    tasks: Mutex<Option<JoinSet<()>>>,
}

impl Core {
    pub fn start(
        config: SessionConfig,
        stremio: Arc<dyn Page>,
        page_events: mpsc::UnboundedReceiver<PageEvent>,
        roulette: wt_ports::RouletteFactory,
    ) -> (Arc<Core>, mpsc::UnboundedReceiver<SessionEvent>) {
        let client_id = config.client_id.unwrap_or_else(random_client_id);
        if let Some(relay) = &config.relay {
            relay.set_host_id(&client_id);
        }
        let http = Http::new();
        let base = format!("{}/r/{}", config.server, config.room);
        let (events, session_events) = mpsc::unbounded_channel();
        let (posts, post_queue) = mpsc::unbounded_channel();
        let (long_posts, long_queue) = mpsc::unbounded_channel();
        let (calls, call_queue) = mpsc::unbounded_channel();
        let core = Arc::new(Core {
            poll_url: format!(
                "{base}/poll?id={client_id}&name={}&v={PROTOCOL_VERSION}",
                escape_url(&config.name)
            ),
            room: config.room,
            name: config.name,
            is_host: config.relay.is_some(),
            texts: config.texts,
            gif_server: config.gif_server,
            streaming_server: config.streaming_server,
            http: http.clone(),
            relay: config.relay,
            wait_turn: Default::default(),
            state: Mutex::new(State {
                // A page can outlive a room, and must not take the next one's for something it has heard.
                said: rand::random::<u32>().into(),
                ..Default::default()
            }),
            events,
            posts,
            long_posts,
            calls,
            roulette: OnceLock::new(),
            runtime: Handle::current(),
            tasks: Mutex::new(Some(JoinSet::new())),
        });
        let port = Port {
            core: Arc::downgrade(&core),
            name: core.name.clone(),
        };
        let _ = core.roulette.set(roulette(Arc::new(port)));
        let send_url = format!("{base}/send?id={client_id}");
        core.begin(send_posts(http.clone(), send_url.clone(), post_queue));
        core.begin(send_posts(http, send_url, long_queue));
        core.begin(core.clone().call_page(stremio, call_queue));
        core.begin(core.clone().run(page_events));
        (core, session_events)
    }

    // ---- Helpers for every part ----

    /// Never held while calling anything else here: [`Core::begin`] may need it.
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// Runs `work` at once up to its first wait and the rest in a task, like a C# async method nobody awaits.
    /// What it queues before that wait therefore stays ahead of what the caller queues next, which matters:
    /// a wait must read the page's state before the page is told to open something else.
    pub fn begin(&self, work: impl Future<Output = ()> + Send + 'static) -> Option<AbortHandle> {
        let _context = self.runtime.enter();
        let mut work = Box::pin(work);
        {
            // Unconstrained: tokio's fairness budget would otherwise make a free lock wait in a long batch.
            let first = pin!(tokio::task::unconstrained(work.as_mut()));
            let mut nobody = Context::from_waker(Waker::noop());
            if first.poll(&mut nobody).is_ready() {
                return None;
            }
        }
        let mut tasks = self.tasks.lock().unwrap();
        let tasks = tasks.as_mut()?;
        while tasks.try_join_next().is_some() {}
        Some(tasks.spawn_on(work, &self.runtime))
    }

    pub fn close(&self) {
        let tasks = self.tasks.lock().unwrap().take();
        drop(tasks);
    }

    /// Queues a message for the room. The receiver ends when it was sent, refused or given up.
    pub fn post(&self, msg: &Msg) -> oneshot::Receiver<()> {
        self.queue(&self.posts, msg)
    }

    /// The same beside the others, which do not wait for it: for what is long and in no hurry.
    pub fn post_long(&self, msg: &Msg) -> oneshot::Receiver<()> {
        self.queue(&self.long_posts, msg)
    }

    fn queue(&self, posts: &mpsc::UnboundedSender<Post>, msg: &Msg) -> oneshot::Receiver<()> {
        let (done, sent) = oneshot::channel();
        let kind = msg.kind().unwrap_or("?").to_owned();
        match json::write_msg(msg) {
            Ok(body) => {
                let _ = posts.send(Post { kind, body, done });
            }
            Err(e) => warn!("post {kind}: {e}"),
        }
        sent
    }

    /// Everything for the page goes through one queue, questions included, so an answer always reflects
    /// what was sent before the question.
    pub fn eval(&self, js: String) -> oneshot::Receiver<Result<Value, PageError>> {
        let (reply, answer) = oneshot::channel();
        let _ = self.calls.send(PageCall::Eval { js, reply });
        answer
    }

    pub fn to_page(&self, msg: &Msg) {
        match page::deliver(msg) {
            Ok(js) => drop(self.eval(js)),
            Err(e) => warn!("message for the page: {e}"),
        }
    }

    /// The page can be away for a moment, or Stremio be closed. What the room says meanwhile about the film is made good by
    /// the next `sync`, but nothing says again which film it is, or that the wait for someone is over. So those are said
    /// until they are heard.
    pub fn surely_to_page(&self, msg: &Msg) {
        let is_open = msg.kind() == Some("open");
        let mut st = self.state();
        st.said += 1;
        let number = st.said;
        // For the page: it may hear this twice, see `call_page`.
        let js = match page::deliver(&msg.clone().with("said", number)) {
            Ok(js) => js,
            Err(e) => return warn!("message for the page: {e}"),
        };
        #[rustfmt::skip]
        let said = Said { number, is_open, js, again: false };
        st.unheard.retain(|last| last.is_open != is_open);
        st.unheard.push(said.clone());
        // Before anybody else can say something newer, so that the page hears that one last.
        let _ = self.calls.send(PageCall::Say(said));
    }

    /// Once in the queue is enough, however often the page comes back before its turn.
    fn say_again(&self, number: i64) {
        let mut st = self.state();
        if let Some(last) = st.unheard.iter_mut().find(|last| last.number == number)
            && !std::mem::replace(&mut last.again, true)
        {
            let _ = self.calls.send(PageCall::SayAgain(number));
        }
    }

    async fn call_page(
        self: Arc<Self>,
        stremio: Arc<dyn Page>,
        mut queue: mpsc::UnboundedReceiver<PageCall>,
    ) {
        let eval = async |js: &str| {
            let answer = stremio.eval(js).await;
            if let Err(e) = &answer {
                debug!("page: {e}");
            }
            answer
        };
        while let Some(call) = queue.recv().await {
            let said = match call {
                PageCall::Eval { js, reply } => {
                    let _ = reply.send(eval(&js).await);
                    continue;
                }
                PageCall::Say(said) => said,
                PageCall::SayAgain(number) => {
                    let mut st = self.state();
                    let mut unheard = st.unheard.iter_mut();
                    let Some(last) = unheard.find(|last| last.number == number) else {
                        continue;
                    };
                    last.again = false;
                    last.clone()
                }
            };
            match eval(&said.js).await {
                // Again once it is attached.
                Err(PageError::Detached) => {}
                // It hangs. Whether it goes on and hears this, or never does, only an answer tells.
                Err(PageError::Timeout) => self.say_again(said.number),
                Ok(_) | Err(PageError::Script(_)) => {
                    let unheard = &mut self.state().unheard;
                    unheard.retain(|last| last.number != said.number);
                }
            }
        }
    }

    pub async fn page_state(&self) -> Option<Msg> {
        let state = self.eval("window.__wt && window.__wt.state()".to_owned());
        match state.await {
            Ok(Ok(Value::Obj(state))) => Some(state),
            _ => None,
        }
    }

    pub fn emit(&self, event: SessionEvent) {
        let _ = self.events.send(event);
    }

    pub fn changed(&self) {
        self.emit(SessionEvent::State);
    }

    pub fn roulette(&self) -> &dyn RoulettePort {
        &**self
            .roulette
            .get()
            .expect("set before the session's loop starts")
    }

    pub fn push_status(&self) {
        let status = {
            let st = self.state();
            page::status(
                &self.room,
                st.connected,
                &st.members,
                st.admin,
                self.is_host,
            )
        };
        self.to_page(&status);
        self.changed();
    }

    pub fn snapshot(&self) -> RoomState {
        let st = self.state();
        let mut loading = st.waiting.loading();
        sort_names(&mut loading);
        let mut not_waited: Vec<String> = st.waiting.not_waited.iter().cloned().collect();
        sort_names(&mut not_waited);
        let mut shells = st.shells.clone();
        if let Some(mine) = &st.my_shell {
            shells.insert(self.name.clone(), mine.clone());
        }
        RoomState {
            room: self.room.clone(),
            name: self.name.clone(),
            is_host: self.is_host,
            connected: st.connected,
            admin: st.admin,
            stremio_down: st.stremio_down,
            members: st.members.clone(),
            shells,
            loading,
            not_waited,
        }
    }

    // ---- The loop: one thing at a time, from the page or from the room ----

    async fn run(self: Arc<Self>, mut page_events: mpsc::UnboundedReceiver<PageEvent>) {
        let mut joined = false;
        let mut next: NextPoll = Box::pin(std::future::pending());
        loop {
            tokio::select! {
                Some(event) = page_events.recv() => match event {
                    PageEvent::Attached if !joined => {
                        joined = true;
                        self.push_status();
                        next = Box::pin(self.clone().join());
                    }
                    PageEvent::Attached => {
                        self.push_status();
                        let unheard: Vec<_> = self.state().unheard.iter().map(|last| last.number).collect();
                        for number in unheard {
                            self.say_again(number);
                        }
                        self.remind_page_of_subtitle();
                        self.stremio_back();
                    }
                    PageEvent::Detached { closed } => {
                        info!(closed, "link to Stremio lost");
                        if closed && joined {
                            self.stremio_closed();
                        }
                    }
                    PageEvent::Message(msg) => {
                        if self.on_page(msg).is_err() {
                            warn!("message from the page dropped: unreadable");
                        }
                    }
                },
                polled = &mut next => {
                    let wait = match polled {
                        Polled::Messages(messages) => {
                            self.on_answer(messages);
                            Duration::ZERO
                        }
                        Polled::Failed(why) => {
                            warn!("room: {why}");
                            self.state().connected = false;
                            self.push_status();
                            RETRY_AFTER
                        }
                        Polled::Fatal(fatal) => {
                            self.state().connected = false;
                            self.emit(SessionEvent::Fatal(fatal));
                            // Last: it ends this task too.
                            self.close();
                            return;
                        }
                    };
                    let core = self.clone();
                    next = Box::pin(async move {
                        if !wait.is_zero() {
                            sleep(wait).await;
                        }
                        core.poll().await
                    });
                }
            }
        }
    }

    async fn join(self: Arc<Self>) -> Polled {
        self.read_my_shell().await;
        self.begin(self.clone().watch_download());
        if self.is_host {
            self.begin(self.clone().keep_in_sync());
        }
        self.poll().await
    }

    async fn poll(&self) -> Polled {
        let answer = timeout(POLL_TIMEOUT, async {
            let answer = self.http.get(&self.poll_url).send().await?;
            let status = answer.status();
            Ok((status, answer.text().await?))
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
            Ok(Ok((_, body))) => match json::parse_msgs(&body) {
                Ok(messages) => Polled::Messages(messages),
                Err(e) => Polled::Failed(e.to_string()),
            },
        }
    }

    fn on_answer(self: &Arc<Self>, messages: Vec<Msg>) {
        let was_connected = std::mem::replace(&mut self.state().connected, true);
        if !was_connected {
            info!("connected to the room");
            self.announce_shell();
            self.push_status();
            if !self.is_host {
                let core = self.clone();
                self.begin(async move {
                    sleep(NEED_SYNC_AFTER).await;
                    core.post(&room::need_sync());
                });
            }
        }
        for msg in messages {
            if self.on_room(msg).is_err() {
                warn!("message from the room dropped: unreadable");
            }
        }
    }

    // ---- Playback position ----

    async fn keep_in_sync(self: Arc<Self>) {
        loop {
            sleep(SYNC_EVERY).await;
            if self.state().connected {
                self.send_sync(false).await;
            }
        }
    }

    pub async fn send_sync(&self, force: bool) {
        if let Some(state) = self.page_state().await {
            let _ = self.post(&room::sync(state, force)).await;
        }
    }

    // ---- Stremio closing and coming back. Finding it again is the link's job. ----

    fn stremio_closed(self: &Arc<Self>) {
        if std::mem::replace(&mut self.state().stremio_down, true) {
            return;
        }
        let notice = self.texts.t("⚠ Mon Stremio s'est fermé, je le relance…");
        self.send_chat(&notice, None);
        self.changed();
    }

    fn stremio_back(self: &Arc<Self>) {
        if !std::mem::replace(&mut self.state().stremio_down, false) {
            return;
        }
        let notice = self.texts.t("✓ Mon Stremio est relancé, je reprends.");
        self.send_chat(&notice, None);
        if !self.is_host {
            self.post(&room::need_sync());
        }
        self.changed();
    }
}

/// One at a time, so a message never overtakes another. The original posts them side by side.
async fn send_posts(http: Http, url: String, mut queue: mpsc::UnboundedReceiver<Post>) {
    while let Some(post) = queue.recv().await {
        let kind = post.kind;
        let sending = async {
            let answer = http
                .post(&url)
                .header(CONTENT_TYPE, "application/json; charset=utf-8")
                .body(post.body)
                .send()
                .await?;
            let status = answer.status();
            // Read to the end, or the connection cannot be used again.
            answer.bytes().await?;
            Ok(status)
        };
        match timeout(POST_TIMEOUT, sending).await {
            Ok(Ok(status)) if status.is_success() => {}
            Ok(Ok(status)) => warn!("post {kind}: {status}"),
            Ok(Err(e)) => warn!("post {kind}: {}", reason(e)),
            Err(_) => warn!("post {kind}: no answer in time"),
        }
        let _ = post.done.send(());
    }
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

/// `Guid.NewGuid().ToString("N").Substring(0, 16)`: the 13th digit is the GUID's version, always 4.
fn random_client_id() -> String {
    let random: u64 = rand::random();
    format!("{:016x}", random & !0xf000 | 0x4000)
}

pub(crate) fn unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// What the roulette sees of the session. Weak: the session owns the roulette, which owns this.
struct Port {
    core: Weak<Core>,
    name: String,
}

#[async_trait]
impl RoomPort for Port {
    fn is_host(&self) -> bool {
        self.core.upgrade().is_some_and(|core| core.is_host)
    }

    fn my_name(&self) -> String {
        self.name.clone()
    }

    fn members(&self) -> Vec<String> {
        self.core
            .upgrade()
            .map_or_else(Vec::new, |core| core.state().members.clone())
    }

    fn post(&self, msg: Msg) {
        if let Some(core) = self.core.upgrade() {
            core.post(&msg);
        }
    }

    fn to_page(&self, msg: Msg) {
        if let Some(core) = self.core.upgrade() {
            core.to_page(&msg);
        }
    }

    async fn eval(&self, js: &str) -> Result<Value, PageError> {
        let answer = self
            .core
            .upgrade()
            .ok_or(PageError::Detached)?
            .eval(js.to_owned());
        answer.await.unwrap_or(Err(PageError::Detached))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawn_client_id_looks_like_the_start_of_a_guid() {
        let id = random_client_id();
        assert_eq!(id.len(), 16);
        assert!(id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
        assert_eq!(&id[12..13], "4");
        assert_ne!(id, random_client_id());
    }
}
