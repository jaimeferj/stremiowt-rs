//! Traits and events between the parts of stremiowt-rs. Nothing here does any work.
//!
//! ```text
//!  link to Stremio ──Page, PageEvent──► session ──RoomPort──► roulette
//!                                        │  ▲                    │
//!                          RelayControl  │  └────RoulettePort────┘
//!                              ▼         ▼
//!                            relay   SessionEvent ──► app
//! ```

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::io::{AsyncRead, AsyncWrite};
use wt_protocol::{Msg, Value};

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum PageError {
    #[error("not connected to Stremio")]
    Detached,
    #[error("the page's script failed: {0}")]
    Script(String),
    #[error("Stremio did not answer in time")]
    Timeout,
}

/// Stremio's page, for as long as the app runs. Finding it, connecting again after a reload and restarting
/// Stremio is the implementation's business; it says what happened through [`PageEvent`].
#[async_trait]
pub trait Page: Send + Sync {
    /// Runs an expression in the page and returns its value. Fails at once while detached.
    async fn eval(&self, js: &str) -> Result<Value, PageError>;
}

/// Sent in order on one channel by whoever implements [`Page`].
#[derive(Clone, Debug, PartialEq)]
pub enum PageEvent {
    /// The page runs our script and answers [`Page::eval`]: the first time, and after every reconnection.
    Attached,
    /// Something the script sent with `__wtSend`, already read as JSON.
    Message(Msg),
    /// The link is gone. `closed`: Stremio itself is, not only its page.
    Detached { closed: bool },
}

/// What the roulette needs from the session. Nothing here waits, except [`RoomPort::eval`].
#[async_trait]
pub trait RoomPort: Send + Sync {
    /// Ask each time and keep no copy: the role can change during a session.
    fn is_host(&self) -> bool;
    /// The relay runs in this process, whoever the host is now. The room's list of films stays here.
    fn is_home(&self) -> bool;
    fn my_name(&self) -> String;
    /// Names in the room, ours included, as the relay last announced them.
    fn members(&self) -> Vec<String>;
    /// The host's name. `None` until the relay says it, and always with a relay that cannot pass the host, such as the
    /// original's.
    fn host(&self) -> Option<String>;
    /// Queues a message for the room. Order is kept; a failure is logged and the message is lost.
    fn post(&self, msg: Msg);
    /// Hands a message to our own page. Lost while detached.
    fn to_page(&self, msg: Msg);
    async fn eval(&self, js: &str) -> Result<Value, PageError>;
}

/// What the session hands to the roulette. Called from the session's loop: slow work goes in a task.
pub trait RoulettePort: Send + Sync {
    /// Every `roulette-*` and `rs-roulette-*` message from the room, `from` included.
    fn on_room(&self, kind: &str, msg: Msg);
    /// Every page message whose type starts with `roulette` or `rs-roulette`.
    fn on_page(&self, kind: &str, msg: Msg);
    /// Somebody came in or left, perhaps us. [`RoomPort::members`] already knows.
    fn on_presence(&self, _who: &str, _joined: bool) {}
    /// The relay said who the host is, also when that did not change.
    fn on_host_is(&self) {}
    /// We watched a film to the end.
    fn on_watched(&self, imdb: &str);
    /// We are about to give the role away: the ids of tonight's refused films, for the next host. `None` while a draw or a
    /// vote goes on, which is no moment for it.
    fn hand_over(&self) -> Option<Vec<String>>;
    /// We just became the host. `refused` is what the last one handed over, empty if they were lost.
    fn take_over(&self, refused: &[String]);
}

/// The session makes the [`RoomPort`], so it also calls this to get the roulette.
pub type RouletteFactory = Box<dyn FnOnce(Arc<dyn RoomPort>) -> Arc<dyn RoulettePort> + Send>;

/// The host's session steers its own relay directly, not over HTTP.
pub trait RelayControl: Send + Sync {
    /// Whose messages count as the host's.
    fn set_host_id(&self, id: &str);
    /// "Host controls": while on, only the host can open, play, pause and seek. Off until called.
    fn set_admin(&self, on: bool);
}

/// An ordered, reliable stream of bytes between a guest and the host's relay, however it was opened.
pub trait ByteStream: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> ByteStream for T {}

pub type BoxStream = Box<dyn ByteStream>;

/// What the session tells the app.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionEvent {
    Chat(ChatLine),
    /// Something in [`RoomState`] changed; read it again.
    State,
    /// Someone rated a film, us included. `average` is the room's, to the nearest half, once there are two.
    Rating {
        who: String,
        title: String,
        rating: f64,
        average: Option<f64>,
    },
    /// We finished a film; the app may ask for a rating.
    FilmFinished {
        imdb: String,
    },
    /// Every `rs-call…` message from the room, `from` included. Ours only: the original knows no calls.
    Call(Msg),
    /// How long a message to someone and their answer took just now, after `Session::ping`.
    Ping {
        who: String,
        ms: u32,
    },
    /// The session is over and will not retry.
    Fatal(Fatal),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatLine {
    /// `StremioWT` for our own notices.
    pub from: String,
    pub text: String,
    pub gif: Option<String>,
    pub mine: bool,
    pub system: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fatal {
    /// The host runs another protocol version.
    Version {
        host: String,
    },
    RoomFull,
    /// The invite has no server address, only a direct connection, and 60 s after joining there still was none. Only for
    /// someone who was never in the room: whoever was is told in their own chat, and goes on trying.
    Unreachable,
}

/// Who the host is, and passing it to someone else.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Role {
    /// Their name.
    pub host: String,
    /// We are asked to be the next one.
    pub asks_me: bool,
    /// For the host: who is asked.
    pub asked: Option<String>,
    /// Whoever is asked said yes: the role goes to them as soon as nothing is under way.
    pub yes: bool,
    /// For the host: who could be asked. The others use the original, or share their name with someone.
    pub can: Vec<String>,
}

/// A snapshot for the app's window and for the panel inside Stremio.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomState {
    pub room: String,
    pub name: String,
    /// The role, not the place: it does not say that the relay runs here. Like [`RoomPort::is_host`], keep no copy.
    pub is_host: bool,
    /// `None` when the role stays where it is: the relay is an original one, or an older one of ours.
    pub role: Option<Role>,
    pub connected: bool,
    /// "Host controls". Off by default; only the host can change it.
    pub admin: bool,
    pub stremio_down: bool,
    pub members: Vec<String>,
    /// Name → `4`, `5` or `web`, for those who said so.
    pub shells: BTreeMap<String, String>,
    /// Who the room is waiting for.
    pub loading: Vec<String>,
    /// Who the host chose not to wait for.
    pub not_waited: Vec<String>,
}
