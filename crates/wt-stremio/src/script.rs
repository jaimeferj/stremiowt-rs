//! The script for Stremio's page, with what only this run knows filled in.

use base64::{Engine as _, prelude::BASE64_STANDARD as BASE64};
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

/// One style for each look, and what they have in common. docs/adr/five-looks.md
const LOOKS: &[(&str, &str)] = &[
    ("base", include_str!("../page/looks/base.css")),
    ("seats", include_str!("../page/looks/seats.css")),
    ("subtitles", include_str!("../page/looks/subtitles.css")),
    ("windows", include_str!("../page/looks/windows.css")),
    ("air", include_str!("../page/looks/air.css")),
    ("lights", include_str!("../page/looks/lights.css")),
];
const FONTS: &[(&str, &[u8])] = &[
    ("seats", include_bytes!("../page/looks/seats.woff2")),
    ("subtitles", include_bytes!("../page/looks/subtitles.woff2")),
    ("windows", include_bytes!("../page/looks/windows.woff2")),
    ("air", include_bytes!("../page/looks/air.woff2")),
    ("lights", include_bytes!("../page/looks/lights.woff2")),
];

fn looks() -> (String, String) {
    let (mut looks, mut fonts) = (Msg::new(), Msg::new());
    for (name, style) in LOOKS {
        looks.set(name, *style);
    }
    for (name, font) in FONTS {
        fonts.set(name, BASE64.encode(font));
    }
    let write = |all| json::write_msg(all).expect("strings can always be written");
    (write(&looks), write(&fonts))
}

/// `system` is `linux.js` or `windows.js`. The original fills in the other two in the same way, see `StremioApp.ReadInject`.
pub fn page(system: &str, texts: &Texts) -> String {
    let mut table = Msg::new();
    for (french, text) in texts.for_page() {
        table.set(french, text);
    }
    let table = json::write_msg(&table).expect("strings can always be written");
    let version = format!("{}/{}", env!("CARGO_PKG_VERSION"), texts.lang());
    let (looks, fonts) = looks();
    let inject = INJECT
        .replace("__WT_VERSION__", &version)
        .replace("__WT_I18N__", &table)
        .replace("__WT_LOOKS__", &looks)
        .replace("__WT_FONTS__", &fonts);
    let bridge = BRIDGE
        .replace("__WT_STOPPED__", STOPPED.trim_end())
        .replace("__WT_SYSTEM__", system);
    format!("{bridge}\n{inject}\n{HOST}\n{CAMERAS}\n{VOLUME}\n{STATS}\n{PING}\n{SUBTITLES}")
}
