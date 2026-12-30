//! One person in one room.
//!
//! One loop ([`core`]) takes what comes from the room and from our page, one message at a time, and hands it to
//! [`inbox`]. Everything that leaves goes through one of two queues, one for the room and one for the page, so
//! order is kept. [`line`] is how the first one gets to the relay. The other modules are what the messages are about.

mod chat;
mod core;
mod health;
mod http;
mod inbox;
mod line;
mod meeting;
mod ping;
mod ratings;
mod role;
mod shells;
mod subtitles;
mod waiting;

use std::future::Future;
use std::sync::Arc;

use tokio::sync::{mpsc, oneshot};
use wt_i18n::Texts;
use wt_ports::{
    BoxStream, Page, PageEvent, RelayControl, RoomState, RouletteFactory, SessionEvent,
};
use wt_protocol::Msg;

#[doc(hidden)]
pub use core::MADE_UP_DATE;

pub struct SessionConfig {
    /// The relay's address, without a trailing `/`. `None` when it can only be reached through `streams`.
    pub server: Option<String>,
    /// Open connections to the relay, for whoever has another way there than the address. Each one takes over from
    /// the one before. When it ends, the session goes on through `server`, or waits for the next one.
    pub streams: Option<mpsc::UnboundedReceiver<BoxStream>>,
    pub room: String,
    pub name: String,
    /// The relay in this process, for whoever opened the room: they are the host first. `None` for everyone else.
    pub relay: Option<Arc<dyn RelayControl>>,
    /// 16 hexadecimal characters, drawn at random when `None`.
    pub client_id: Option<String>,
    pub texts: Texts,
    /// Where GIFs are searched. `None` (the default of the app) turns the search off.
    pub gif_server: Option<String>,
    /// Stremio's streaming server, asked how fast a torrent comes in. Tests must not use the real one.
    pub streaming_server: String,
}

/// A session at work. Dropping it leaves the room: the relay notices once nobody has polled for 45 s.
/// Its methods can be called from any thread.
pub struct Session {
    core: Arc<core::Core>,
}

impl Session {
    /// Waits for the first [`PageEvent::Attached`], then joins and keeps trying until dropped or
    /// [`SessionEvent::Fatal`]. Must be called inside a tokio runtime.
    ///
    /// # Panics
    ///
    /// When there is no way to the relay: neither `server` nor `streams`.
    pub fn start(
        config: SessionConfig,
        page: Arc<dyn Page>,
        page_events: mpsc::UnboundedReceiver<PageEvent>,
        roulette: RouletteFactory,
    ) -> (Session, mpsc::UnboundedReceiver<SessionEvent>) {
        assert!(
            config.server.is_some() || config.streams.is_some(),
            "a session needs an address or streams, or it would wait for ever"
        );
        let (core, events) = core::Core::start(config, page, page_events, roulette);
        (Session { core }, events)
    }

    pub fn state(&self) -> RoomState {
        self.core.snapshot()
    }

    /// `false` if there was nothing to send or the last message was under 700 ms ago.
    pub fn send_chat(&self, text: &str, gif: Option<&str>) -> bool {
        let _context = self.core.runtime.enter();
        self.core.send_chat(text, gif)
    }

    /// "Host controls". Does nothing unless we are the host.
    pub fn set_admin(&self, on: bool) {
        let _context = self.core.runtime.enter();
        self.core.set_admin(on);
    }

    /// Host only: stop waiting for someone who is loading, or wait for them again.
    pub fn toggle_dont_wait(&self, who: &str) {
        let _context = self.core.runtime.enter();
        self.core.toggle_dont_wait(who);
    }

    /// A message about the call, whose type starts with `rs-call`. The others get it as [`SessionEvent::Call`].
    /// What comes back ends when it was sent or given up. Nobody has to wait for that.
    pub fn post_call(&self, msg: &Msg) -> oneshot::Receiver<()> {
        let _context = self.core.runtime.enter();
        self.core.post(msg)
    }

    /// Asks everyone in the room for a sign. Each program of ours that answers in time gives a [`SessionEvent::Ping`].
    pub fn ping(&self) {
        let _context = self.core.runtime.enter();
        self.core.ping();
    }

    /// Host only: asks one of [`Role::can`](wt_ports::Role::can) to be the host, or with `None` takes the question back.
    /// Once they say yes, the role goes to them as soon as nobody is waited for and the wheel is still.
    pub fn pass_host(&self, to: Option<&str>) {
        let _context = self.core.runtime.enter();
        self.core.pass_host(to);
    }

    /// When we are [asked](wt_ports::Role::asks_me).
    pub fn answer_host(&self, yes: bool) {
        let _context = self.core.runtime.enter();
        self.core.answer_host(yes);
    }

    /// Gives the role to whoever opened the room, at once. Does nothing unless we have it and they are someone else.
    /// Wait for the future before leaving, or the room only notices after 45 s.
    pub fn give_back(&self) -> impl Future<Output = ()> + Send + use<> {
        let _context = self.core.runtime.enter();
        self.core.give_back()
    }

    pub fn share_rating(&self, imdb: &str, title: &str, rating: f64) {
        let _context = self.core.runtime.enter();
        self.core.share_rating(imdb, title, rating);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.core.close();
    }
}
