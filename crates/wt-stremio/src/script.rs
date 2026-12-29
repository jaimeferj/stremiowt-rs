//! The two scripts, with what only this run knows filled in.

use std::fmt::Write;

use wt_i18n::Texts;
use wt_protocol::{Msg, json};

use crate::random_name;

const HOOK: &str = include_str!("../page/hook.mjs");
const BRIDGE: &str = include_str!("../page/bridge.js");
const INJECT: &str = include_str!("../page/inject.js");
const SUBTITLES: &str = include_str!("../page/subtitles.js");

/// What Stremio's page loads. The original fills these two in the same way, see `StremioApp.ReadInject`.
pub fn page(texts: &Texts) -> String {
    let mut table = Msg::new();
    for (french, text) in texts.for_page() {
        table.set(french, text);
    }
    let table = json::write_msg(&table).expect("strings can always be written");
    let version = format!("{}/{}", env!("CARGO_PKG_VERSION"), texts.lang());
    let inject = INJECT
        .replace("__WT_VERSION__", &version)
        .replace("__WT_I18N__", &table);
    format!("{BRIDGE}\n{inject}\n{SUBTITLES}")
}

/// The proxy settings that programs look for in their environment.
pub const PROXY_SETTINGS: [&str; 8] = [
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "all_proxy",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "ALL_PROXY",
];

pub struct Hook {
    /// In the page's address, and with that on Stremio's command line. It is random so that a website, or a program in
    /// a sandbox of its own, cannot ask Stremio's server for the page that has our address in it.
    pub mark: String,
    /// For `NODE_OPTIONS`.
    pub option: String,
}

/// For one start of the app, whose proxy listens on `port`. `theirs` are the person's own proxy settings, by name.
pub fn hook(script_address: &str, port: u16, theirs: &Msg) -> Hook {
    let mark = random_name();
    let theirs = json::write_msg(theirs).expect("strings can always be written");
    let hook = HOOK
        .replace("__WT_MARK__", &mark)
        .replace("__WT_SCRIPT__", script_address)
        .replace("__WT_PORT__", &port.to_string())
        .replace("__WT_THEIRS__", &theirs);
    let mut option = "--import=data:text/javascript,".to_owned();
    for byte in hook.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                option.push(char::from(byte));
            }
            _ => write!(option, "%{byte:02X}").expect("a String takes everything"),
        }
    }
    Hook { mark, option }
}
