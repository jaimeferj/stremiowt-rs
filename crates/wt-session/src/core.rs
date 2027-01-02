//! What every part of a session shares: its state, its two ordered queues, its tasks, and its loop.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::task::{Context, Waker};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use tokio::runtime::Handle;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{Instant, sleep};
use tracing::{debug, info, warn};
use wt_i18n::Texts;
use wt_ports::{
    Page, PageError, PageEvent, RelayControl, RoomPort, RoomState, RoulettePort, SessionEvent,
};
use wt_protocol::text::sort_names;
use wt_protocol::{MAX_CLIENTS_PER_ROOM, Msg, Value, json, page, room};

use crate::SessionConfig;
use crate::health::Torrent;
use crate::http::Http;
use crate::line::{Line, News, Post, Way, When};
use crate::ping::Pinger;
use crate::role::Passing;
use crate::subtitles::Shared;
use crate::waiting::{WaitTurn, Waiting};

const NEED_SYNC_AFTER: Duration = Duration::from_millis(300);
const SYNC_EVERY: Duration = Duration::from_secs(5);
/// Bytes of messages that may wait for the page. Someone in the room may say more than it can take, and the rest of the
/// evening it would only fall further behind.
const PAGE_SPACE: usize = 16 * 1024 * 1024;
/// Answers to `need-sync` that may wait for the page. Everyone hears each of them, so whoever asks beyond that shares one.
const SYNCS_ASKED: usize = MAX_CLIENTS_PER_ROOM;
const LOST: &str = "Plus de connexion au salon depuis une minute. On continue d'essayer ; si ça dure, demande une nouvelle invitation à ton ami.";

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
    /// Whoever opened the room is, until the relay says otherwise.
    pub is_host: bool,
    pub passing: Passing,
    pub admin: bool,
    pub stremio_down: bool,
    /// Since when there is no page, also if it only loads again.
    pub page_left: Option<Instant>,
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
    pub clock: crate::meeting::Agreement,
    pub subtitle: Option<Shared>,
    /// The last `open` of the room, and its last `wait` or `go`, until our page has heard them.
    unheard: Vec<Said>,
    said: i64,
    syncs_asked: usize,
    /// Someone asked when there were [`SYNCS_ASKED`] already.
    sync_again: bool,
}

impl State {
    /// The host has something to finish, which the next one would have to guess at.
    pub fn is_busy(&self) -> bool {
        self.waiting.is_busy() || self.syncs_asked > 0
    }
}

/// What our page must hear, also when it is away.
#[derive(Clone)]
struct Said {
    number: i64,
    is_open: bool,
    js: String,
    /// The [`PageCall::SayAgain`] in the queue that says it.
    again: Option<i64>,
}

enum PageCall {
    Eval {
        js: String,
        reply: oneshot::Sender<Result<Value, PageError>>,
        /// It says nothing about the film, so it need not wait for what the page missed of that.
        is_status: bool,
        _space: Option<OwnedSemaphorePermit>,
    },
    Say(Said, OwnedSemaphorePermit),
    /// By the time it is its turn, the page may have heard them, or the room have said something newer.
    SayAgain(i64),
}

/// The queue to the page.
struct Calls {
    queue: mpsc::UnboundedSender<PageCall>,
    /// The [`PageCall::SayAgain`] at its end. What joins it is said in its place, so nothing may be behind it.
    turn: Option<i64>,
}

impl Calls {
    fn send(&mut self, call: PageCall) {
        self.turn = None;
        let _ = self.queue.send(call);
    }

    /// One turn is enough for all, or whoever says a lot to a page that hangs would fill the queue with them.
    fn turn(&mut self, number: i64) -> i64 {
        *self.turn.get_or_insert_with(|| {
            let _ = self.queue.send(PageCall::SayAgain(number));
            number
        })
    }
}

pub(crate) struct Core {
    pub room: String,
    pub name: String,
    pub texts: Texts,
    pub gif_server: Option<String>,
    pub streaming_server: String,
    pub http: Http,
    pub relay: Option<Arc<dyn RelayControl>>,
    pub wait_turn: tokio::sync::Mutex<WaitTurn>,
    pub pinger: Pinger,
    state: Mutex<State>,
    events: mpsc::UnboundedSender<SessionEvent>,
    posts: mpsc::UnboundedSender<Post>,
    long_posts: mpsc::UnboundedSender<Post>,
    /// After `state`, for whoever needs both.
    calls: Mutex<Calls>,
    page_space: Arc<Semaphore>,
    roulette: OnceLock<Arc<dyn RoulettePort>>,
    pub runtime: Handle,
    /// `None` once the session is over.
    tasks: Mutex<Option<JoinSet<()>>>,
}

/// A `go` means nothing to a page that has not heard of the film yet, so what it missed before this one comes first.
fn after_the_older(st: &State, said: Said) -> Vec<Said> {
    let older = st.unheard.iter().filter(|last| last.number < said.number);
    older.cloned().chain([said.clone()]).collect()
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
        let (events, session_events) = mpsc::unbounded_channel();
        let (posts, post_queue) = mpsc::unbounded_channel();
        let (long_posts, long_queue) = mpsc::unbounded_channel();
        let (calls, call_queue) = mpsc::unbounded_channel();
        let (news_queue, news) = mpsc::unbounded_channel();
        let (go, joining) = oneshot::channel();
        let way = Way {
            http: http.clone(),
            server: config.server,
            streams: config.streams,
            room: config.room.clone(),
            client_id,
            name: config.name.clone(),
        };
        let core = Arc::new(Core {
            room: config.room,
            name: config.name,
            texts: config.texts,
            gif_server: config.gif_server,
            streaming_server: config.streaming_server,
            http,
            wait_turn: Default::default(),
            pinger: Pinger::new(),
            state: Mutex::new(State {
                is_host: config.relay.is_some(),
                // A page can outlive a room, and must not take the next one's for something it has heard.
                said: rand::random::<u32>().into(),
                ..Default::default()
            }),
            relay: config.relay,
            events,
            posts,
            long_posts,
            calls: Mutex::new(Calls {
                queue: calls,
                turn: None,
            }),
            page_space: Arc::new(Semaphore::new(PAGE_SPACE)),
            roulette: OnceLock::new(),
            runtime: Handle::current(),
            tasks: Mutex::new(Some(JoinSet::new())),
        });
        let port = Port {
            core: Arc::downgrade(&core),
            name: core.name.clone(),
        };
        let _ = core.roulette.set(roulette(Arc::new(port)));
        core.begin(Line::new(way, joining, post_queue, long_queue, news_queue).run());
        core.begin(core.clone().call_page(stremio, call_queue));
        core.begin(core.clone().run(page_events, news, go));
        (core, session_events)
    }

    // ---- Helpers for every part ----

    /// Never held while calling anything else here: [`Core::begin`] may need it.
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// Now. What only the host may do looks again after each wait: the role may have gone.
    pub fn is_host(&self) -> bool {
        self.state().is_host
    }

    fn calls(&self) -> MutexGuard<'_, Calls> {
        self.calls.lock().unwrap()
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
        let (_done, sent) = oneshot::channel();
        let said = Instant::now();
        let kind = msg.kind().unwrap_or("?").to_owned();
        match json::write_msg(msg) {
            Ok(body) => {
                let _ = posts.send(Post {
                    kind,
                    body,
                    said,
                    _done,
                });
            }
            Err(e) => warn!("post {kind}: {e}"),
        }
        sent
    }

    /// Everything for the page goes through one queue, questions included, so an answer always reflects
    /// what was sent before the question.
    pub fn eval(&self, js: String) -> oneshot::Receiver<Result<Value, PageError>> {
        self.call(js, false, None)
    }

    fn call(
        &self,
        js: String,
        is_status: bool,
        _space: Option<OwnedSemaphorePermit>,
    ) -> oneshot::Receiver<Result<Value, PageError>> {
        let (reply, answer) = oneshot::channel();
        self.calls().send(PageCall::Eval {
            js,
            reply,
            is_status,
            _space,
        });
        answer
    }

    pub fn to_page(&self, msg: &Msg) {
        match page::deliver(msg) {
            Ok(js) => {
                if let Some(space) = self.space_for(&js) {
                    drop(self.call(js, msg.kind() == Some("status"), Some(space)));
                }
            }
            Err(e) => warn!("message for the page: {e}"),
        }
    }

    /// `None` when too much waits for the page already.
    fn space_for(&self, js: &str) -> Option<OwnedSemaphorePermit> {
        let space = self.page_space.clone();
        let space = space.try_acquire_many_owned(js.len() as u32).ok();
        if space.is_none() {
            warn!("message for the page dropped: too many wait");
        }
        space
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
        let said = Said { number, is_open, js, again: None };
        st.unheard.retain(|last| last.is_open != is_open);
        st.unheard.push(said.clone());
        // Before anybody else can say something newer, so that the page hears that one last.
        match self.space_for(&said.js) {
            Some(space) => self.calls().send(PageCall::Say(said, space)),
            None => self.say_again(&mut st, number),
        }
    }

    /// Once in the queue is enough, however often the page comes back before its turn.
    fn say_again(&self, st: &mut State, number: i64) {
        let mut unheard = st.unheard.iter_mut();
        if let Some(last) = unheard.find(|last| last.number == number)
            && last.again.is_none()
        {
            last.again = Some(self.calls().turn(number));
        }
    }

    fn whose_turn(&self, turn: i64) -> Vec<Said> {
        let mut st = self.state();
        self.calls().turn.take_if(|last| *last == turn);
        let mut newest = None;
        for last in st.unheard.iter_mut() {
            if last.again.take_if(|its| *its == turn).is_some() {
                newest = Some(last.clone());
            }
        }
        newest.map_or_else(Vec::new, |newest| after_the_older(&st, newest))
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
        // The number of the last one whose turn has come, and of the last one this page was asked to hear. Every `Eval` still
        // in the queue came after the first of the two, so a new page hears what is between them before it.
        let (mut past, mut asked) = (0, 0);
        while let Some(call) = queue.recv().await {
            let mut then = None;
            let (these, _space) = match call {
                PageCall::Eval {
                    js,
                    reply,
                    is_status,
                    _space,
                } => {
                    then = Some((js, reply));
                    let unheard = &self.state().unheard;
                    let first = unheard
                        .iter()
                        .filter(|last| (asked + 1..=past).contains(&last.number) && !is_status);
                    (first.cloned().collect(), _space)
                }
                PageCall::Say(said, space) => (after_the_older(&self.state(), said), Some(space)),
                PageCall::SayAgain(turn) => (self.whose_turn(turn), None),
            };
            let newest = these.last().map_or(0, |said| said.number);
            past = past.max(newest);
            let mut away = false;
            for said in &these {
                match eval(&said.js).await {
                    // Again once it is attached, and what comes after it too: the next one can be a new page.
                    Err(PageError::Detached) => {
                        away = true;
                        break;
                    }
                    // It hangs. Whether it goes on and hears this, or never does, only an answer tells. The next one follows
                    // it all the same: a page that goes on hears them in this order, and before what is behind them.
                    Err(PageError::Timeout) => self.say_again(&mut self.state(), said.number),
                    Ok(_) | Err(PageError::Script(_)) => {
                        let unheard = &mut self.state().unheard;
                        unheard.retain(|last| last.number != said.number);
                    }
                }
            }
            if let Some((js, reply)) = then {
                let answer = match away {
                    // Not to the next page either, which may be there by now.
                    true => Err(PageError::Detached),
                    false => eval(&js).await,
                };
                away = matches!(answer, Err(PageError::Detached));
                let _ = reply.send(answer);
            }
            asked = if away { 0 } else { asked.max(newest) };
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
            let mut status =
                page::status(&self.room, st.connected, &st.members, st.admin, st.is_host);
            if let Some(host) = &st.clock.host {
                status.set("rsClock", host);
                status.set("me", &self.name);
                status.set("waits", st.waiting.now);
            }
            status
        };
        self.to_page(&status);
        self.changed();
    }

    pub fn snapshot(&self) -> RoomState {
        let st = self.state();
        // Who has yet to open the film is the host's to know: the others only keep it for when they are.
        let mut loading = if st.is_host {
            st.waiting.loading()
        } else {
            st.waiting.buffering.iter().cloned().collect()
        };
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
            is_host: st.is_host,
            role: st.passing.role.clone(),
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

    async fn run(
        self: Arc<Self>,
        mut page_events: mpsc::UnboundedReceiver<PageEvent>,
        mut news: mpsc::UnboundedReceiver<News>,
        go: oneshot::Sender<()>,
    ) {
        let mut go = Some(go);
        loop {
            tokio::select! {
                Some(event) = page_events.recv() => match event {
                    PageEvent::Attached => {
                        self.state().page_left = None;
                        self.push_status();
                        self.remind_page_of_meeting();
                        match go.take() {
                            Some(go) => drop(self.begin(self.clone().join(go))),
                            None => {
                                let mut st = self.state();
                                let unheard: Vec<_> = st.unheard.iter().map(|last| last.number).collect();
                                for number in unheard {
                                    self.say_again(&mut st, number);
                                }
                                drop(st);
                                self.remind_page_of_subtitle();
                                self.stremio_back();
                            }
                        }
                    }
                    PageEvent::Detached { closed } => {
                        info!(closed, "link to Stremio lost");
                        if closed && go.is_none() {
                            self.stremio_closed();
                        }
                        self.page_lost();
                    }
                    PageEvent::Message(msg) => {
                        if self.on_page(msg).is_err() {
                            warn!("message from the page dropped: unreadable");
                        }
                    }
                },
                Some(news) = news.recv() => match news {
                    News::Clock(trip) => self.on_trip(trip),
                    News::Messages(messages) => self.on_answer(messages),
                    News::Failed(why) => {
                        warn!("room: {why}");
                        self.state().connected = false;
                        self.push_status();
                    }
                    News::Lost => self.notice(self.texts.t(LOST)),
                    News::Fatal(fatal) => {
                        self.state().connected = false;
                        self.emit(SessionEvent::Fatal(fatal));
                        // Last: it ends this task too.
                        self.close();
                        return;
                    }
                },
                // Both are gone when the program closes, and this may be the last task to hear of it.
                else => return,
            }
        }
    }

    async fn join(self: Arc<Self>, go: oneshot::Sender<()>) {
        self.read_my_shell().await;
        self.begin(self.clone().watch_download());
        if self.is_host() {
            self.start_syncing();
        }
        let _ = go.send(());
    }

    fn on_answer(self: &Arc<Self>, messages: Vec<(Msg, When)>) {
        let was_connected = std::mem::replace(&mut self.state().connected, true);
        if !was_connected {
            info!("connected to the room");
            self.announce_shell();
            self.push_status();
            if !self.is_host() {
                let core = self.clone();
                self.begin(async move {
                    sleep(NEED_SYNC_AFTER).await;
                    if !core.is_host() {
                        core.ask_for_sync();
                    }
                });
            }
        }
        for (msg, said) in messages {
            if self.on_room(msg, said).is_err() {
                warn!("message from the room dropped: unreadable");
            }
        }
    }

    // ---- Playback position ----

    pub async fn keep_in_sync(self: Arc<Self>) {
        loop {
            sleep(SYNC_EVERY).await;
            if self.state().connected {
                self.send_sync(false).await;
            }
        }
    }

    /// We do not know where the room is. Whoever asks is ready to go there, so nobody waits for them any more.
    pub fn ask_for_sync(self: &Arc<Self>) {
        self.on_ready(&self.name);
        self.post(&room::need_sync());
    }

    /// Someone asked where we are.
    pub fn answer_need_sync(self: &Arc<Self>) {
        {
            let mut st = self.state();
            if st.syncs_asked == SYNCS_ASKED {
                st.sync_again = true;
                return;
            }
            st.syncs_asked += 1;
        }
        let core = self.clone();
        self.begin(async move {
            loop {
                core.send_sync(true).await;
                let mut st = core.state();
                // What the room did before they asked is ahead of a new question to the page, but not of the old ones.
                if !std::mem::take(&mut st.sync_again) {
                    st.syncs_asked -= 1;
                    return;
                }
            }
        });
    }

    /// Never what our page said before it had heard the last `wait` or `go`. The others have heard that already, and would
    /// play on while they wait, or stay paused when everyone goes on.
    async fn send_sync(&self, force: bool) {
        let sent = loop {
            let (turns, for_us, revision) = {
                let told = self.wait_turn.lock().await;
                let names = told.shown.as_ref().map(|(names, _)| names);
                let for_us = names.is_some_and(|names| names.contains(&self.name));
                let st = self.state();
                (st.waiting.turns, for_us, st.clock.revision)
            };
            let Some(mut state) = self.page_state().await else {
                return;
            };
            let mut st = self.state();
            if !st.is_host {
                return;
            }
            // Never attach a newer receipt to an older answer from the page.
            if st.waiting.turns == turns && st.clock.revision == revision {
                // A pause while people are waited for is nobody's.
                if !st.waiting.now {
                    st.waiting.paused = state.flag("paused");
                }
                // Nobody pauses our player when it is our own video that they wait for. "Playing" would start them again.
                // In any other wait it is paused, unless somebody has pressed play, and then everyone plays.
                if for_us {
                    state.set("paused", true);
                }
                let mut sync = room::sync(state, force);
                if st.clock.host.is_some() {
                    sync.set("rsClock", st.clock.of_sync());
                }
                // Before anybody can announce a start or begin the next wait.
                break self.post(&sync);
            }
        };
        let _ = sent.await;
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
        if !self.is_host() {
            self.ask_for_sync();
        }
        self.changed();
    }
}

/// `Guid.NewGuid().ToString("N").Substring(0, 16)`: the 13th digit is the GUID's version, always 4.
fn random_client_id() -> String {
    let random: u64 = rand::random();
    format!("{:016x}", random & !0xf000 | 0x4000)
}

/// For tests whose time is made up: without this, a slow computer would seem to be a slow network.
#[doc(hidden)]
pub static MADE_UP_DATE: OnceLock<fn() -> i64> = OnceLock::new();

pub(crate) fn unix_ms() -> i64 {
    if let Some(made_up) = MADE_UP_DATE.get() {
        return made_up();
    }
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
        self.core.upgrade().is_some_and(|core| core.is_host())
    }

    fn is_home(&self) -> bool {
        self.core.upgrade().is_some_and(|core| core.relay.is_some())
    }

    fn my_name(&self) -> String {
        self.name.clone()
    }

    fn members(&self) -> Vec<String> {
        self.core
            .upgrade()
            .map_or_else(Vec::new, |core| core.state().members.clone())
    }

    fn host(&self) -> Option<String> {
        let core = self.core.upgrade()?;
        let st = core.state();
        st.passing.role.as_ref().map(|role| role.host.clone())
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

    #[tokio::test]
    async fn the_loop_ends_when_nothing_more_can_come() {
        let (_streams, streams) = mpsc::unbounded_channel();
        let config = SessionConfig {
            server: None,
            streams: Some(streams),
            room: "ABC123".to_owned(),
            name: "Ana".to_owned(),
            relay: None,
            client_id: None,
            texts: Texts::new("en"),
            gif_server: None,
            streaming_server: String::new(),
        };
        let (_, page_events) = mpsc::unbounded_channel();
        let (core, _events) = Core::start(
            config,
            Arc::new(Nobody),
            page_events,
            Box::new(|_| Arc::new(Nobody)),
        );
        let ((_, page_events), (_, news)) = (mpsc::unbounded_channel(), mpsc::unbounded_channel());
        core.clone()
            .run(page_events, news, oneshot::channel().0)
            .await;
        core.close();
    }

    struct Nobody;

    #[async_trait]
    impl Page for Nobody {
        async fn eval(&self, _js: &str) -> Result<Value, PageError> {
            Err(PageError::Detached)
        }
    }

    impl RoulettePort for Nobody {
        fn on_room(&self, _kind: &str, _msg: Msg) {}
        fn on_page(&self, _kind: &str, _msg: Msg) {}
        fn on_watched(&self, _imdb: &str) {}
        fn hand_over(&self) -> Option<Vec<String>> {
            None
        }
        fn take_over(&self, _refused: &[String]) {}
    }
}
