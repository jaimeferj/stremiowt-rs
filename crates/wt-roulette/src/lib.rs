//! The film roulette: tastes from Stremio's history, the draw, votes, vetoes, and the room's own list.
//!
//! The host turns the wheel. Everyone sends the share of each genre in what they watched, never the titles; the host
//! mixes them, picks films from Stremio's catalogue, asks who already saw them, draws, and sends the result so that the
//! same wheel turns everywhere. Then the room votes.

mod catalog;
mod draw;
mod files;
mod game;
pub mod history;
mod list;
mod taste;
#[cfg(test)]
mod tests;
mod together;
mod turn;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rand::rngs::StdRng;
use rand::{RngCore, SeedableRng};
use wt_i18n::Texts;
use wt_ports::{RoomPort, RouletteFactory, RoulettePort};
use wt_protocol::Msg;

use crate::catalog::Catalog;
use crate::files::{ListFile, StatsFile};
use crate::game::{ANSWERS, Game, State};
use crate::turn::Failure;

#[derive(Clone)]
pub struct RouletteConfig {
    /// Holds `roulette.json`, `roulette-list.json` and `genres.json`, in the original's format, and
    /// `rs-roulette-list.json`, which is only ours.
    pub data_dir: PathBuf,
    /// Stremio's film catalogue. Tests must use a local copy.
    pub catalog: String,
    pub texts: Texts,
    /// Opens a web address for the user (trailers).
    pub open_url: Arc<dyn Fn(&str) + Send + Sync>,
}

pub const CATALOG: &str = "https://v3-cinemeta.strem.io";

/// Must be used inside a tokio runtime. Its timers stop once it is dropped.
pub struct Roulette(Arc<Game>);

impl Roulette {
    pub fn new(config: RouletteConfig, room: Arc<dyn RoomPort>) -> Arc<Roulette> {
        Roulette::with_rng(config, room, Box::new(StdRng::from_os_rng()))
    }

    /// Everything random comes from `rng`, so tests can repeat a draw.
    pub fn with_rng(
        config: RouletteConfig,
        room: Arc<dyn RoomPort>,
        rng: Box<dyn RngCore + Send>,
    ) -> Arc<Roulette> {
        let file = |name: &str| config.data_dir.join(name);
        Arc::new(Roulette(Arc::new(Game {
            room,
            catalog: Catalog::new(&config.catalog, file("genres.json")),
            stats: StatsFile::new(file("roulette.json")),
            list: ListFile::new(file("roulette-list.json")),
            series_file: ListFile::new(file("rs-roulette-list.json")),
            texts: config.texts,
            open_url: config.open_url,
            chance: Arc::new(tokio::sync::Mutex::new(rng)),
            answering: Arc::new(tokio::sync::Semaphore::new(ANSWERS)),
            state: Mutex::new(State::default()),
        })))
    }

    /// For `Session::start`.
    pub fn factory(config: RouletteConfig) -> RouletteFactory {
        Box::new(move |room| Roulette::new(config, room))
    }
}

impl RoulettePort for Roulette {
    fn on_room(&self, kind: &str, msg: Msg) {
        log_dropped(kind, self.0.on_room(kind, msg));
    }

    fn on_page(&self, kind: &str, msg: Msg) {
        log_dropped(kind, self.0.on_page(kind, &msg));
    }

    fn on_presence(&self, who: &str, joined: bool) {
        self.0.on_presence(who, joined);
    }

    fn on_host_is(&self) {
        self.0.on_host_is();
    }

    fn on_watched(&self, imdb: &str) {
        self.0.film_watched(imdb);
    }

    fn hand_over(&self) -> Option<Vec<String>> {
        self.0.hand_over()
    }

    fn take_over(&self, refused: &[String]) {
        self.0.take_over(refused);
    }
}

fn log_dropped(kind: &str, handled: Result<(), Failure>) {
    if let Err(e) = handled {
        tracing::warn!("{kind} dropped: {e}");
    }
}
