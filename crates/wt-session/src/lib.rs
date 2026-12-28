//! One person in one room.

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

/// A session at work. Dropping it leaves the room.
pub struct Session {
    _private: (),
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
        let _ = (config, page, page_events, roulette);
        todo!()
    }

    pub fn state(&self) -> RoomState {
        todo!()
    }

    /// `false` if there was nothing to send or the last message was under 700 ms ago.
    pub fn send_chat(&self, text: &str, gif: Option<&str>) -> bool {
        let _ = (text, gif);
        todo!()
    }

    /// "Host controls". Does nothing for a guest.
    pub fn set_admin(&self, on: bool) {
        let _ = on;
        todo!()
    }

    /// Host only: stop waiting for someone who is loading, or wait for them again.
    pub fn toggle_dont_wait(&self, who: &str) {
        let _ = who;
        todo!()
    }

    pub fn share_rating(&self, imdb: &str, title: &str, rating: f64) {
        let _ = (imdb, title, rating);
        todo!()
    }
}
