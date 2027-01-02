//! Messages for the script in Stremio's page (`window.__wt.onNode`), one constructor each.
//!
//! Playback messages from the room go to the page as received, with [`received_at`] added. `inject.js`
//! must keep understanding everything here, so shapes follow the original too.

use crate::room::{self, Subtitle};
use crate::{Msg, Value};

/// Adds when this machine got the message (Unix milliseconds); the page adds the delay since then to `time`.
pub fn received_at(msg: Msg, unix_ms: i64) -> Msg {
    msg.with("receivedAt", unix_ms)
}

pub fn status(room: &str, connected: bool, members: &[String], admin: bool, host: bool) -> Msg {
    Msg::typed("status")
        .with("room", room)
        .with("connected", connected)
        .with("members", members)
        .with("admin", admin)
        .with("host", host)
}

pub fn admin(on: bool, is_host: bool) -> Msg {
    Msg::typed("admin").with("on", on).with("isHost", is_host)
}

pub fn toast(text: &str) -> Msg {
    Msg::typed("toast").with("text", text)
}

pub fn chat(from: &str, mine: bool, text: &str, gif: Option<&str>) -> Msg {
    Msg::typed("chat")
        .with("from", from)
        .with("mine", mine)
        .with("text", text)
        .with("gif", gif)
}

/// `names` holds the literal `toi` for ourselves, in every language: the page translates it.
pub fn wait(names: &[String], mine: bool, progress: Msg) -> Msg {
    Msg::typed("wait")
        .with("names", names)
        .with("mine", mine)
        .with("progress", progress)
}

/// How a GIF search ended.
pub enum Gifs {
    Results(Vec<Gif>),
    /// No GIF server set up.
    Off,
    Error,
}

pub struct Gif {
    pub gif: String,
    pub preview: String,
}

/// `id` is the page's own number for the search, returned as is.
pub fn gifs(id: Value, outcome: Gifs) -> Msg {
    let reply = Msg::typed("gifs").with("id", id);
    match outcome {
        Gifs::Results(list) => {
            let list: Vec<Msg> = list
                .iter()
                .map(|g| {
                    Msg::new()
                        .with("gif", g.gif.as_str())
                        .with("preview", g.preview.as_str())
                })
                .collect();
            reply.with("results", list)
        }
        Gifs::Off => reply.with("off", true),
        Gifs::Error => reply.with("error", true),
    }
}

// ---- Roulette ----

pub fn roulette_wait(by: &str) -> Msg {
    Msg::typed("roulette-wait").with("by", by)
}

/// How often the wheel chose, and how often it was right, on this machine.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RouletteStats {
    pub picks: i32,
    pub good: i32,
    pub rated: i32,
}

/// The room's `roulette-spin` plus what only concerns the person looking at it.
pub fn roulette_spin(spin: &Msg, host: bool, veto_left: bool, stats: RouletteStats) -> Msg {
    spin.clone()
        .with("host", host)
        .with("vetoLeft", veto_left)
        .with(
            "stats",
            Msg::new()
                .with("picks", stats.picks)
                .with("good", stats.good)
                .with("rated", stats.rated),
        )
}

pub fn roulette_open(id: &str, picks: i32) -> Msg {
    Msg::typed("roulette-open")
        .with("id", id)
        .with("picks", picks)
}

pub fn roulette_feedback_ask(name: &str) -> Msg {
    Msg::typed("roulette-feedback-ask").with("name", name)
}

pub fn roulette_react(emoji: &str, from: &str) -> Msg {
    Msg::typed("roulette-react")
        .with("e", emoji)
        .with("from", from)
}

pub fn roulette_list(list: &Msg, host: bool) -> Msg {
    list.clone().with("host", host)
}

/// What the page offers besides the original's roulette. `start`: we can turn the wheel. `series`: the list takes series,
/// and these are in it.
pub fn rs_roulette(start: bool, series: bool, items: Vec<Msg>) -> Msg {
    Msg::typed("rs-roulette")
        .with("start", start)
        .with("series", series)
        .with("items", items)
}

// ---- A subtitle for everyone, `docs/SUBTITLES.md` ----

/// `back`: this person went back to their own, so it is not to be applied again by itself.
pub fn subtitle(subtitle: &Subtitle, mine: bool, back: bool) -> Msg {
    room::subtitle(subtitle, None)
        .with("type", "subtitle")
        .with("mine", mine)
        .with("back", back)
}

pub fn subtitle_text(id: &str, text: &str) -> Msg {
    Msg::typed("subtitle-text")
        .with("id", id)
        .with("text", text)
}

/// Nobody sent the text.
pub fn subtitle_lost(id: &str) -> Msg {
    Msg::typed("subtitle-lost").with("id", id)
}

/// How it went for someone else with the subtitle we shared. `how` as in the room, or `silent`.
pub fn subtitle_got(id: &str, from: &str, how: &str, why: Option<&str>) -> Msg {
    Msg::typed("subtitle-got")
        .with("id", id)
        .with("from", from)
        .with("how", how)
        .with("why", why)
}

/// The script call that hands `msg` to the page.
pub fn deliver(msg: &Msg) -> Result<String, crate::json::JsonError> {
    Ok(format!(
        "window.__wt && window.__wt.onNode({})",
        crate::json::write_msg(msg)?
    ))
}
