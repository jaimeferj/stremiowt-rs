//! Messages sent to the room, one constructor each. The relay adds `from` to all of them but `presence`.
//!
//! What the page itself sends (`open`, `play`, `pause`, `seek`, `buffer`, a guest's `need-sync`) is posted
//! as the page wrote it, so it has no constructor here.

use crate::text::{cut_utf16, round1};
use crate::{Msg, Value};

/// Written by the relay, never by a client.
pub fn presence(joined: bool, who: &str, members: &[String]) -> Msg {
    Msg::typed("presence")
        .with("event", if joined { "join" } else { "leave" })
        .with("who", who)
        .with("members", members)
}

// ---- Playback and waiting ----

pub fn need_sync() -> Msg {
    Msg::typed("need-sync")
}

/// `state` is what the page's `state()` returned; its own keys stay first.
pub fn sync(state: Msg, force: bool) -> Msg {
    state.with("type", "sync").with("force", force)
}

/// "Host controls" switched on or off.
pub fn admin(on: bool) -> Msg {
    Msg::typed("admin").with("on", on)
}

/// `progress` maps a name to 0-100, in the order of `names`.
pub fn wait(names: &[String], progress: Msg) -> Msg {
    Msg::typed("wait")
        .with("names", names)
        .with("progress", progress)
}

/// Everyone is ready. `state` is the host's page state, if it is in a player. `resume_at` is where the last
/// person waited for ended up; it replaces the time and makes everyone line up closely.
pub fn go(paused: bool, state: Option<&Msg>, resume_at: Option<f64>) -> Msg {
    let mut go = Msg::typed("go").with("paused", paused);
    if let Some(state) = state {
        for key in ["time", "hash"] {
            go.set(key, state.get(key).cloned().unwrap_or(Value::Null));
        }
    }
    if let Some(time) = resume_at {
        go.set("time", time);
        go.set("exact", true);
    }
    go
}

/// Our source is too slow. Bytes per second, already rounded; all zero for a source with no peers at all.
pub fn slow(speed: f64, need: f64, peers: i32) -> Msg {
    Msg::typed("slow")
        .with("speed", speed)
        .with("need", need)
        .with("peers", peers)
}

// ---- People ----

pub fn chat(text: &str, gif: Option<&str>) -> Msg {
    Msg::typed("chat").with("text", text).with("gif", gif)
}

/// Which Stremio we use: `4`, `5` or `web`.
pub fn info(shell: &str) -> Msg {
    Msg::typed("info").with("shell", shell)
}

/// Whoever hears it answers with a [`pong`] that has the same `id` and `at`: whose question it is, and when it was asked by
/// the clock of whoever asks. Ours only.
pub fn ping(id: &str, at: i64) -> Msg {
    Msg::typed("rs-ping").with("id", id).with("at", at)
}

/// `to` is the name of whoever asked. Our relay gives it to nobody else.
pub fn pong(to: &str, id: &str, at: i64) -> Msg {
    Msg::typed("rs-pong")
        .with("to", to)
        .with("id", id)
        .with("at", at)
}

pub fn rating(imdb: &str, title: &str, rating: f64) -> Msg {
    Msg::typed("rating")
        .with("imdb", imdb)
        .with("title", title)
        .with("rating", rating)
}

// ---- Roulette ----

pub fn roulette_ask(round: i32, by: &str) -> Msg {
    Msg::typed("roulette-ask")
        .with("round", round)
        .with("by", by)
}

/// `genres` maps a genre to its weight, 0-1.
pub fn roulette_taste(round: i32, genres: Msg, titles: i32) -> Msg {
    Msg::typed("roulette-taste")
        .with("round", round)
        .with("genres", genres)
        .with("titles", titles)
}

pub fn roulette_check(round: i32, ids: &[String]) -> Msg {
    Msg::typed("roulette-check")
        .with("round", round)
        .with("ids", ids)
}

pub fn roulette_seen(round: i32, seen: &[String]) -> Msg {
    Msg::typed("roulette-seen")
        .with("round", round)
        .with("seen", seen)
}

/// Two people's tastes compared, in percent.
#[derive(Clone, Debug, PartialEq)]
pub struct Compat {
    pub a: String,
    pub b: String,
    pub pct: i32,
}

/// A film on the wheel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpinItem {
    pub id: String,
    pub name: String,
    pub year: Option<String>,
    pub poster: Option<String>,
    pub genres: Vec<String>,
    pub rating: f64,
    pub trailer: Option<String>,
}

/// `reels`, `picks`, `eliminated` and `winner` are indexes, the first three into `items`, `picks` and
/// `items`; see `docs/PROTOCOL.md`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spin {
    pub round: i32,
    pub by: String,
    pub mode: String,
    pub battle: bool,
    pub mystery: bool,
    pub reels: Vec<Vec<i32>>,
    pub picks: Vec<i32>,
    pub eliminated: Vec<i32>,
    pub winner: i32,
    pub common: Vec<String>,
    pub source: String,
    pub compat: Vec<Compat>,
    pub fits: Option<String>,
    pub veto_used: Vec<String>,
    pub items: Vec<SpinItem>,
}

/// Cuts names to 60, keeps 3 genres and one decimal of the rating, as the original does here.
pub fn roulette_spin(spin: &Spin) -> Msg {
    let compat: Vec<Msg> = spin
        .compat
        .iter()
        .map(|c| {
            Msg::new()
                .with("a", c.a.as_str())
                .with("b", c.b.as_str())
                .with("pct", c.pct)
        })
        .collect();
    let items: Vec<Msg> = spin
        .items
        .iter()
        .map(|f| {
            Msg::new()
                .with("id", f.id.as_str())
                .with("name", cut_utf16(&f.name, 60))
                .with("year", f.year.as_deref())
                .with("poster", f.poster.as_deref())
                .with("genres", &f.genres[..f.genres.len().min(3)])
                .with("rating", round1(f.rating))
                .with("trailer", f.trailer.as_deref())
        })
        .collect();
    Msg::typed("roulette-spin")
        .with("round", spin.round)
        .with("by", spin.by.as_str())
        .with("mode", spin.mode.as_str())
        .with("battle", spin.battle)
        .with("mystery", spin.mystery)
        .with("reels", spin.reels.clone())
        .with("picks", spin.picks.clone())
        .with("eliminated", spin.eliminated.clone())
        .with("winner", spin.winner)
        .with("common", spin.common.as_slice())
        .with("source", spin.source.as_str())
        .with("compat", compat)
        .with("fits", spin.fits.as_deref())
        .with("vetoUsed", spin.veto_used.as_slice())
        .with("items", items)
}

pub fn roulette_error() -> Msg {
    Msg::typed("roulette-error")
}

pub fn roulette_vote_open(round: i32, seconds: i32) -> Msg {
    Msg::typed("roulette-vote-open")
        .with("round", round)
        .with("seconds", seconds)
}

pub fn roulette_vote(round: i32, yes: bool) -> Msg {
    Msg::typed("roulette-vote")
        .with("round", round)
        .with("yes", yes)
}

/// `result` is `None` while the vote runs, then `yes`, `no` or `none`.
pub fn roulette_votes(round: i32, yes: i32, no: i32, result: Option<&str>) -> Msg {
    Msg::typed("roulette-votes")
        .with("round", round)
        .with("yes", yes)
        .with("no", no)
        .with("result", result)
}

pub fn roulette_veto(round: i32) -> Msg {
    Msg::typed("roulette-veto").with("round", round)
}

pub fn roulette_vetoed(by: &str) -> Msg {
    Msg::typed("roulette-vetoed").with("by", by)
}

pub fn roulette_open(id: &str, name: Option<&str>) -> Msg {
    Msg::typed("roulette-open")
        .with("id", id)
        .with("name", name)
}

pub fn roulette_react(emoji: &str) -> Msg {
    Msg::typed("roulette-react").with("e", emoji)
}

// ---- The room's list ----

pub fn roulette_list_get() -> Msg {
    Msg::typed("roulette-list-get")
}

pub fn roulette_list_add(id: &str) -> Msg {
    Msg::typed("roulette-list-add").with("id", id)
}

pub fn roulette_list_remove(id: &str) -> Msg {
    Msg::typed("roulette-list-remove").with("id", id)
}

/// A film of the shared list, kept by the host.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListFilm {
    pub id: String,
    pub name: Option<String>,
    pub year: Option<String>,
    pub poster: Option<String>,
    pub genres: Vec<String>,
    pub rating: f64,
    pub minutes: i32,
    pub trailer: Option<String>,
    pub by: Option<String>,
}

/// How the films of the list are written, and its series.
pub fn listed(films: &[ListFilm]) -> Vec<Msg> {
    films
        .iter()
        .map(|f| {
            Msg::new()
                .with("id", f.id.as_str())
                .with("name", f.name.as_deref())
                .with("year", f.year.as_deref())
                .with("poster", f.poster.as_deref())
                .with("genres", &f.genres[..f.genres.len().min(3)])
                .with("rating", round1(f.rating))
                .with("minutes", f.minutes)
                .with("trailer", f.trailer.as_deref())
                .with("by", f.by.as_deref())
        })
        .collect()
}

/// `note` is `full` or `notfound` when the last change was refused.
pub fn roulette_list(films: &[ListFilm], max: i32, note: Option<&str>) -> Msg {
    let mut msg = Msg::typed("roulette-list")
        .with("films", listed(films))
        .with("max", max);
    if let Some(note) = note {
        msg.set("note", note);
    }
    msg
}

// ---- The roulette together, ours only: `docs/adr/roulette-together.md` ----

/// Our program can do what the messages below say.
pub fn rs_roulette_here() -> Msg {
    Msg::typed("rs-roulette-here")
}

/// Asks the host to turn the wheel. `options` is what the page chose, as in its own `roulette`.
pub fn rs_roulette_start(options: &Msg) -> Msg {
    let mut msg = Msg::typed("rs-roulette-start");
    for key in ["mode", "battle", "mystery", "source", "genres"] {
        if let Some(value) = options.get(key) {
            msg.set(key, value.clone());
        }
    }
    msg
}

/// A [`roulette_spin`] with series in it. It has a name of its own, because the original would take them for films.
pub fn rs_roulette_spin(spin: &Msg, is_series: impl Fn(&str) -> bool) -> Msg {
    let items = spin.arr("items").unwrap_or(&[]).iter().map(|item| {
        let mut item = item.clone();
        if let Value::Obj(film) = &mut item
            && film.str("id").is_some_and(&is_series)
        {
            film.set("series", true);
        }
        item
    });
    let items: Vec<Value> = items.collect();
    spin.clone()
        .with("type", "rs-roulette-spin")
        .with("items", items)
}

pub fn rs_roulette_open(id: &str, name: Option<&str>) -> Msg {
    roulette_open(id, name).with("type", "rs-roulette-open")
}

/// Series of the list, from place `at` on. The list is whole once there is no `more`.
pub fn rs_roulette_list(at: i32, series: &[ListFilm], more: bool) -> Msg {
    Msg::typed("rs-roulette-list")
        .with("at", at)
        .with("series", listed(series))
        .with("more", more)
}

pub fn rs_roulette_list_add(id: &str) -> Msg {
    Msg::typed("rs-roulette-list-add").with("id", id)
}

pub fn rs_roulette_list_remove(id: &str) -> Msg {
    Msg::typed("rs-roulette-list-remove").with("id", id)
}

// ---- A subtitle for everyone, `docs/SUBTITLES.md`. Ours: the original drops these. ----

/// The subtitle one person chose for everyone. Its address is never in here: it may hold the key of an account.
#[derive(Clone, Debug, PartialEq)]
pub struct Subtitle {
    pub id: String,
    /// Of two, the higher one counts, and then the higher `id`.
    pub seq: i64,
    pub by: String,
    /// The film or episode, as the page names it.
    pub video: String,
    /// Of the film, in milliseconds.
    pub length: f64,
    pub name: String,
    pub lang: String,
    pub source: SubtitleSource,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SubtitleSource {
    /// A short hash to look for it in a list, and the full one of its text to be sure. A file from the disk is in
    /// no list.
    Text {
        item_hash: Option<String>,
        text_hash: String,
    },
    /// Inside the video: track `at` of `of`.
    Track { at: i32, of: i32 },
}

/// `to` names the newcomer it is said again for.
pub fn subtitle(subtitle: &Subtitle, to: Option<&str>) -> Msg {
    let msg = Msg::typed("rs-subtitle")
        .with("id", subtitle.id.as_str())
        .with("seq", subtitle.seq)
        .with("by", subtitle.by.as_str())
        .with("to", to)
        .with("video", subtitle.video.as_str())
        .with("length", subtitle.length)
        .with("name", subtitle.name.as_str())
        .with("lang", subtitle.lang.as_str());
    match &subtitle.source {
        SubtitleSource::Text {
            item_hash,
            text_hash,
        } => msg
            .with("kind", "text")
            .with("itemHash", item_hash.as_deref())
            .with("textHash", text_hash.as_str()),
        SubtitleSource::Track { at, of } => {
            msg.with("kind", "track").with("at", *at).with("of", *of)
        }
    }
}

/// Asks `to` for the text, from piece `next` on.
pub fn subtitle_get(id: &str, to: &str, next: i32) -> Msg {
    Msg::typed("rs-subtitle-get")
        .with("id", id)
        .with("to", to)
        .with("next", next)
}

pub fn subtitle_part(id: &str, n: i32, of: i32, data: &str) -> Msg {
    Msg::typed("rs-subtitle-part")
        .with("id", id)
        .with("n", n)
        .with("of", of)
        .with("data", data)
}

/// `how` is `heard` at once, then `list`, `file`, `inside` or `no`, and only then there is a `why`.
pub fn subtitle_got(id: &str, how: &str, why: Option<&str>) -> Msg {
    Msg::typed("rs-subtitle-got")
        .with("id", id)
        .with("how", how)
        .with("why", why)
}
