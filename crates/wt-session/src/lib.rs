//! One person in one room.
//!
//! One loop ([`core`]) takes what comes from the room and from our page, one message at a time, and hands it to
//! [`inbox`]. Everything that leaves goes through one of two queues, one for the room and one for the page, so
//! order is kept. The other modules are what the messages are about.

mod chat;
mod core;
mod health;
mod http;
mod inbox;
mod ratings;
mod shells;
mod subtitles;
mod waiting;

use std::sync::Arc;

use tokio::sync::mpsc;
use wt_i18n::Texts;
use wt_ports::{Page, PageEvent, RelayControl, RoomState, RouletteFactory, SessionEvent};

pub struct SessionConfig {
    /// The relay's address, without a trailing `/`.
    pub server: String,
    pub room: String,
    pub name: String,
    /// The relay in this process, for a host. `None` makes this session a guest.
    pub relay: Option<Arc<dyn RelayControl>>,
    /// 16 hexadecimal characters, drawn at random when `None`.
    pub client_id: Option<String>,
    pub texts: Texts,
    /// Where GIFs are searched. `None` (the default of the app) turns the search off.
    pub gif_server: Option<String>,
    /// Stremio's streaming server, asked how fast a torrent comes in. Tests must not use the real one.
    pub streaming_server: String,
}

/// The one Stremio's own streaming server listens on.
pub const STREAMING_SERVER: &str = "http://127.0.0.1:11470";

/// A session at work. Dropping it leaves the room: the relay notices once nobody has polled for 45 s. Its methods can be called from any thread.
pub struct Session {
    core: Arc<core::Core>,
}

impl Session {
    /// Waits for the first [`PageEvent::Attached`], then joins and keeps trying until dropped or
    /// [`SessionEvent::Fatal`]. Must be called inside a tokio runtime.
    pub fn start(
        config: SessionConfig,
        page: Arc<dyn Page>,
        page_events: mpsc::UnboundedReceiver<PageEvent>,
        roulette: RouletteFactory,
    ) -> (Session, mpsc::UnboundedReceiver<SessionEvent>) {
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

    /// "Host controls". Does nothing for a guest.
    pub fn set_admin(&self, on: bool) {
        let _context = self.core.runtime.enter();
        self.core.set_admin(on);
    }

    /// Host only: stop waiting for someone who is loading, or wait for them again.
    pub fn toggle_dont_wait(&self, who: &str) {
        let _context = self.core.runtime.enter();
        self.core.toggle_dont_wait(who);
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
