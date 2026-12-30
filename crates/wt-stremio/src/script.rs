//! The script for Stremio's page, with what only this run knows filled in.

use wt_i18n::Texts;
use wt_protocol::{Msg, json};

const BRIDGE: &str = include_str!("../page/bridge.js");
const INJECT: &str = include_str!("../page/inject.js");
/// A function that stops the film, for before the page is loaded again.
pub const STOPPED: &str = include_str!("../page/stopped.js");
const HOST: &str = include_str!("../page/host.js");
const CAMERAS: &str = include_str!("../page/cameras.js");
const VOLUME: &str = include_str!("../page/volume.js");
const STATS: &str = include_str!("../page/stats.js");
const PING: &str = include_str!("../page/ping.js");
const SUBTITLES: &str = include_str!("../page/subtitles.js");

/// `system` is `linux.js` or `windows.js`. The original fills in the other two in the same way, see `StremioApp.ReadInject`.
pub fn page(system: &str, texts: &Texts) -> String {
    let mut table = Msg::new();
    for (french, text) in texts.for_page() {
        table.set(french, text);
    }
    let table = json::write_msg(&table).expect("strings can always be written");
    let version = format!("{}/{}", env!("CARGO_PKG_VERSION"), texts.lang());
    let inject = INJECT
        .replace("__WT_VERSION__", &version)
        .replace("__WT_I18N__", &table);
    let bridge = BRIDGE
        .replace("__WT_STOPPED__", STOPPED.trim_end())
        .replace("__WT_SYSTEM__", system);
    format!("{bridge}\n{inject}\n{HOST}\n{CAMERAS}\n{VOLUME}\n{STATS}\n{PING}\n{SUBTITLES}")
}
