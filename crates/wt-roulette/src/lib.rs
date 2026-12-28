//! The film roulette: tastes from Stremio's history, the draw, votes, vetoes, and the room's own list.

use std::path::PathBuf;
use std::sync::Arc;

use wt_i18n::Texts;
use wt_ports::{RoomPort, RouletteFactory, RoulettePort};

#[derive(Clone)]
pub struct RouletteConfig {
    /// Holds `roulette.json`, `roulette-list.json` and `genres.json`, in the original's format.
    pub data_dir: PathBuf,
    /// Stremio's film catalogue. Tests must use a local copy.
    pub catalog: String,
    pub texts: Texts,
    /// Opens a web address for the user (trailers).
    pub open_url: Arc<dyn Fn(&str) + Send + Sync>,
}

pub const CATALOG: &str = "https://v3-cinemeta.strem.io";

pub struct Roulette {
    _private: (),
}

impl Roulette {
    pub fn new(config: RouletteConfig, room: Arc<dyn RoomPort>) -> Arc<Roulette> {
        let _ = (config, room);
        todo!()
    }

    /// For `Session::start`.
    pub fn factory(config: RouletteConfig) -> RouletteFactory {
        Box::new(move |room| Roulette::new(config, room))
    }
}

impl RoulettePort for Roulette {
    fn on_room(&self, _kind: &str, _msg: wt_protocol::Msg) {
        todo!()
    }

    fn on_page(&self, _kind: &str, _msg: wt_protocol::Msg) {
        todo!()
    }

    fn on_watched(&self, _imdb: &str) {
        todo!()
    }
}
