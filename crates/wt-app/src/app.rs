//! The loop, and everything it does.
//!
//! What takes time runs in a [`Job`] and reports back as [`News`]. News about a room carry the number of the visit
//! they belong to, so that what comes too late (a room that opened after the person gave up) is recognised and
//! dropped, which also closes it.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures_util::future::BoxFuture;
use tokio::sync::{mpsc, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};
use wt_direct::Reached;
use wt_i18n::Texts;
use wt_invite::lookup::{self, Record, RoomCode};
use wt_invite::{HostOptions, HostedRoom, Invite, InviteError, ShortCodes, Step};
use wt_ports::{Fatal, PageEvent, RelayControl, SessionEvent};
use wt_protocol::{DEFAULT_NAME, MAX_NAME, Msg, PROTOCOL_VERSION, Value, page, text};
use wt_roulette::{Roulette, RouletteConfig};
use wt_session::{Session, SessionConfig};

use crate::call::{self, CallNews, CallProgram, Order, Own};
use crate::call_way;
use crate::codec::Codec;
use crate::command::{Command, Talk};
use crate::desktop::{Answer, Desktop};
use crate::numbers;
use crate::opened::{self, Opened};
use crate::page::{Offers, RoomPage, keep_panel};
use crate::settings::Settings;
use crate::stremio::Stremio;
use crate::view::{
    self, Friends, Hosted, Joined, NO_ANSWER_YET, Place, SOON_HOST, Short, Start, StremioIs, View,
    WHO_CAN,
};

/// Opens a room and says what it is busy with. [`wt_invite::host_early`], except in tests.
pub type OpenRoom = Arc<
    dyn Fn(
            HostOptions,
            Box<dyn Fn(Step) + Send + Sync>,
        ) -> BoxFuture<'static, Result<HostedRoom, InviteError>>
        + Send
        + Sync,
>;

/// How to connect directly, or `None` for not at all. [`Settings::direct`], except in tests.
pub type Direct = Arc<dyn Fn(&Settings) -> Option<wt_direct::Settings> + Send + Sync>;

pub struct Options {
    pub settings: Settings,
    pub texts: Texts,
    /// For someone who has not chosen a name.
    pub user_name: Option<String>,
    pub data_dir: PathBuf,
    /// For the relay of a room opened here.
    pub port: u16,
    pub streaming_server: String,
    /// For the roulette.
    pub catalog: String,
    pub open_url: Arc<dyn Fn(&str) + Send + Sync>,
    pub open_room: OpenRoom,
    pub direct: Direct,
    /// Keeps the invites of rooms under their short codes. [`lookup::LOOKUP`], except in tests.
    pub lookup: String,
    /// Where to find the relay with this address in an invite. Right there, except in tests: they have no local
    /// network.
    pub reach: fn(&str) -> String,
    /// What carries a call, or why it is not there: then nothing shows that there are calls. [`call::beside_us`], except
    /// in tests.
    pub call_program: Result<CallProgram, String>,
    /// How long `join` waits for the room before it leaves the terminal.
    pub patience: Duration,
}

/// Something to do, and who wants to know how it went.
pub struct Request {
    pub command: Command,
    pub talk: Talk,
}

/// How the tray, the socket and the signals reach the loop.
#[derive(Clone)]
pub struct Remote {
    requests: mpsc::UnboundedSender<Request>,
    pub view: watch::Receiver<View>,
}

impl Remote {
    pub fn ask(&self, command: Command, talk: Talk) {
        let _ = self.requests.send(Request { command, talk });
    }

    /// Without waiting for an answer.
    pub fn tell(&self, command: Command) {
        self.ask(command, Talk::nobody());
    }
}

/// A task that ends when this is dropped.
struct Job(JoinHandle<()>);

impl Job {
    fn spawn(work: impl Future<Output = ()> + Send + 'static) -> Job {
        Job(tokio::spawn(work))
    }

    /// Returns once everything it held is dropped, `cloudflared` for one.
    async fn stop(mut self) {
        self.0.abort();
        let _ = (&mut self.0).await;
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.0.abort();
    }
}

enum News {
    /// The Stremio from last time is still open.
    Waiting,
    /// It is not any more.
    WaitedLongEnough,
    /// Another Stremio is open.
    Shared,
    /// Stremio was started, or the reason why not.
    Launched(Result<(), String>),
    /// Stremio was started long ago and its page is still not there.
    Silent,
    /// For the person to see.
    Show(String),
    About(u64, RoomNews),
}

enum RoomNews {
    Step(Step),
    Opened(Result<Opened, InviteError>),
    /// The invite this short code stands for.
    Found(String, Result<Invite, InviteError>),
    /// The short code of our own room.
    Short(Short),
    Friends(Friends),
    Call(CallNews),
    /// Nothing from the room for a while.
    Late,
}

/// How far Stremio is.
#[derive(Clone, Copy, PartialEq)]
enum Link {
    /// For the Stremio from last time to be closed.
    Waiting,
    /// Being started.
    Preparing,
    /// Started, and its page is not there yet.
    Started,
    Attached,
    Closed,
}

enum At {
    Start(Start),
    Opening {
        message: String,
        lan: bool,
        job: Job,
    },
    Room(Box<Room>),
}

/// Where the relay of a room is that we enter.
enum Relay {
    Here {
        opened: Box<Opened>,
        lan: bool,
    },
    /// At a friend's. These are the direct connections to it, if the invite and our settings allow any.
    There(Option<Reached>),
}

struct Room {
    session: Session,
    events: mpsc::UnboundedReceiver<SessionEvent>,
    to_session: mpsc::UnboundedSender<PageEvent>,
    page: Arc<RoomPage>,
    /// The code we came in with, to try again.
    came_with: String,
    /// Only if the relay runs here. Not the same as being the host: see [`view`].
    relay: Option<Ours>,
    /// Whether anybody can connect directly here: us to the relay, or friends to ours.
    direct: bool,
    /// Before that nobody gets our invite: the relay keeps nothing for someone who has not been there, so the host would
    /// not hear what the first friend does.
    was_connected: bool,
    call: Option<Call>,
    _jobs: Vec<Job>,
}

/// The room's call. See `call.rs`.
struct Call {
    orders: mpsc::UnboundedSender<Order>,
    now: view::Call,
    /// Who it knows to be in the room. `None` while we have no connection to it.
    members: Option<Vec<String>>,
    _job: Job,
}

struct Ours {
    _open: Box<Opened>,
    hosted: Hosted,
    published: Option<Published>,
}

/// Our invite in the lookup.
struct Published {
    keeps: Job,
    /// Empty until its keys are made.
    record: Arc<OnceLock<Record>>,
}

impl Published {
    /// Whoever comes later is told that there is no such room.
    async fn take_back(self) {
        // First, or it would write the invite again.
        self.keeps.stop().await;
        if let Some(record) = self.record.get()
            && let Err(e) = record.close().await
        {
            tracing::warn!("the short code may be found for a while: {e}");
        }
    }
}

/// What to put on the clipboard.
#[derive(Clone, Copy)]
enum Give {
    Link,
    Code,
    LongCode,
}

impl Drop for Room {
    fn drop(&mut self) {
        self.page.leave();
    }
}

const NO_ROOM: &str = "Aucun salon en cours.";
const NO_CALL: &str =
    "Pas d'appel dans ce salon : son invitation ne marche que par une connexion directe.";
const LEFT: &str = "Tu as quitté le salon.";
const GAVE_UP: &str = "Ouverture du salon annulée.";
const REOPEN: &str = "Relancer Stremio";
const SHARED: &str = "Un autre Stremio est déjà ouvert. Les deux ont la même bibliothèque et les mêmes réglages : ce que tu changes dans l'un (films ajoutés, progression, add-ons, réglages) peut se perdre quand l'autre enregistre. Pour l'éviter, ferme l'un des deux.";
const ENDED: &str = "stremiowt-rs s'est arrêté.";
const IS_CLOSED: &str = "Stremio a été fermé. Fin du Watch Together.";

/// How often to look whether the Stremio from last time is closed.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// The original gives up after about as long.
const ATTACHES_WITHIN: Duration = Duration::from_secs(60);

/// How long leaving may take because of a relay that does not answer.
const GOODBYE: Duration = Duration::from_secs(1);
/// How much longer quitting may take, or the short code of a room that is gone would be found for a day.
const TAKES_BACK_WITHIN: Duration = Duration::from_secs(3);

pub struct App {
    options: Options,
    stremio: Arc<dyn Stremio>,
    desktop: Arc<dyn Desktop>,
    /// The terminal we run in. It hears about everything.
    home: Talk,
    /// To ask ourselves something, from a notification.
    remote: Remote,

    page_events: mpsc::UnboundedReceiver<PageEvent>,
    requests: mpsc::UnboundedReceiver<Request>,
    news: mpsc::UnboundedReceiver<News>,
    news_in: mpsc::UnboundedSender<News>,
    view: watch::Sender<View>,
    /// Counts the times the panel has to be drawn again although nothing changed.
    panel_again: watch::Sender<u64>,

    link: Link,
    launch: Option<Job>,
    was_launched: bool,
    /// Who asked for Stremio.
    opener: Option<Talk>,
    /// A room that was asked for before Stremio was there.
    next: Option<Request>,
    /// The notification that offers to open Stremio again.
    offer: Option<Job>,

    /// False from the moment a room is left until the page has been loaded again: what the old one still says is
    /// about the old room.
    page_ready: bool,
    /// The page says once what torrent is playing. A session that starts later has to hear it too.
    torrent: Option<Msg>,
    /// For the next page, because this one is going away.
    toast: Option<String>,

    at: At,
    visit: u64,
    /// The short codes of rooms that are closed.
    taking_back: JoinSet<()>,
    /// Who asked for the room and has no answer yet.
    waiting: Option<Talk>,

    quitting: Vec<Talk>,
    ending: Option<Result<(), String>>,
}

impl App {
    pub fn new(
        options: Options,
        stremio: Arc<dyn Stremio>,
        page_events: mpsc::UnboundedReceiver<PageEvent>,
        desktop: Arc<dyn Desktop>,
        home: Talk,
    ) -> (App, Remote) {
        let (requests_in, requests) = mpsc::unbounded_channel();
        let (news_in, news) = mpsc::unbounded_channel();
        let (view, seen) = watch::channel(View {
            name: name(&options),
            always_tunnel: options.settings.always_tunnel(),
            stremio: StremioIs::Starting,
            place: Place::Start(Start::default()),
        });
        let remote = Remote {
            requests: requests_in,
            view: seen,
        };
        let app = App {
            options,
            stremio,
            desktop,
            home,
            remote: remote.clone(),
            page_events,
            requests,
            news,
            news_in,
            view,
            panel_again: watch::channel(0).0,
            link: Link::Preparing,
            launch: None,
            was_launched: false,
            opener: None,
            next: None,
            offer: None,
            page_ready: false,
            torrent: None,
            toast: None,
            at: At::Start(Start::default()),
            visit: 0,
            taking_back: JoinSet::new(),
            waiting: None,
            quitting: Vec::new(),
            ending: None,
        };
        (app, remote)
    }

    /// Starts Stremio, does `first`, and goes on until it is over. Then the room is closed and Stremio's page is a
    /// normal one again. The error is why it ended when nobody asked for that.
    pub async fn run(mut self, first: Command) -> Result<(), String> {
        let settings = &self.options.settings;
        let offers = Offers {
            short_codes: settings.short_codes() || settings.short_code_server().is_some(),
            gifs: settings.gif_server().is_some(),
        };
        let _panel = Job::spawn(keep_panel(
            self.stremio.page(),
            self.options.texts.clone(),
            offers,
            self.remote.view.clone(),
            self.panel_again.subscribe(),
        ));
        let home = self.home.clone();
        self.launch(home.clone());
        if first != Command::Open {
            self.next = Some(Request {
                command: first,
                talk: home,
            });
        }
        let result = loop {
            if let Some(ending) = self.ending.take() {
                break ending;
            }
            self.step().await;
        };
        self.close().await;
        result
    }

    async fn step(&mut self) {
        enum Event {
            Page(PageEvent),
            Request(Request),
            News(News),
            Session(Option<SessionEvent>),
        }
        let at = &mut self.at;
        let from_session = async {
            match at {
                At::Room(room) => room.events.recv().await,
                _ => std::future::pending().await,
            }
        };
        // `news_in` and `remote` are ours, so those two never end.
        let event = tokio::select! {
            Some(event) = self.page_events.recv() => Event::Page(event),
            Some(request) = self.requests.recv() => Event::Request(request),
            Some(news) = self.news.recv() => Event::News(news),
            event = from_session => Event::Session(event),
        };
        match event {
            Event::Page(event) => self.on_page(event).await,
            Event::Request(request) => self.on_request(request).await,
            Event::News(news) => self.on_news(news),
            Event::Session(event) => self.on_session(event).await,
        }
        self.publish();
    }

    async fn close(&mut self) {
        // Those who still wait for something will not get it.
        if self.waiting.is_some() {
            let was = match self.at {
                At::Room(_) => LEFT,
                _ => GAVE_UP,
            };
            self.answer(Err(self.t(was)));
        }
        if let Some(next) = self.next.take() {
            next.talk.done(Err(self.t(GAVE_UP)));
        }
        if let Some(opener) = self.opener.take().filter(|talk| !talk.is_home()) {
            opener.done(Err(self.t(ENDED)));
        }
        self.visit += 1;
        match std::mem::replace(&mut self.at, At::Start(Start::default())) {
            At::Start(_) => {}
            At::Opening { job, .. } => job.stop().await,
            At::Room(room) => self.go(room).await,
        }
        let taken_back = all_done(&mut self.taking_back);
        if timeout(TAKES_BACK_WITHIN, taken_back).await.is_err() {
            tracing::warn!("the short code may be found for a while: the lookup does not answer");
        }
        if let Some(launch) = self.launch.take() {
            launch.stop().await;
        }
        // A room that had just opened may be in there.
        while self.news.try_recv().is_ok() {}
        self.offer = None;
        self.stremio.release().await;
        while let Ok(Request { command, talk }) = self.requests.try_recv() {
            if command == Command::Quit {
                self.quitting.push(talk);
            }
        }
        for talk in self.quitting.drain(..) {
            talk.done(Ok(()));
        }
    }

    // ---- What is said, and where ----

    fn t(&self, text: &str) -> String {
        self.options.texts.t(text)
    }

    /// To the terminal, and to whoever is waiting for the room.
    fn tell(&self, text: &str) {
        self.home.say(text);
        if let Some(talk) = self.waiting.as_ref().filter(|talk| !talk.is_home()) {
            talk.say(text);
        }
    }

    /// The answer for whoever is waiting for the room.
    fn answer(&mut self, result: Result<(), String>) {
        let talk = self.waiting.take().unwrap_or(Talk::nobody());
        if let Err(text) = &result
            && !talk.is_home()
        {
            self.home.say(text);
        }
        talk.done(result);
    }

    /// Where the person is looking: in Stremio, or on the desktop while its page is not there.
    fn show(&self, text: String) {
        if self.page_ready {
            let (stremio, toast) = (self.stremio.page(), page::deliver(&page::toast(&text)));
            tokio::spawn(async move {
                if let Ok(js) = toast {
                    let _ = stremio.eval(&js).await;
                }
            });
        } else {
            self.notify(text);
        }
    }

    fn notify(&self, text: String) {
        let desktop = self.desktop.clone();
        tokio::spawn(async move { desktop.notify(&text).await });
    }

    fn publish(&self) {
        let view = View {
            name: name(&self.options),
            always_tunnel: self.options.settings.always_tunnel(),
            stremio: match self.link {
                Link::Waiting => StremioIs::Waiting,
                Link::Preparing | Link::Started => StremioIs::Starting,
                Link::Attached => StremioIs::Open,
                Link::Closed => StremioIs::Closed,
            },
            place: match &self.at {
                At::Start(start) => Place::Start(start.clone()),
                At::Opening { message, .. } => Place::Opening(message.clone()),
                At::Room(room) => Place::Room(Box::new(room.view())),
            },
        };
        self.view.send_if_modified(|shown| {
            let changed = *shown != view;
            if changed {
                crate::log::changes(shown, &view);
                *shown = view;
            }
            changed
        });
    }

    fn draw_panel_again(&self) {
        self.panel_again.send_modify(|times| *times += 1);
    }

    /// News for a job of the room we are in or opening now.
    fn reporter(&self) -> impl Fn(RoomNews) + Send + Sync + Clone + 'static {
        let (news, visit) = (self.news_in.clone(), self.visit);
        move |what| {
            let _ = news.send(News::About(visit, what));
        }
    }

    // ---- Stremio ----

    fn launch(&mut self, opener: Talk) {
        self.offer = None;
        self.link = Link::Preparing;
        opener.say(self.t(view::STARTING));
        self.opener = Some(opener);
        let (stremio, news) = (self.stremio.clone(), self.news_in.clone());
        let texts = self.options.texts.clone();
        let is_first = !std::mem::replace(&mut self.was_launched, true);
        self.launch = Some(Job::spawn(async move {
            if is_first {
                until_ours_is_closed(&*stremio, &news).await;
                // Before ours is there too.
                if stremio.another_is_open().await {
                    let _ = news.send(News::Shared);
                }
            }
            let result = stremio.start().await;
            let started = result.is_ok();
            let _ = news.send(News::Launched(result.map_err(|why| texts.t(why.0))));
            if started {
                sleep(ATTACHES_WITHIN).await;
                let _ = news.send(News::Silent);
            }
        }));
    }

    /// What there is to wait for before Stremio is there.
    fn how_far(&self) -> String {
        self.t(match self.link {
            Link::Waiting => view::WAITING,
            _ => view::STARTING,
        })
    }

    fn tell_how_far(&self) {
        let text = self.how_far();
        self.home.say(&text);
        if let Some(next) = self.next.as_ref().filter(|next| !next.talk.is_home()) {
            next.talk.say(text);
        }
    }

    async fn on_page(&mut self, event: PageEvent) {
        match event {
            PageEvent::Attached => {
                self.link = Link::Attached;
                self.page_ready = true;
                self.torrent = None;
                self.offer = None;
                self.draw_panel_again();
                if let Some(text) = self.toast.take() {
                    self.show(text);
                }
                self.pass_on(PageEvent::Attached);
            }
            PageEvent::Detached { closed } => {
                tracing::info!(closed, "Stremio page detached");
                self.page_ready = false;
                self.torrent = None;
                self.pass_on(PageEvent::Detached { closed });
                if closed && self.link != Link::Closed {
                    self.on_stremio_closed();
                }
            }
            PageEvent::Message(_) if !self.page_ready => {}
            PageEvent::Message(msg) => match msg.kind() {
                Some("panel") => self.on_panel(&msg).await,
                kind => {
                    if kind == Some("torrent") {
                        self.torrent = Some(msg.clone());
                    }
                    self.pass_on(PageEvent::Message(msg));
                }
            },
        }
    }

    /// Without a room there is nobody to pass it on to, and a session asks the page itself for what is playing.
    fn pass_on(&self, event: PageEvent) {
        if let At::Room(room) = &self.at {
            let _ = room.to_session.send(event);
        }
    }

    fn on_stremio_closed(&mut self) {
        let before = std::mem::replace(&mut self.link, Link::Closed);
        if matches!(self.at, At::Room(_)) {
            self.offer_to_reopen();
        } else if before == Link::Attached {
            self.home.say(self.t(IS_CLOSED));
            self.ending = Some(Ok(()));
        } else {
            self.ending = Some(Err(self.t("Stremio ne répond pas.")));
        }
    }

    fn offer_to_reopen(&mut self) {
        let text =
            self.t("Stremio s'est fermé. Le salon reste ouvert : relance Stremio pour continuer.");
        self.home.say(&text);
        let button = self.t(REOPEN);
        let (desktop, remote) = (self.desktop.clone(), self.remote.clone());
        self.offer = Some(Job::spawn(async move {
            if desktop.ask(&text, &[&button]).await == Answer::Button(0) {
                remote.tell(Command::Open);
            }
        }));
    }

    // ---- Requests ----

    async fn on_panel(&mut self, msg: &Msg) {
        let text = |key: &str| msg.str(key).unwrap_or("").trim().to_owned();
        let action = text("action");
        let command = match action.as_str() {
            "ready" => return self.draw_panel_again(),
            // A second click while the first is being dealt with.
            "host" | "join" if !matches!(self.at, At::Start(_)) => return,
            "host" => Command::Host {
                name: Some(text("name")),
                lan: false,
            },
            "join" => Command::Join {
                text: text("code"),
                name: Some(text("name")),
            },
            "admin" => Command::Controls(msg.flag("on")),
            "call" => Command::Call(msg.flag("on")),
            "mic" => Command::Mic(msg.flag("on")),
            "use-mic" => match msg.get("name") {
                Some(Value::Null) => Command::UseMic(None),
                Some(Value::Str(name)) => Command::UseMic(Some(name.clone())),
                _ => return,
            },
            "camera" => Command::Camera(msg.flag("on")),
            "camera-quality" => {
                if let Ok(call) = self.call()
                    && call.now.quality.is_some()
                {
                    let orders = call.orders.clone();
                    if let Some(limits) = self.options.settings.set_camera_limits(msg) {
                        let _ = orders.send(Order::Quality(limits));
                    }
                }
                return;
            }
            "cameras" => Command::Cameras,
            "close-camera" => {
                if let (Some(&Value::Int(n)), Ok(call)) = (msg.get("n"), self.call()) {
                    let _ = call.orders.send(Order::CloseCamera(n));
                }
                return;
            }
            // Every second, while somebody looks at them.
            "numbers" => {
                if let Ok(call) = self.call() {
                    let _ = call.orders.send(Order::Numbers);
                }
                return;
            }
            // The same, every 2 seconds.
            "ping" => {
                if let At::Room(room) = &self.at {
                    room.session.ping();
                }
                return;
            }
            // Many, while the slider is dragged. The page shows what we say after each.
            "volume" => {
                if let (Some(&Value::Int(n)), Some(&Value::Int(volume)), Ok(call)) =
                    (msg.get("n"), msg.get("volume"), self.call())
                    && let Ok(volume @ 0..=call::LOUDEST) = u8::try_from(volume)
                {
                    let ended = msg.flag("ended");
                    let _ = call.orders.send(Order::Volume { n, volume, ended });
                }
                return;
            }
            "preview" => Command::Preview(msg.flag("on")),
            "codec" => Command::Codec(msg.flag("on")),
            "pass-host" => Command::PassHost(Some(text("to")).filter(|to| !to.is_empty())),
            "answer-host" => Command::AnswerHost(msg.flag("yes")),
            // The name as it is, or nobody would be found.
            "wait-for" => Command::WaitFor {
                who: msg.str("who").unwrap_or_default().to_owned(),
                on: msg.flag("on"),
            },
            "leave" => Command::Leave,
            "dismiss" => Command::Dismiss,
            // It has the click browsers ask for, so it usually can do it by itself.
            _ if msg.flag("done") => return,
            "copy-link" => return self.copy_invite(Give::Link, false),
            "copy-code" => return self.copy_invite(Give::Code, false),
            "copy-long" => return self.copy_invite(Give::LongCode, false),
            _ => return,
        };
        tracing::info!("panel: {action}");
        let talk = Talk::nobody();
        self.on_request(Request { command, talk }).await;
        // It may have moved its own switch and be wrong about it.
        self.draw_panel_again();
    }

    async fn on_request(&mut self, request: Request) {
        let Request { command, talk } = request;
        match command {
            Command::Open => match self.link {
                Link::Closed => self.launch(talk),
                Link::Attached => {
                    talk.say(self.t("Stremio est déjà ouvert, avec Watch Together."));
                    talk.done(Ok(()));
                }
                Link::Waiting | Link::Preparing | Link::Started => {
                    talk.say(self.how_far());
                    talk.done(Ok(()));
                }
            },
            Command::Host { .. } | Command::Join { .. }
                if matches!(self.link, Link::Waiting | Link::Preparing) =>
            {
                if self.next.is_some() {
                    return talk.done(Err(self.t("Un salon est déjà en cours d'ouverture.")));
                }
                talk.say(self.how_far());
                self.next = Some(Request { command, talk });
            }
            Command::Host { name, lan } => {
                if let Some(talk) = self.may_begin(talk) {
                    self.host(name, lan, talk);
                }
            }
            Command::Join { text, name } => {
                if let Some(talk) = self.may_begin(talk) {
                    self.join(&text, name, talk);
                }
            }
            Command::Link(link) => self.ask_about(&link, &talk),
            Command::Dismiss => {
                if let At::Start(start) = &mut self.at {
                    *start = Start::default();
                }
                talk.done(Ok(()));
            }
            Command::Controls(on) => {
                let result = self.set_controls(on);
                if result.is_ok() {
                    talk.say(self.t(if on {
                        "Activé : toi seul peux mettre pause, avancer ou changer d'épisode. Les autres suivent."
                    } else {
                        "Désactivé : tout le monde peut mettre pause, avancer ou changer d'épisode."
                    }));
                }
                talk.done(result);
            }
            Command::PassHost(to) => {
                let result = self.pass_host(to.as_deref());
                if let (Ok(()), Some(to)) = (&result, &to) {
                    talk.say(self.options.texts.f(NO_ANSWER_YET, &[to]));
                }
                talk.done(result);
            }
            Command::AnswerHost(yes) => {
                let result = self.answer_host(yes);
                if result.is_ok() && yes {
                    talk.say(self.t(SOON_HOST));
                }
                talk.done(result);
            }
            Command::Call(on) => talk.done(match self.call() {
                Ok(call) => {
                    let was_in = call.now.joined != Joined::No;
                    let _ = call
                        .orders
                        .send(if on { Order::Join } else { Order::Leave });
                    match (on, was_in) {
                        (true, false) => {
                            for hint in call.now.hints(&self.options.texts) {
                                talk.say(hint);
                            }
                        }
                        (true, true) => talk.say(self.t("Tu es déjà dans l'appel.")),
                        (false, true) => talk.say(self.t("Tu as quitté l'appel.")),
                        (false, false) => talk.say(self.t(call::NOT_IN_CALL)),
                    }
                    Ok(())
                }
                Err(why) => Err(why),
            }),
            Command::Microphones => self.in_call(talk, Order::Microphones),
            Command::UseMic(name) => self.in_call(talk, |talk| Order::UseMic(name, talk)),
            Command::Mic(on) => self.in_call(talk, |talk| Order::Turn(Own::Mic, on, talk)),
            Command::Camera(on) => self.in_call(talk, |talk| Order::Turn(Own::Camera, on, talk)),
            Command::Cameras => self.in_call(talk, Order::Cameras),
            Command::Volume { who, volume } => {
                self.in_call(talk, |talk| Order::VolumeOf(who, volume, talk));
            }
            Command::Preview(on) => self.in_call(talk, |talk| Order::Preview(on, talk)),
            Command::Codec(on) => self.in_call(talk, |talk| Order::Codec(on, talk)),
            Command::Status { json } => {
                self.publish();
                let view = self.remote.view.borrow().clone();
                if json {
                    talk.say(
                        wt_protocol::json::write_msg(&view.status_json())
                            .expect("texts, booleans and nulls can always be written"),
                    );
                } else {
                    talk.say(view.status(&self.options.texts).join("\n"));
                }
                talk.done(Ok(()));
            }
            Command::Leave => {
                let was = match self.at {
                    At::Start(_) => match self.next.take() {
                        // It was waiting for Stremio.
                        Some(next) => {
                            next.talk.done(Err(self.t(GAVE_UP)));
                            if self.link == Link::Waiting {
                                // Else a Stremio nobody wants any more opens by itself later.
                                self.home.say(self.t(ENDED));
                                self.ending = Some(Ok(()));
                            }
                            GAVE_UP
                        }
                        None => return talk.done(Err(self.t(NO_ROOM))),
                    },
                    At::Opening { .. } => GAVE_UP,
                    At::Room(_) => LEFT,
                };
                self.answer(Err(self.t(was)));
                self.leave(Start::default()).await;
                talk.say(self.t(was));
                talk.done(Ok(()));
            }
            Command::Quit => {
                self.quitting.push(talk);
                self.ending = Some(Ok(()));
            }
            Command::CopyInvite => self.copy_invite(Give::Link, true),
            Command::AlwaysTunnel(on) => {
                self.options.settings.set_always_tunnel(on);
                talk.done(Ok(()));
            }
            Command::WaitFor { who, on } => {
                if let At::Room(room) = &self.at {
                    let state = room.session.state();
                    if state.is_host && state.not_waited.contains(&who) == on {
                        room.session.toggle_dont_wait(&who);
                    }
                }
            }
        }
    }

    /// The one way "Host controls" ever change.
    fn set_controls(&self, on: bool) -> Result<(), String> {
        let At::Room(room) = &self.at else {
            return Err(self.t(NO_ROOM));
        };
        if !room.session.state().is_host {
            return Err(self.t("Seul l'hôte peut changer ça."));
        }
        room.session.set_admin(on);
        Ok(())
    }

    /// For somebody who is in the call. The call answers it.
    fn in_call(&self, talk: Talk, order: impl FnOnce(Talk) -> Order) {
        match self.call() {
            Ok(call) => drop(call.orders.send(order(talk))),
            Err(why) => talk.done(Err(why)),
        }
    }

    fn call(&self) -> Result<&Call, String> {
        let At::Room(room) = &self.at else {
            return Err(self.t(NO_ROOM));
        };
        room.call.as_ref().ok_or_else(|| {
            let program = self.options.call_program.as_ref();
            program.map_or_else(
                |why| call::missing(&self.options.texts, why),
                |_| self.t(NO_CALL),
            )
        })
    }

    fn pass_host(&self, to: Option<&str>) -> Result<(), String> {
        let At::Room(room) = &self.at else {
            return Err(self.t(NO_ROOM));
        };
        let state = room.session.state();
        if !state.is_host {
            return Err(self.t("Seul l'hôte peut changer ça."));
        }
        let can = |name: &str| {
            let role = state.role.as_ref();
            role.is_some_and(|role| role.can.iter().any(|can| can == name))
        };
        if to.is_some_and(|to| !can(to)) {
            return Err(self.t(WHO_CAN));
        }
        room.session.pass_host(to);
        Ok(())
    }

    fn answer_host(&self, yes: bool) -> Result<(), String> {
        let At::Room(room) = &self.at else {
            return Err(self.t(NO_ROOM));
        };
        if !(room.session.state().role).is_some_and(|role| role.asks_me) {
            return Err(self.t("Personne ne te propose de devenir l'hôte."));
        }
        room.session.answer_host(yes);
        Ok(())
    }

    fn copy_invite(&self, what: Give, say_so: bool) {
        let At::Room(room) = &self.at else { return };
        let Some(hosted) = room.hosted() else { return };
        let text = match what {
            Give::Link => hosted.link(),
            Give::Code => hosted.code().to_owned(),
            Give::LongCode => hosted.invite.clone(),
        };
        let copied = self.t("Code d'invitation copié : colle-le à tes amis.");
        let failed = self.t(
            "Impossible de copier l'invitation. Tape « stremiowt-rs status » dans un terminal pour la voir.",
        );
        let (desktop, news) = (self.desktop.clone(), self.news_in.clone());
        tokio::spawn(async move {
            let done = desktop.copy(&text).await;
            if !done || say_so {
                let _ = news.send(News::Show(if done { copied } else { failed }));
            }
        });
    }

    // ---- Into a room ----

    /// Gives the caller back if there is no room yet.
    fn may_begin(&self, talk: Talk) -> Option<Talk> {
        let why = match &self.at {
            At::Start(_) => return Some(talk),
            At::Opening { .. } => "Un salon est déjà en cours d'ouverture.",
            At::Room(_) => "Tu es déjà dans un salon : quitte-le d'abord.",
        };
        talk.done(Err(self.t(why)));
        None
    }

    fn host(&mut self, name: Option<String>, lan: bool, talk: Talk) {
        tracing::info!(lan, "opening a room");
        self.take_name(name);
        self.waiting = Some(talk);
        self.visit += 1;
        let port = self.options.port;
        let options = HostOptions {
            lan,
            port,
            data_dir: self.options.data_dir.clone(),
        };
        let report = self.reporter();
        let on_step = report.clone();
        let opening =
            (self.options.open_room)(options, Box::new(move |step| on_step(RoomNews::Step(step))));
        // On a local network there is nothing to go around.
        let direct = (self.options.direct)(&self.options.settings).filter(|_| !lan);
        let message = self.t(if lan {
            "Création du salon…"
        } else {
            "Création du salon et ouverture de l'accès Internet…"
        });
        self.tell(&message);
        self.at = At::Opening {
            message,
            lan,
            job: Job::spawn(async move {
                report(RoomNews::Opened(opened::open(opening, direct, port).await));
            }),
        };
    }

    /// A link comes from anywhere, a web page for one, and joining shows the room's host the person's name and IP
    /// address. So they are asked, and until they answer nothing is contacted.
    fn ask_about(&mut self, link: &str, talk: &Talk) {
        let is_code = |code: &&str| Invite::parse(code).is_some() || RoomCode::read(code).is_some();
        let result = match (&self.at, lookup::code_in_link(link).filter(is_code)) {
            (At::Opening { .. }, _) => Err("Un salon est déjà en cours d'ouverture."),
            (At::Room(_), _) => Err("Tu es déjà dans un salon : quitte-le d'abord."),
            (At::Start(_), None) => Err("Ce lien ne mène à aucun salon."),
            // Or a yes to a friend's room could become one to another room.
            (At::Start(start), Some(code)) if start.asks.is_some() && start.invite != code => {
                Err(view::ANSWER_THERE)
            }
            (At::Start(_), Some(code)) => Ok(code),
        };
        // Whoever clicked is looking at something else.
        match result {
            Ok(code) => {
                self.visit += 1;
                self.at = At::Start(Start {
                    invite: code.to_owned(),
                    asks: Some(self.visit),
                    ..Start::default()
                });
                let text = self.t(view::ANSWER_THERE);
                self.notify(text.clone());
                talk.say(text);
                talk.done(Ok(()));
            }
            Err(why) => {
                let why = self.t(why);
                self.notify(why.clone());
                talk.done(Err(why));
            }
        }
    }

    fn join(&mut self, text: &str, name: Option<String>, talk: Talk) {
        tracing::info!("joining a room");
        let settings = &self.options.settings;
        let text = lookup::code_in_link(text).unwrap_or(text);
        let theirs = || ShortCodes::find(text, false).or_else(|| ShortCodes::find(text, true));
        if let Some(invite) = Invite::parse(text) {
            match self.way_in(&invite) {
                Ok(way) => {
                    self.take_name(name);
                    self.waiting = Some(talk);
                    self.enter(invite, way, None);
                }
                Err(why) => self.refuse(why, text, &talk),
            }
        } else if let Some(code) = RoomCode::read(text).filter(|_| settings.short_codes()) {
            let address = self.options.lookup.clone();
            self.find(code.to_string(), name, talk, async move {
                lookup::look_up(&address, &code).await
            });
        } else if let Some(code) = theirs().filter(|_| settings.short_code_server().is_some()) {
            let codes = ShortCodes {
                server: settings.short_code_server().unwrap_or_default().to_owned(),
            };
            self.find(code.clone(), name, talk, async move {
                codes.resolve(&code).await
            });
        } else {
            let is_short = RoomCode::read(text).is_some() || theirs().is_some();
            tracing::warn!(
                short_codes = settings.short_codes(),
                "invalid or disabled invite"
            );
            let why = self.t(match (settings.short_codes(), is_short) {
                (true, _) => {
                    "Ce code n'est pas valide : un code court a 10 caractères, et un code long commence par WT-."
                }
                (false, true) => {
                    "Les codes courts ne marchent pas ici : demande à ton ami le code long, qui commence par WT-."
                }
                (false, false) => "Ce code n'est pas valide : il doit commencer par WT-",
            });
            self.refuse(why, text, &talk);
        }
    }

    /// Asks what a short code stands for.
    fn find(
        &mut self,
        code: String,
        name: Option<String>,
        talk: Talk,
        search: impl Future<Output = Result<Invite, InviteError>> + Send + 'static,
    ) {
        self.take_name(name);
        self.waiting = Some(talk);
        self.visit += 1;
        let report = self.reporter();
        self.at = At::Opening {
            message: self.t("Invitation reçue, connexion au salon…"),
            lan: false,
            job: Job::spawn(async move {
                let invite = search.await;
                report(RoomNews::Found(code, invite));
            }),
        };
    }

    /// The way into a friend's room, or why there is none.
    fn way_in(&self, invite: &Invite) -> Result<Relay, String> {
        let direct = self.reach(invite);
        if invite.server.is_some() || direct.is_some() {
            return Ok(Relay::There(direct));
        }
        tracing::warn!("direct-only room but no direct connection available");
        Err(match self.options.settings.always_tunnel() {
            true => self.options.texts.f(
                "Cette invitation ne marche que par une connexion directe, et « {0} » est coché. Décoche-le dans le menu de l'icône, ou demande à ton ami d'ouvrir un autre salon.",
                &[&self.t(view::ALWAYS_TUNNEL)],
            ),
            false => self.t(
                "Cette invitation ne marche que par une connexion directe, et ce n'est pas possible ici. Demande à ton ami d'ouvrir un autre salon.",
            ),
        })
    }

    /// An invite that is no use. The panel shows it only if it was typed there.
    fn refuse(&mut self, why: String, text: &str, talk: &Talk) {
        if talk.is_nobody() {
            self.at = At::Start(Start {
                error: Some(why.clone()),
                invite: text.to_owned(),
                asks: None,
            });
        }
        talk.done(Err(why));
    }

    fn take_name(&mut self, name: Option<String>) {
        if let Some(name) = name {
            self.options.settings.set_name(&name);
        }
    }

    /// Direct connections to the relay this invite leads to.
    fn reach(&self, invite: &Invite) -> Option<Reached> {
        let settings = (self.options.direct)(&self.options.settings)?;
        wt_direct::reach(invite.direct.as_ref()?, &settings, invite.server.is_none())
    }

    /// Starts the session. `short` is the code that led to the invite, if one did.
    fn enter(&mut self, invite: Invite, relay: Relay, short: Option<String>) {
        self.visit += 1;
        let options = &self.options;
        let page = RoomPage::new(self.stremio.page());
        let (to_session, page_events) = mpsc::unbounded_channel();
        if self.page_ready {
            let _ = to_session.send(PageEvent::Attached);
            if let Some(torrent) = self.torrent.clone() {
                let _ = to_session.send(PageEvent::Message(torrent));
            }
        }
        let (ours, reached) = match relay {
            Relay::Here { opened, lan } => (Some((opened, lan)), None),
            Relay::There(reached) => (None, reached),
        };
        let (streams, beside) = reached.map(|r| (r.streams, r.beside)).unzip();
        let direct = match &ours {
            Some((opened, _)) => opened.door.is_some(),
            None => streams.is_some(),
        };
        let config = SessionConfig {
            server: match &ours {
                Some((opened, _)) => Some(opened.room.local_server.clone()),
                None => invite.server.as_deref().map(options.reach),
            },
            streams,
            room: invite.room.clone(),
            name: name(options),
            relay: ours
                .as_ref()
                .map(|(opened, _)| opened.room.relay.clone() as Arc<dyn RelayControl>),
            client_id: None,
            texts: options.texts.clone(),
            gif_server: options.settings.gif_server().map(str::to_owned),
            streaming_server: options.streaming_server.clone(),
        };
        let roulette = Roulette::factory(RouletteConfig {
            data_dir: options.data_dir.clone(),
            catalog: options.catalog.clone(),
            texts: options.texts.clone(),
            open_url: options.open_url.clone(),
        });
        let mut jobs = Vec::new();
        let call = options.call_program.as_ref().ok().and_then(|program| {
            let server = config.server.clone();
            let Some(beside) = beside else {
                return Some((server?, program));
            };
            match call_way::open(beside, server.clone()) {
                Ok((address, work)) => {
                    jobs.push(Job::spawn(work));
                    Some((address, program))
                }
                Err(error) => {
                    tracing::warn!(%error, "the call cannot use the direct connection");
                    Some((server?, program))
                }
            }
        });
        tracing::info!(
            local_relay = ours.is_some(),
            direct_available = direct,
            call_available = call.is_some(),
            "entering the room"
        );
        let call = call.map(|(server, program)| {
            let is_lan = invite
                .server
                .as_deref()
                .is_some_and(|s| s.starts_with("http://"));
            let relay = ours.as_ref().map(|(opened, _)| opened.room.relay.clone());
            self.start_call(call::Setup {
                // Not the room's own: when the room is left, the pictures still have to be taken away.
                page: self.stremio.page(),
                codec: Codec::in_folder(&options.data_dir),
                program: program.clone(),
                texts: options.texts.clone(),
                server,
                is_lan,
                room: invite.room.clone(),
                relay,
                direct: (options.direct)(&options.settings),
                limits: options.settings.camera_limits(),
                name: name(options),
                microphone: options.settings.microphone(),
                preview: options.settings.preview(),
            })
        });
        let (session, events) = Session::start(config, page.clone(), page_events, roulette);

        let code = invite.code();
        let (report, patience) = (self.reporter(), options.patience);
        jobs.push(Job::spawn(async move {
            sleep(patience).await;
            report(RoomNews::Late);
        }));
        let relay = match ours {
            Some((opened, lan)) => {
                let reachable = &opened.room.reachable;
                // Without an address nothing changes, and a short code would stand for nothing.
                if invite.server.is_some() {
                    jobs.push(self.watch_friends(reachable.clone()));
                    jobs.extend(self.register(&invite));
                }
                let published = (!lan).then(|| self.publish_invite(&invite)).flatten();
                // After the job has begun to watch, which misses no change this way.
                let friends = match (&invite.server, *reachable.borrow()) {
                    (None, _) => Friends::OnlyDirect,
                    (_, true) => Friends::Welcome,
                    (_, false) => Friends::NotYet,
                };
                Some(Ours {
                    hosted: Hosted {
                        invite: code.clone(),
                        short: match published {
                            Some(_) => Short::NotYet,
                            None => Short::None,
                        },
                        page: (options.settings.invite_page()).map(|page| format!("{page}#{code}")),
                        lan,
                        friends,
                    },
                    _open: opened,
                    published,
                })
            }
            None => None,
        };
        self.at = At::Room(Box::new(Room {
            session,
            events,
            to_session,
            page,
            // It leads to the newest invite.
            came_with: short.unwrap_or(code),
            relay,
            direct,
            was_connected: false,
            call,
            _jobs: jobs,
        }));
    }

    fn start_call(&self, setup: call::Setup) -> Call {
        let (orders, to_do) = mpsc::unbounded_channel();
        let report = self.reporter();
        Call {
            orders,
            now: view::Call::default(),
            members: None,
            _job: Job::spawn(call::follow(setup, to_do, move |news| {
                report(RoomNews::Call(news));
            })),
        }
    }

    /// Reports every change of whether friends can get in.
    fn watch_friends(&self, mut reachable: watch::Receiver<bool>) -> Job {
        let report = self.reporter();
        let mut yes = *reachable.borrow_and_update();
        Job::spawn(async move {
            while reachable.changed().await.is_ok() {
                yes = *reachable.borrow_and_update();
                report(RoomNews::Friends(if yes {
                    Friends::Welcome
                } else {
                    Friends::Lost
                }));
            }
            if !yes {
                report(RoomNews::Friends(Friends::Lost));
            }
        })
    }

    /// Puts the invite into the lookup under a new code, unless that is off or there is another server for codes.
    fn publish_invite(&self, invite: &Invite) -> Option<Published> {
        let settings = &self.options.settings;
        if !settings.short_codes() || settings.short_code_server().is_some() {
            return None;
        }
        let record = Arc::new(OnceLock::new());
        let (address, invite) = (self.options.lookup.clone(), invite.clone());
        let (report, place) = (self.reporter(), record.clone());
        let keeps = Job::spawn(async move {
            let new = Record::new(&address).await;
            let record = place.get_or_init(|| new);
            let code = record.code.to_string();
            let tell = |is_there| {
                report(RoomNews::Short(match is_there {
                    true => Short::Code(code.clone()),
                    false => Short::NotYet,
                }));
            };
            record.keep(&invite, tell).await;
        });
        Some(Published { keeps, record })
    }

    /// Asks for a short code, if there is a server for them.
    fn register(&self, invite: &Invite) -> Option<Job> {
        let codes = ShortCodes {
            server: self.options.settings.short_code_server()?.to_owned(),
        };
        let (report, invite) = (self.reporter(), invite.clone());
        Some(Job::spawn(async move {
            match codes.register(&invite).await {
                Ok(code) => report(RoomNews::Short(Short::ForTheAddress(code))),
                // The long one works without it.
                Err(e) => tracing::warn!("no short code: {e}"),
            }
        }))
    }

    /// Leaves. Our own short code must not lead here any more, but only quitting waits for that.
    async fn go(&mut self, mut room: Box<Room>) {
        let published = room.relay.as_mut().and_then(|ours| ours.published.take());
        if let Some(published) = published {
            self.taking_back.spawn(published.take_back());
        }
        room.leave().await;
    }

    /// Back to the start. The page is loaded again so that nothing of the room stays in it.
    async fn leave(&mut self, start: Start) {
        self.visit += 1;
        match std::mem::replace(&mut self.at, At::Start(start)) {
            At::Start(_) => return,
            At::Opening { job, .. } => return job.stop().await,
            At::Room(room) => self.go(room).await,
        }
        self.offer = None;
        self.page_ready = false;
        self.torrent = None;
        self.stremio.reload();
        if self.link == Link::Closed {
            self.home.say(self.t(IS_CLOSED));
            self.ending = Some(Ok(()));
        }
    }

    // ---- What comes back ----

    fn on_news(&mut self, news: News) {
        match news {
            News::Waiting => {
                self.link = Link::Waiting;
                self.tell_how_far();
                self.notify(self.how_far());
            }
            News::WaitedLongEnough => {
                self.link = Link::Preparing;
                self.tell_how_far();
            }
            News::Shared => {
                let text = self.t(SHARED);
                self.home.say(&text);
                // Too long for the page, where it goes away by itself.
                self.notify(text);
            }
            News::Launched(Ok(())) => {
                if self.link == Link::Preparing {
                    self.link = Link::Started;
                }
                if let Some(opener) = self.opener.take() {
                    opener.done(Ok(()));
                }
                if let Some(next) = self.next.take() {
                    // Neither of the two can wait for anything here.
                    let _ = self.remote.requests.send(next);
                }
            }
            News::Launched(Err(why)) => {
                self.link = Link::Closed;
                let opener = self.opener.take().unwrap_or(Talk::nobody());
                if let At::Room(_) = self.at {
                    if opener.is_nobody() {
                        self.home.say(&why);
                        self.show(why.clone());
                    }
                    opener.done(Err(why));
                } else {
                    if let Some(next) = self.next.take().filter(|next| !next.talk.is_home()) {
                        next.talk.done(Err(why.clone()));
                    }
                    self.ending = Some(Err(why));
                }
            }
            News::Silent => {
                if self.link == Link::Started {
                    tracing::warn!("still waiting for Stremio's page");
                    let text = self.t("Stremio ne répond pas.");
                    self.tell(&text);
                    self.show(text);
                }
            }
            News::Show(text) => self.show(text),
            News::About(visit, news) if visit == self.visit => self.on_room_news(news),
            News::About(..) => {}
        }
    }

    fn on_room_news(&mut self, news: RoomNews) {
        match news {
            RoomNews::Step(step) => self.on_step(step),
            RoomNews::Opened(Ok(opened)) => {
                let lan = matches!(self.at, At::Opening { lan: true, .. });
                let invite = opened.room.invite.clone();
                let opened = Box::new(opened);
                self.enter(invite, Relay::Here { opened, lan }, None);
            }
            RoomNews::Opened(Err(e)) => {
                tracing::warn!("no room: {e}");
                let why = self.explain(e);
                self.at = At::Start(Start {
                    error: Some(why.clone()),
                    ..Start::default()
                });
                self.answer(Err(why));
            }
            RoomNews::Found(code, found) => {
                let found = found.map(|invite| (self.way_in(&invite), invite));
                let why = match found {
                    Ok((Ok(way), invite)) => return self.enter(invite, way, Some(code)),
                    Ok((Err(why), _)) => why,
                    Err(e) => match e {
                        InviteError::Unknown => {
                            tracing::warn!("short code not found");
                            self.options.texts.f(
                                "Aucun salon ne correspond au code {0}. Vérifie-le, ou demande le lien d'invitation.",
                                &[&code],
                            )
                        }
                        e => {
                            tracing::warn!("short code: {e}");
                            self.t("Impossible de vérifier ce code pour le moment. Demande à ton ami le code long, qui commence par WT-.")
                        }
                    },
                };
                self.at = At::Start(Start {
                    error: Some(why.clone()),
                    invite: code,
                    asks: None,
                });
                self.answer(Err(why));
            }
            RoomNews::Short(short) => {
                let Some((hosted, is_given)) = self.hosted() else {
                    return;
                };
                hosted.short = short;
                let (code, link) = (hosted.short().map(str::to_owned), hosted.short_link());
                if let Some(code) = code.filter(|_| is_given) {
                    self.tell(&format!("{}: {code}", self.t("Code d'invitation")));
                    if let Some(link) = link {
                        self.tell(&link);
                    }
                }
            }
            RoomNews::Friends(friends) => {
                let At::Room(room) = &mut self.at else { return };
                let (direct, is_given) = (room.direct, room.was_connected);
                let Some(ours) = &mut room.relay else { return };
                if std::mem::replace(&mut ours.hosted.friends, friends) != friends && is_given {
                    let text = self.t(friends.text(direct));
                    self.tell(&text);
                    self.show(text);
                }
            }
            RoomNews::Call(news) => {
                let At::Room(room) = &mut self.at else { return };
                match news {
                    CallNews::Keep(mic) => self.options.settings.set_microphone(mic.as_ref()),
                    CallNews::KeepPreview(on) => self.options.settings.set_preview(on),
                    CallNews::Post(msg) => drop(room.session.post_call(&msg)),
                    CallNews::Now(now) => {
                        if let Some(call) = &mut room.call {
                            call.now = now;
                        }
                    }
                    CallNews::Say(text) => {
                        self.home.say(&text);
                        self.show(text);
                    }
                }
            }
            RoomNews::Late => {
                let At::Room(room) = &self.at else { return };
                if self.waiting.is_some() {
                    tracing::warn!(
                        page_ready = self.page_ready,
                        "still waiting to enter the room"
                    );
                    self.tell(&match &room.relay {
                        // It is Stremio that is not there.
                        Some(_) => view::room_line(&room.view(), &self.options.texts),
                        None => self.t("Toujours pas de réponse du salon. On continue d'essayer."),
                    });
                    self.answer(Ok(()));
                }
            }
        }
    }

    /// And whether the invite has been given.
    fn hosted(&mut self) -> Option<(&mut Hosted, bool)> {
        match &mut self.at {
            At::Room(room) => Some((&mut room.relay.as_mut()?.hosted, room.was_connected)),
            _ => None,
        }
    }

    fn on_step(&mut self, step: Step) {
        let (text, percent) = match step {
            Step::Downloading(percent) => (
                self.t("Premier lancement en hôte : téléchargement de cloudflared (outil officiel Cloudflare, ~60 Mo)…"),
                percent,
            ),
            Step::OpeningTunnel => (
                self.t("Création du salon et ouverture de l'accès Internet…"),
                None,
            ),
        };
        let At::Opening { message, .. } = &mut self.at else {
            return;
        };
        // The panel follows the numbers. A terminal would fill up with them.
        let is_new = !message.starts_with(&text);
        *message = match percent {
            Some(percent) => format!("{text} {percent} %"),
            None => text.clone(),
        };
        if is_new {
            self.tell(&text);
        }
    }

    fn explain(&self, error: InviteError) -> String {
        match error {
            InviteError::Tunnel(why) => self.options.texts.f(
                "Accès Internet impossible ({0}). Vérifie ta connexion puis réessaie.",
                &[&self.t(&why)],
            ),
            InviteError::NoNetwork => self.t(
                "Aucun réseau local trouvé. Connecte cet ordinateur au réseau de tes amis, puis réessaie.",
            ),
            other => format!("{}{other}", self.t("Erreur : ")),
        }
    }

    async fn on_session(&mut self, event: Option<SessionEvent>) {
        let why = match event {
            Some(SessionEvent::State) => return self.on_room_state(),
            Some(SessionEvent::Call(msg)) => {
                if let Ok(call) = self.call() {
                    let _ = call.orders.send(Order::Heard(msg));
                }
                return;
            }
            Some(SessionEvent::Ping { who, ms }) => {
                let (stremio, js) = (self.stremio.page(), numbers::ping_for_page(&who, ms));
                tokio::spawn(async move {
                    if let Some(js) = js {
                        let _ = stremio.eval(&js).await;
                    }
                });
                return;
            }
            Some(SessionEvent::Fatal(Fatal::Version { host })) => {
                tracing::warn!("room ended: incompatible protocol");
                self.options.texts.f(
                    "L'hôte utilise la version {0} de StremioWT, et ce programme parle la version {1}. Il faut la même des deux côtés.",
                    &[&view::one_line(&host), PROTOCOL_VERSION],
                )
            }
            Some(SessionEvent::Fatal(Fatal::RoomFull)) => {
                tracing::warn!("room ended: full");
                self.t("Ce salon est plein (20 personnes maximum).")
            }
            Some(SessionEvent::Fatal(Fatal::Unreachable)) => {
                tracing::warn!("room ended: unreachable");
                self.t(
                    "Impossible de joindre le salon. Demande une nouvelle invitation à ton ami, puis réessaie.",
                )
            }
            // The panel shows the chat by itself, and there is no window for ratings.
            Some(_) => return,
            None => {
                tracing::error!("the session ended by itself");
                self.t("Erreur : ") + "session"
            }
        };
        let invite = match &self.at {
            // Their own room is gone, so its code is no use.
            At::Room(room) if room.relay.is_none() => room.came_with.clone(),
            _ => String::new(),
        };
        self.answer(Err(why.clone()));
        if self.link == Link::Closed {
            self.show(why.clone());
        } else {
            self.toast = Some(why.clone());
        }
        self.leave(Start {
            error: Some(why),
            invite,
            asks: None,
        })
        .await;
    }

    fn on_room_state(&mut self) {
        let At::Room(room) = &mut self.at else { return };
        let state = room.session.state();
        if let Some(call) = &mut room.call {
            let members = state.connected.then_some(state.members);
            if call.members != members {
                call.members.clone_from(&members);
                if let Some(members) = members {
                    let _ = call.orders.send(Order::Members(members));
                }
            }
        }
        if !room.was_connected && state.connected {
            room.was_connected = true;
            let room = room.view();
            let texts = &self.options.texts;
            let known = room.lines(texts);
            for line in known.into_iter().chain([view::room_line(&room, texts)]) {
                self.tell(&line);
            }
            self.answer(Ok(()));
        }
    }
}

impl Room {
    /// Says goodbye first: the relay only notices after a while who is gone. Until then the others would be without a host,
    /// if that was us in somebody else's room, and would still see us in the call.
    async fn leave(self) {
        let back = self.session.give_back();
        let id = self.call.as_ref().and_then(|call| call.now.id.as_ref());
        let hung_up = id.map(|id| self.session.post_call(&call::goodbye(id)));
        let said = async {
            back.await;
            if let Some(hung_up) = hung_up {
                let _ = hung_up.await;
            }
        };
        let _ = timeout(GOODBYE, said).await;
    }

    /// What there is to give to friends, once they can be given it.
    fn hosted(&self) -> Option<&Hosted> {
        let ours = self.relay.as_ref().filter(|_| self.was_connected)?;
        Some(&ours.hosted)
    }

    fn view(&self) -> view::Room {
        view::Room {
            state: self.session.state(),
            hosted: self.hosted().cloned(),
            direct: self.direct,
            call: self.call.as_ref().map(|call| call.now.clone()),
        }
    }
}

async fn all_done(tasks: &mut JoinSet<()>) {
    while tasks.join_next().await.is_some() {}
}

fn name(options: &Options) -> String {
    let chosen = options.settings.name().or(options.user_name.as_deref());
    match chosen {
        // As the relay does it, which then knows us by the same name: one from the file can have any length.
        Some(name) => text::cut_utf16(name, MAX_NAME).trim_end().to_owned(),
        None => options.texts.t(DEFAULT_NAME),
    }
}

/// Two of ours would keep their films in one folder and could delete each other's.
async fn until_ours_is_closed(stremio: &dyn Stremio, news: &mpsc::UnboundedSender<News>) {
    let mut waits = false;
    loop {
        match stremio.ours_is_open().await {
            Ok(true) if waits => {}
            Ok(true) => {
                waits = true;
                let _ = news.send(News::Waiting);
            }
            Ok(false) => break,
            Err(e) => {
                tracing::warn!("no way to tell whether Stremio is still open from last time: {e}");
                break;
            }
        }
        sleep(LOOK_EVERY).await;
    }
    if waits {
        let _ = news.send(News::WaitedLongEnough);
    }
}
