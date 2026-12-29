//! What `inject.js` does in Stremio's page, as far as a session can tell, with a video player that only counts time.
//!
//! No clock and no I/O: every call says what time it is, and what the script sends with `__wtSend` waits in
//! [`Script::take_said`]. The names of the original's variables are kept, so the two can be read side by side.
//!
//! The videos are made up. The source in a link says what the player loads: 40 hexadecimal digits are a torrent, read
//! through Stremio's own server; anything else is a private link, such as a debrid service's. With
//! [`Script::local_files`] it is a file on this computer instead, which the script lets others open.

use wt_protocol::{Msg, Value, json};

use crate::text::js;

const LOAD_QUIET_MS: i64 = 1500;
const SEEK_EPS_FORCED: f64 = 1000.0;
/// How far from the host a page stays without being moved.
pub const SEEK_EPS_SYNC: f64 = 2500.0;
const SEEK_EPS_EXACT: f64 = 300.0;
// Ours, see [`Script::ours`].
const STANDING_EPS: f64 = 50.0;
const PLAYING_EPS: f64 = 40.0;
const CLOSE_MS: f64 = 10_000.0;
const CLOSE_MOST: f64 = 0.05;
const CROSSING_MS: i64 = 1500;
/// Long before anything.
const NEVER: i64 = i64::MIN / 2;
const REOPEN_GUARD_MS: i64 = 10_000;
const BUFFER_REPORT_MS: i64 = 800;
const FILL_MARGINS: [f64; 4] = [3000.0, 8000.0, 15_000.0, 30_000.0];
const STALL_MEMORY_MS: i64 = 5 * 60_000;
const WATCHED_RATIO: f64 = 0.85;
const TICK_MS: i64 = 250;
/// What a player has loaded beyond its position while nothing goes wrong.
const LOADED_AHEAD: f64 = 30_000.0;
/// Stremio Web tells of its own changes a little later; the script does not take those for the user's.
const QUIET_MS: i64 = 900;
const OURS_MS: i64 = 10_000;
const TYPES: [&str; 5] = ["movie", "series", "channel", "tv", "other"];

/// From a link to the player asking for its video.
const START_MS: i64 = 50;
/// The roulette's wheel turns for several seconds in the original; only the host's page telling its end matters.
const WHEEL_MS: i64 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    /// Stremio 4: `app.strem.io` in Qt.
    Four,
    /// Stremio 5: `web.stremio.com` in WebView2.
    Five,
    /// The same page in an ordinary browser.
    Web,
}

impl Shell {
    fn new_ui(self) -> bool {
        self != Shell::Four
    }

    /// Where the page says it is.
    pub fn url(self) -> &'static str {
        if self.new_ui() {
            "https://web.stremio.com/"
        } else {
            "https://app.strem.io/shell-v4.4/"
        }
    }
}

/// Stremio's video player.
#[derive(Clone, Debug, Default)]
struct Device {
    /// 0 until the video is known.
    length: f64,
    /// Where it was at `since`.
    at: f64,
    since: i64,
    paused: bool,
    /// Out of data in the middle of the video.
    stalled: bool,
    /// Loaded beyond the current position in Stremio Web and Stremio 5.
    ahead: f64,
    /// How much faster than normal the film plays.
    faster: f64,
}

impl Device {
    fn time(&self, now: i64) -> f64 {
        if self.length <= 0.0 || self.paused || self.stalled {
            return self.at;
        }
        (self.at + (now - self.since) as f64 * (1.0 + self.faster)).min(self.length)
    }

    fn set(&mut self, now: i64, change: impl FnOnce(&mut Self)) {
        self.at = self.time(now);
        self.since = now;
        change(self);
    }

    fn state(&self) -> u8 {
        match self {
            d if d.length <= 0.0 => 1,
            d if d.stalled => 2,
            d if d.paused => 4,
            _ => 3,
        }
    }
}

/// A playback message kept until the video is ready.
#[derive(Clone, Debug)]
struct Order {
    kind: String,
    force: bool,
    exact: bool,
    paused: bool,
    time: Option<f64>,
    received_at: f64,
    timed: bool,
    doubt: Option<f64>,
}

impl Order {
    fn of(msg: &Msg) -> Self {
        Self {
            kind: msg.kind().unwrap_or_default().to_owned(),
            force: truthy(msg.get("force")),
            exact: truthy(msg.get("exact")),
            paused: truthy(msg.get("paused")),
            time: number(msg.get("time")),
            received_at: number(msg.get("receivedAt")).unwrap_or(0.0),
            timed: truthy(msg.get("timed")),
            doubt: number(msg.get("doubt")),
        }
    }
}

/// A reserve of video while the others wait.
#[derive(Clone, Debug)]
struct Fill {
    margin: f64,
    best: f64,
    grew_at: i64,
    sent: i64,
    sent_at: i64,
}

impl Fill {
    fn new(margin: f64, now: i64) -> Self {
        Self {
            margin,
            best: -1.0,
            grew_at: now,
            sent: 0,
            sent_at: 0,
        }
    }
}

/// Where the host wants this page to stand before a common start.
#[derive(Clone, Debug)]
struct Preparing {
    id: i64,
    time: f64,
    hash: Option<String>,
    jumps: u8,
    fill: Fill,
}

/// The film stands here until `at`, when it is to go on at `time`.
#[derive(Clone, Copy, Debug)]
struct Start {
    at: f64,
    time: f64,
    /// What is left then is for the speed.
    close: bool,
}

/// One second after a common start: how far off is this film?
#[derive(Clone, Copy, Debug)]
struct Measure {
    due: f64,
    start: Start,
    lead: f64,
    trip: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Opened {
    No,
    Player,
    Detail,
}

/// An expression's value, as `Runtime.evaluate` tells it.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Undefined,
    /// JSON text.
    Value(String),
}

/// The page: Stremio's address and player, and the script once someone installed it.
#[derive(Debug)]
pub struct Script {
    pub shell: Shell,
    /// How long every video is, and how long it takes until the player knows.
    pub length: f64,
    pub load_ms: i64,
    /// Whether a source that is no torrent is a file on this computer: for a room with a real Stremio, which plays such files.
    pub local_files: bool,
    /// Our own script, and not the original's: it closes small gaps too (`docs/adr/stay-close.md`), and what the person did
    /// here is not undone by what the host said before (`docs/adr/own-action-counts.md`).
    ours: bool,
    /// What Stremio remembers as watched: the JSON the original's history script would return.
    pub history: String,
    /// Expressions the page did not understand. A test should end with none.
    pub unknown: Vec<String>,
    version: Option<String>,
    needs_reload: bool,
    said: Vec<String>,

    now: i64,
    ticked_at: i64,
    location: String,
    device: Device,
    /// Stremio Web: whether there is a `<video>` already.
    video: bool,
    load_at: Option<i64>,
    length_at: Option<i64>,

    loading: bool,
    ready_at: i64,
    pending: Option<Order>,
    remote_open_key: Option<String>,
    last_open: Option<(String, i64)>,
    was_following: bool,
    admin_lock: bool,
    buf_since: i64,
    buf_reported: bool,
    buf_reported_at: i64,
    buf_stall: bool,
    no_video_since: i64,
    waiting: bool,
    stalls: Vec<i64>,
    waited_for: bool,
    fill: Option<Fill>,
    room_size: i64,
    watched_key: Option<String>,
    loaded_key: Option<String>,
    private: bool,
    quiet_until: i64,
    want_time: Option<(f64, i64)>,
    want_paused: Option<(bool, i64)>,
    /// `setTimeout`s.
    navigate: Option<(i64, String, String)>,
    resync_at: Option<i64>,
    wheel_stops: Option<(i64, Value)>,

    // Ours. The person's own speed is always 1 here.
    clock_host: Option<String>,
    me: String,
    serial: i64,
    action: Option<i64>,
    held: bool,
    preparing: Option<Preparing>,
    start: Option<Start>,
    measuring: Option<Measure>,
    trend: i32,
    last_hold: i64,
    acted: i64,
    stood: Option<f64>,
    until: Option<f64>,
    host: Option<Host>,
}

/// Where the host's film was, and when.
#[derive(Clone, Copy, Debug)]
struct Host {
    time: f64,
    at: f64,
}

impl Script {
    pub fn new(shell: Shell, now: i64) -> Self {
        Self {
            shell,
            length: 7_200_000.0,
            load_ms: 200,
            local_files: false,
            ours: false,
            history: "[]".to_owned(),
            unknown: Vec::new(),
            version: None,
            needs_reload: false,
            said: Vec::new(),
            now,
            ticked_at: now,
            location: "#/".to_owned(),
            device: Device::default(),
            video: false,
            load_at: None,
            length_at: None,
            loading: false,
            ready_at: 0,
            pending: None,
            remote_open_key: None,
            last_open: None,
            was_following: false,
            admin_lock: false,
            buf_since: 0,
            buf_reported: false,
            buf_reported_at: 0,
            buf_stall: false,
            no_video_since: 0,
            waiting: false,
            stalls: Vec::new(),
            waited_for: false,
            fill: None,
            room_size: -1,
            watched_key: None,
            loaded_key: None,
            private: false,
            quiet_until: 0,
            want_time: None,
            want_paused: None,
            navigate: None,
            resync_at: None,
            wheel_stops: None,
            clock_host: None,
            me: String::new(),
            serial: now,
            action: None,
            held: false,
            preparing: None,
            start: None,
            measuring: None,
            trend: 0,
            last_hold: NEVER,
            acted: NEVER,
            stood: None,
            until: None,
            host: None,
        }
    }

    /// A new page of the same Stremio. `script` is what it runs before anything else, if someone asked for that.
    pub fn reload(&mut self, now: i64, script: Option<&str>) {
        let old = std::mem::replace(self, Self::new(self.shell, now));
        self.length = old.length;
        self.load_ms = old.load_ms;
        self.local_files = old.local_files;
        self.ours = old.ours;
        self.history = old.history;
        self.unknown = old.unknown;
        self.said = old.said;
        if let Some(script) = script {
            self.install(script, false);
        }
        if self.ours {
            self.say(Msg::typed("rs-clock").with("what", "new"));
        }
        // Back to where it was, and the player starts over.
        self.go_to(&old.location);
    }

    /// The script in the page, as if whoever links to it had put it there from the start.
    pub fn install_plain(&mut self, version: &str) {
        self.ours = true;
        self.version = Some(version.to_owned());
    }

    fn install(&mut self, source: &str, late: bool) {
        // `if (window.__wt) return;`
        if self.version.is_some() {
            return;
        }
        let version = source
            .split_once("const VERSION = '")
            .and_then(|(_, rest)| rest.split_once('\''));
        if let Some((version, _)) = version {
            self.version = Some(version.to_owned());
            self.ours = source.contains("stremiowt-rs:");
            self.needs_reload = late && self.shell == Shell::Five;
        }
    }

    /// What `__wtSend` got since the last call.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    fn say(&mut self, msg: Msg) {
        if self.version.is_some() {
            self.said.push(js(&Value::Obj(msg)));
        }
    }

    // What a test can look at.

    pub fn location(&self) -> &str {
        &self.location
    }

    pub fn in_player(&self) -> bool {
        self.location.starts_with("#/player/")
    }

    /// The video can be paused and moved, and the script shares it.
    pub fn is_playing_something(&self) -> bool {
        self.in_player() && self.device.length > 0.0 && !self.loading
    }

    /// Nobody waits for anybody: what a room does by itself while films load is over.
    pub fn waits_for_nobody(&self) -> bool {
        let waits = self.waiting || self.waited_for;
        let loads = self.loading || self.buf_reported || self.fill.is_some();
        !waits && !loads
    }

    pub fn paused(&self) -> bool {
        self.device.paused
    }

    pub fn time(&self) -> f64 {
        self.device.time(self.now)
    }

    // What the user does.

    /// Anything outside this page's own code: a click on a film, on "back", on a link.
    pub fn go(&mut self, now: i64, hash: &str) {
        self.run(now);
        self.go_to(hash);
    }

    pub fn pause(&mut self, now: i64, paused: bool) {
        self.run(now);
        if !self.in_player() || self.device.length <= 0.0 || self.device.paused == paused {
            return;
        }
        let ours = |(v, at): (bool, i64)| self.now - at < OURS_MS && v == paused;
        let ignored = self.shell == Shell::Web
            && (self.want_paused.is_some_and(ours) || self.now < self.quiet_until);
        self.on_own_action();
        self.device.set(self.now, |d| d.paused = paused);
        if ignored || !self.shares_changes() {
            return;
        }
        self.cancel_start(false);
        self.held = false;
        self.acted = self.now;
        let kind = if paused { "pause" } else { "play" };
        let time = self.time();
        self.say_with_ids(Msg::typed(kind).with("time", time));
    }

    pub fn seek(&mut self, now: i64, to: f64) {
        self.run(now);
        if !self.in_player() || self.device.length <= 0.0 {
            return;
        }
        let ours = |(v, at): (f64, i64)| self.now - at < OURS_MS && (v - to).abs() < 1500.0;
        let ignored = self.shell == Shell::Web
            && (self.want_time.is_some_and(ours) || self.now < self.quiet_until);
        self.on_own_action();
        self.device.set(self.now, |d| d.at = to);
        if ignored || !self.shares_changes() {
            return;
        }
        self.cancel_start(true);
        self.acted = self.now;
        let paused = self.device.paused;
        self.say_with_ids(Msg::typed("seek").with("time", to).with("paused", paused));
    }

    /// The video runs out of data, or has some again.
    pub fn stall(&mut self, now: i64, stalled: bool) {
        self.run(now);
        self.device.set(self.now, |d| d.stalled = stalled);
    }

    /// The player gets out of step without telling, as real ones do.
    pub fn drift(&mut self, now: i64, ms: f64) {
        self.run(now);
        self.device.set(self.now, |d| d.at += ms);
    }

    pub fn ahead(&mut self, now: i64, ms: f64) {
        self.run(now);
        self.device.ahead = ms;
    }

    /// A button of the script's own: chat, GIFs, roulette.
    pub fn send(&mut self, now: i64, msg: Msg) {
        self.run(now);
        self.say(msg);
    }

    // What a session does.

    pub fn eval(&mut self, now: i64, js_text: &str) -> Answer {
        self.run(now);
        let value = |v: Value| Answer::Value(js(&v));
        if js_text.contains("const VERSION = '") {
            self.install(js_text, true);
            return Answer::Undefined;
        }
        if js_text.contains("localStorage") {
            return Answer::Value(self.history.clone());
        }
        if let Some(text) = message_in(js_text) {
            match json::parse_msg(text) {
                Ok(Some(msg)) if self.version.is_some() => self.on_node(&msg),
                Ok(Some(_)) => {}
                _ => self.unknown.push(js_text.to_owned()),
            }
            return Answer::Undefined;
        }
        let there = self.version.is_some();
        if js_text.contains(".state()") {
            return if there {
                value(self.state())
            } else {
                Answer::Undefined
            };
        }
        if js_text.contains(".duration") {
            let known = if there { self.device.length } else { 0.0 };
            return value(known.into());
        }
        if js_text.contains(".shell") {
            return value(match self.shell {
                _ if !there => Value::Null,
                Shell::Four => "4".into(),
                Shell::Five => "5".into(),
                Shell::Web => "web".into(),
            });
        }
        if js_text.contains(".needsReload") {
            return value(self.needs_reload.into());
        }
        if js_text.contains(".version") {
            return self
                .version
                .as_ref()
                .map_or(Answer::Undefined, |v| value(v.into()));
        }
        self.unknown.push(js_text.to_owned());
        Answer::Undefined
    }

    /// The address is the next film's already, and the player still has the last one.
    fn is_next_film(&self) -> bool {
        self.ours
            && self.shell == Shell::Five
            && (self.loaded_key.as_ref()).is_some_and(|key| *key != video_key(&self.location))
    }

    fn state(&self) -> Value {
        if !self.is_playing_something() || self.is_next_film() {
            return Value::Null;
        }
        let mut msg = self.ids();
        let (paused, time) = self.start.map_or_else(
            || (self.device.paused, self.time()),
            |s| (false, (s.time + self.now as f64 - s.at).max(0.0)),
        );
        msg.set("paused", paused);
        msg.set("time", time);
        msg.set("length", self.device.length);
        Value::Obj(msg)
    }

    // The script's clock.

    /// Lives up to `now`. Late callers see the same as frequent ones.
    pub fn run(&mut self, now: i64) {
        while self.now < now {
            self.now = (self.now + 10).min(now);
            self.step();
        }
    }

    fn due(&self, at: Option<i64>) -> bool {
        at.is_some_and(|at| self.now >= at)
    }

    fn step(&mut self) {
        if let Some(start) = self.start.take_if(|s| self.now as f64 >= s.at) {
            self.go_on();
            if start.close && self.shell == Shell::Five {
                self.close(start.time + self.now as f64 - start.at - self.time());
            }
        }
        if let Some(m) = self.measuring.take_if(|m| self.now as f64 >= m.due)
            && self.is_playing_something()
        {
            let gap = self.time() - m.start.time - (self.now as f64 - m.start.at);
            self.say(
                Msg::typed("rs-clock")
                    .with("what", "started")
                    .with("lead", m.lead)
                    .with("trip", m.trip)
                    .with("gap", gap.round()),
            );
        }
        if (self.until).is_some_and(|until| self.now as f64 >= until || self.device.state() != 3) {
            self.own_speed();
        }
        if let Some((_, key, target)) = self.navigate.take_if(|(at, ..)| self.now >= *at)
            && self.remote_open_key.as_ref() == Some(&key)
        {
            self.go_to(&target);
        }
        if self.due(self.load_at) {
            self.load_at = None;
            self.on_loadfile();
        }
        if self.due(self.length_at) {
            self.length_at = None;
            let length = self.length;
            self.device.set(self.now, |d| d.length = length);
        }
        if self.due(self.resync_at) {
            self.resync_at = None;
            self.say(Msg::typed("need-sync"));
        }
        if let Some((_, round)) = self.wheel_stops.take_if(|(at, _)| self.now >= *at) {
            self.say(Msg::typed("roulette-done").with("round", round));
        }
        if self.now - self.ticked_at >= TICK_MS {
            self.ticked_at = self.now;
            if self.version.is_some() {
                self.tick();
            }
        }
    }

    fn tick(&mut self) {
        self.line_up();
        self.report_buffering();
        self.check_watched();
        if !self.in_player() {
            self.loading = false;
            self.loaded_key = Some(String::new());
            return;
        }
        if !self.loading || self.device.length <= 0.0 {
            return;
        }
        if self.ready_at == 0 {
            self.ready_at = self.now;
        }
        if self.now - self.ready_at < LOAD_QUIET_MS {
            return;
        }
        self.loading = false;
        if let Some(order) = self.pending.take() {
            self.apply_state(&order);
        }
        if self.was_following {
            self.say(Msg::typed("need-sync"));
        }
        if self.waiting {
            self.silent_pause();
        }
    }

    // Stremio itself.

    fn go_to(&mut self, hash: &str) {
        if self.location == hash {
            return;
        }
        self.location = hash.to_owned();
        self.load_at = None;
        self.length_at = None;
        let source = self.source();
        if self.in_player() {
            if self.shell.new_ui() {
                // The script reads the torrent from the compressed source in the link.
                self.report_torrent(source.as_deref().unwrap_or_default());
            }
            self.load_at = source.map(|_| self.now + START_MS);
        } else {
            self.device = Device::default();
            self.video = false;
        }
    }

    /// What the player loads for the link it is on.
    fn source(&self) -> Option<String> {
        let parts: Vec<&str> = no_query(&self.location).split('/').collect();
        if !self.in_player() {
            return None;
        }
        let source = dec(parts.get(if self.shell.new_ui() { 2 } else { 5 })?);
        if source.is_empty() {
            return None;
        }
        Some(if is_torrent(&source) {
            format!("http://127.0.0.1:11470/{source}/0")
        } else if self.local_files {
            "http://127.0.0.1:8798/film.mp4".to_owned()
        } else {
            format!("https://files.example/{source}.mkv")
        })
    }

    fn on_loadfile(&mut self) {
        let Some(source) = self.source() else { return };
        let key = video_key(&self.location);
        self.device = Device {
            ahead: LOADED_AHEAD,
            ..Device::default()
        };
        self.video = true;
        self.length_at = Some(self.now + self.load_ms);
        if self.version.is_none() {
            return;
        }
        if self.shell == Shell::Web && self.loaded_key.as_ref() == Some(&key) {
            self.loading = true;
            self.ready_at = 0;
            return;
        }
        let place = self.preparing.take();
        self.cancel_start(false);
        self.preparing = place.map(|p| Preparing {
            jumps: 0,
            fill: Fill::new(FILL_MARGINS[0], self.now),
            ..p
        });
        self.held = false;
        self.action = None;
        self.until = None;
        self.host = None;
        self.stood = None;
        self.loading = true;
        self.ready_at = 0;
        self.loaded_key = Some(key.clone());
        self.private = !source.starts_with("http://127.0.0.1:");
        self.report_torrent(&source);
        self.was_following = self.remote_open_key.as_ref() == Some(&key);
        let followed = if self.was_following {
            " (lancé par un autre)"
        } else {
            ""
        };
        self.say(Msg::typed("debug").with("text", format!("chargement de {key}{followed}")));
        self.remote_open_key = None;
        self.watched_key = None;
        if self.was_following {
            return;
        }
        if self.admin_lock {
            return self.blocked();
        }
        let private = self.private;
        self.say_with_ids(Msg::typed("open").with("private", private));
    }

    // The script's functions, in its order.

    /// Whether a change made by the user goes to the others.
    fn shares_changes(&mut self) -> bool {
        if self.version.is_none() || self.loading || !self.in_player() || self.is_next_film() {
            return false;
        }
        if self.admin_lock {
            self.blocked();
            return false;
        }
        true
    }

    fn shared_hash(&self) -> String {
        let key = video_key(&self.location);
        if !self.shell.new_ui() && !self.private {
            self.location.clone()
        } else if self.private && key.split('/').nth(2) == Some("other") {
            "#/player/other/prive".to_owned()
        } else {
            key
        }
    }

    fn ids(&self) -> Msg {
        let ids = Msg::new().with("hash", self.shared_hash());
        if self.shell.new_ui() && !self.private && self.in_player() {
            return ids.with("v5", no_query(&self.location));
        }
        ids
    }

    fn say_with_ids(&mut self, mut msg: Msg) {
        for (key, value) in self.ids().iter() {
            msg.set(key, value.clone());
        }
        if self
            .clock_host
            .as_ref()
            .is_some_and(|host| *host != self.me)
            && matches!(msg.kind(), Some("play" | "pause" | "seek"))
        {
            self.serial += 1;
            self.action = Some(self.serial);
            msg.set("rsClock", self.serial);
        }
        self.say(msg);
    }

    fn source_for(&self, msg: &Msg) -> Option<String> {
        let source = if self.shell.new_ui() {
            msg.str("v5")
        } else {
            msg.str("hash")
                .filter(|h| h.split('/').nth(5).is_some_and(|s| !s.is_empty()))
        };
        source.filter(|s| !s.is_empty()).map(str::to_owned)
    }

    fn report_torrent(&mut self, url: &str) {
        let torrent = url.split('/').find(|p| is_torrent(p));
        self.say(
            Msg::typed("torrent")
                .with("hash", torrent.map(str::to_lowercase))
                .with("idx", 0),
        );
    }

    fn blocked(&mut self) {
        self.resync_at = Some(self.now + 400);
    }

    /// Ours asks where everyone is: what the person did just before may already have been refused.
    fn lock(&mut self, on: bool) {
        if self.ours
            && on
            && !self.admin_lock
            && match self.clock_host {
                Some(_) => self.action.is_some(),
                None => self.now < self.acted + CROSSING_MS,
            }
        {
            self.action = None;
            self.acted = NEVER;
            self.blocked();
        }
        self.admin_lock = on;
    }

    fn set_device_time(&mut self, to: f64) {
        self.own_speed();
        self.quiet_until = self.now + QUIET_MS;
        self.want_time = Some((to, self.now));
        self.device.set(self.now, |d| d.at = to);
    }

    fn set_device_paused(&mut self, paused: bool) {
        self.own_speed();
        self.quiet_until = self.now + QUIET_MS;
        self.want_paused = Some((paused, self.now));
        self.device.set(self.now, |d| d.paused = paused);
    }

    /// The host said it less than so long after what the person did here last.
    fn early(&self, order: &Order, ms: i64) -> bool {
        order.kind == "sync" && order.received_at < (self.acted + ms) as f64
    }

    fn apply_state(&mut self, order: &Order) {
        let paused = match order.kind.as_str() {
            "pause" => true,
            "play" => false,
            _ => order.paused,
        };
        let easy = order.kind == "sync" && !order.force;
        let late = if !paused && order.received_at != 0.0 {
            self.now as f64 - order.received_at
        } else {
            0.0
        };
        let target = order.time.map(|t| t + late);
        let near = self.ours
            && self.shell == Shell::Five
            && (self.clock_host.is_some() || !self.early(order, CROSSING_MS));
        let eps = match order {
            _ if near && paused && target != self.stood => STANDING_EPS,
            o if o.exact => SEEK_EPS_EXACT,
            o if near && self.clock_host.is_some() && o.timed && self.device.paused && !paused => {
                SEEK_EPS_EXACT
            }
            _ if easy => SEEK_EPS_SYNC,
            _ => SEEK_EPS_FORCED,
        };
        let behind = target.map_or(0.0, |t| t - self.time());
        if self.shell == Shell::Web
            && easy
            && !paused
            && behind > eps
            && behind > self.device.ahead
            && self.room_size != 1
        {
            return self.lag_behind();
        }
        if let Some(target) = target
            && (self.time() - target).abs() > eps
        {
            self.set_device_time(target.min(self.device.length - 1000.0).max(0.0));
        }
        self.held = false;
        if self.device.paused != paused {
            self.set_device_paused(paused);
        }
        if near {
            self.stood = target.filter(|_| paused);
            self.follow(order, paused);
        }
    }

    // What `mpv` does in our script.

    fn own_speed(&mut self) {
        if self.until.take().is_some() {
            self.device.set(self.now, |d| d.faster = 0.0);
        }
    }

    fn on_own_action(&mut self) {
        self.own_speed();
        self.host = None;
        self.stood = None;
    }

    fn follow(&mut self, order: &Order, paused: bool) {
        let time = order.time.filter(|_| order.timed && !paused);
        let Some(time) = time.filter(|_| order.kind == "sync") else {
            self.host = None;
            return self.own_speed();
        };
        let at = order.received_at;
        let said = Host { time, at };
        let before = self.host.replace(said).unwrap_or(said);
        let passed = at - before.at;
        let gained = time - before.time - passed;
        if gained.abs() > CLOSE_MOST * passed + PLAYING_EPS {
            return self.own_speed();
        }
        let gap = time + self.now as f64 - at - self.time();
        if self.clock_host.is_some() && !order.force && self.device.state() == 3 {
            let sign = if gap.abs() > PLAYING_EPS {
                gap.signum() as i32
            } else {
                0
            };
            self.trend = if sign == self.trend.signum() {
                self.trend + sign
            } else {
                sign
            };
            if sign != 0 && self.trend.abs() < 3 && gap.abs() <= 2000.0 {
                return;
            }
            if gap.abs() > SEEK_EPS_EXACT
                && gap.abs() <= SEEK_EPS_SYNC
                && self.now - self.last_hold >= 60_000
            {
                if gap > 0.0 {
                    self.say(
                        Msg::typed("rs-clock")
                            .with("what", "gap")
                            .with("time", self.time()),
                    );
                } else if order.doubt.is_some_and(|doubt| -gap > doubt) {
                    self.hold(-gap);
                    return;
                }
            }
        }
        self.close(gap);
    }

    fn close(&mut self, gap: f64) {
        let left = self.until.map(|until| until - self.now as f64);
        if left.is_some_and(|left| (gap - self.device.faster * left).abs() <= PLAYING_EPS) {
            return;
        }
        if gap.abs() <= PLAYING_EPS || self.device.state() != 3 {
            return self.own_speed();
        }
        let faster = (gap / CLOSE_MS).clamp(-CLOSE_MOST, CLOSE_MOST);
        let faster = ((1.0 + faster) * 1000.0).round() / 1000.0 - 1.0;
        self.device.set(self.now, |d| d.faster = faster);
        self.until = Some(self.now as f64 + gap / faster);
    }

    fn open_hash(&mut self, msg: &Msg, force: bool) -> Opened {
        let hash = msg.str("hash").unwrap_or_default();
        let key = video_key(hash);
        let source = self.source_for(msg);
        let other_source = msg.kind() == Some("open")
            && self.in_player()
            && source
                .as_deref()
                .is_some_and(|s| dec(no_query(s)) != dec(no_query(&self.location)));
        if video_key(&self.location) == key && !other_source {
            return Opened::No;
        }
        let (target, kind) = match source {
            Some(source) => (source, Opened::Player),
            None => {
                let parts: Vec<&str> = key.split('/').collect();
                if parts.get(2) == Some(&"other") || parts.get(3).is_none_or(|p| p.is_empty()) {
                    return Opened::No;
                }
                let name = |p: &&str| {
                    if self.shell.new_ui() {
                        enc(p)
                    } else {
                        (*p).to_owned()
                    }
                };
                let path: Vec<String> = parts[2..].iter().take(3).map(name).collect();
                let target = format!("#/detail/{}", path.join("/"));
                if self.location == target {
                    return Opened::No;
                }
                (target, Opened::Detail)
            }
        };
        let again = |(last, at): &(String, i64)| *last == target && self.now - at < REOPEN_GUARD_MS;
        if !force && self.last_open.as_ref().is_some_and(again) {
            return Opened::No;
        }
        self.last_open = Some((target.clone(), self.now));
        self.remote_open_key = Some(key.clone());
        if self.in_player() {
            self.go_to("#/");
            self.navigate = Some((self.now + 1500, key, target));
        } else {
            self.go_to(&target);
        }
        kind
    }

    fn silent_pause(&mut self) {
        if self.in_player() && self.device.length > 0.0 && !self.device.paused {
            self.set_device_paused(true);
            self.held = true;
        }
    }

    fn go_on(&mut self) {
        if self.held && self.in_player() && self.device.length > 0.0 {
            self.held = false;
            self.set_device_paused(false);
        }
    }

    fn cancel_start(&mut self, resume: bool) {
        self.measuring = None;
        self.preparing = None;
        self.trend = 0;
        if self.start.take().is_some() && resume {
            self.go_on();
        }
    }

    fn hold(&mut self, ms: f64) {
        if self.start.is_none() && self.device.paused {
            return;
        }
        self.last_hold = self.now;
        self.silent_pause();
        self.start = Some(Start {
            at: self.now as f64 + ms,
            time: self.time(),
            close: false,
        });
    }

    fn line_up(&mut self) {
        let Some(mut p) = self.preparing.take() else {
            return;
        };
        let ready = Msg::typed("rs-clock")
            .with("what", "ready")
            .with("id", p.id);
        let other = |h: &String| video_key(h) != video_key(&self.location);
        if !self.in_player() || p.hash.as_ref().is_some_and(other) {
            return self.say(ready.with("away", true));
        }
        if self.is_playing_something() && !self.is_next_film() && self.fill.is_none() {
            self.silent_pause();
            let there = self.reserved(&mut p.fill);
            let time = p.time.min(self.device.length - 1000.0).max(0.0);
            if (self.time() - time).abs() > 100.0 && p.jumps < 2 {
                self.set_device_time(time);
                p.jumps += 1;
                p.fill = Fill::new(FILL_MARGINS[0], self.now);
            } else if there >= 1.0 {
                return self.say(ready.with("time", self.time()));
            }
        }
        self.preparing = Some(p);
    }

    fn start_at(&mut self, msg: &Msg, time: f64, plan: &Msg) {
        let of_plan = |key| number(plan.get(key)).unwrap_or_default();
        let (lead, trip, now) = (of_plan("lead"), of_plan("trip"), self.now as f64);
        let at = number(msg.get("receivedAt")).unwrap_or_default() + lead;
        let start = Start {
            at,
            time,
            close: true,
        };
        if msg.kind() == Some("go") {
            self.silent_pause();
            self.held = true;
            let late = (now - at).max(0.0);
            if (self.time() - time).abs() > SEEK_EPS_EXACT || late > SEEK_EPS_SYNC {
                self.set_device_time((time + late).min(self.device.length - 1000.0).max(0.0));
            }
            self.start = Some(start);
        } else {
            self.own_speed();
            let ahead = self.time() - time + at - now;
            if ahead > PLAYING_EPS && ahead <= SEEK_EPS_SYNC {
                self.hold(ahead);
            }
        }
        self.measuring = Some(Measure {
            due: at.max(now) + 1000.0,
            start,
            lead,
            trip,
        });
    }

    fn on_node(&mut self, msg: &Msg) {
        let hash = msg.str("hash").filter(|h| !h.is_empty());
        let same = |s: &Self| hash.is_none_or(|h| video_key(h) == video_key(&s.location));
        let kind = msg.kind().unwrap_or_default();
        match kind {
            "status" => {
                let host = msg.str("rsClock").map(str::to_owned);
                if self.clock_host != host {
                    self.cancel_start(true);
                    self.own_speed();
                    self.action = None;
                    self.clock_host = host;
                    self.me = msg.str("me").unwrap_or_default().to_owned();
                    self.last_hold = NEVER;
                    if self.clock_host.is_some() && !truthy(msg.get("waits")) {
                        self.waiting = false;
                        self.waited_for = false;
                    }
                }
                self.lock(truthy(msg.get("admin")) && !truthy(msg.get("host")));
                if truthy(msg.get("host")) {
                    self.own_speed();
                }
                self.room_size = if truthy(msg.get("connected")) {
                    msg.arr("members").unwrap_or_default().len() as i64
                } else {
                    0
                };
                return;
            }
            "rs-clock" if self.clock_host.is_some() => {
                let Some(time) = number(msg.get("time")) else {
                    return;
                };
                if msg.str("what") == Some("prepare") {
                    self.preparing = number(msg.get("id")).map(|id| Preparing {
                        id: id as i64,
                        time,
                        hash: hash.map(str::to_owned),
                        jumps: 0,
                        fill: Fill::new(FILL_MARGINS[0], self.now),
                    });
                    self.line_up();
                } else if let Some(plan) = msg.obj("rsClock")
                    && msg.str("what") == Some("meet")
                    && self.shell == Shell::Five
                    && !self.waiting
                    && !self.waited_for
                    && self.fill.is_none()
                    && self.action.is_none()
                    && self.is_playing_something()
                    && same(self)
                {
                    self.start_at(msg, time, plan);
                }
                return;
            }
            "wait" => {
                if self.start.is_some() {
                    self.cancel_start(true);
                }
                self.waiting = !truthy(msg.get("mine"));
                self.waited_for = !self.waiting;
                if self.waiting {
                    self.fill = None;
                    self.silent_pause();
                }
                return;
            }
            "go" => {
                self.cancel_start(false);
                self.action = None;
                self.waiting = false;
                self.waited_for = false;
                self.fill = None;
                if !same(self) {
                    return;
                }
                if let Some(plan) = msg.obj("rsClock")
                    && self.clock_host.is_some()
                    && self.is_playing_something()
                    && !msg.flag("paused")
                    && let Some(time) = number(msg.get("time"))
                {
                    return self.start_at(msg, time, plan);
                }
                let order = Order {
                    kind: "sync".to_owned(),
                    force: true,
                    ..Order::of(msg)
                };
                return self.now_or_when_ready(order);
            }
            "admin" => {
                self.lock(truthy(msg.get("on")) && !truthy(msg.get("isHost")));
                return;
            }
            "roulette-spin" => {
                self.wheel_stops = truthy(msg.get("host")).then(|| {
                    let round = msg.get("round").cloned().unwrap_or(Value::Null);
                    (self.now + WHEEL_MS, round)
                });
                return;
            }
            "roulette-open" => {
                let id = msg.str("id").unwrap_or_default();
                if is_film(id) {
                    self.go_to(&format!("#/detail/movie/{id}/{id}"));
                }
                return;
            }
            _ => {}
        }
        if msg.str("hash").is_some_and(|h| !h.starts_with("#/player/")) {
            return;
        }
        if kind == "open" {
            let place = self.preparing.take().filter(|_| same(self));
            self.cancel_start(true);
            self.preparing = place;
            self.action = None;
            self.pending = None;
            self.open_hash(msg, false);
            return;
        }
        if !["play", "pause", "seek", "sync"].contains(&kind) {
            return;
        }
        let order = Order::of(msg);
        if kind != "sync" {
            if self.clock_host.as_ref() == Some(&self.me)
                && let Some(number) = number(msg.get("rsClock"))
            {
                self.say(
                    Msg::typed("rs-applied")
                        .with("from", msg.from_name())
                        .with("number", number as i64),
                );
            }
            self.cancel_start(true);
        } else if self.clock_host.is_some() {
            let heard = (msg.obj("rsClock"))
                .and_then(|c| c.obj("heard"))
                .and_then(|h| number(h.get(&self.me)));
            self.action.take_if(|n| heard == Some(*n as f64));
            if same(self) {
                if self.preparing.is_some() || self.waiting || self.action.is_some() {
                    return;
                }
                if let Some(start) = &self.start {
                    let planned = start.time + order.received_at - start.at;
                    let agrees = |t: f64| (planned - t).abs() <= SEEK_EPS_FORCED;
                    if !order.paused && order.time.is_some_and(agrees) {
                        return;
                    }
                    self.cancel_start(false);
                }
            }
        } else if self.ours && !order.force && self.early(&order, CROSSING_MS) {
            return;
        }
        if kind == "sync" && (self.waited_for || self.fill.is_some()) && same(self) {
            return;
        }
        if !same(self) {
            if kind == "sync" && !order.force && !self.admin_lock {
                return;
            }
            let force = order.force || self.admin_lock;
            self.pending = Some(order);
            let opened = self.open_hash(msg, force);
            if opened == Opened::Detail || (opened == Opened::No && !self.in_player()) {
                self.pending = None;
            }
            return;
        }
        self.now_or_when_ready(order);
    }

    fn now_or_when_ready(&mut self, order: Order) {
        if self.loading || self.device.length <= 0.0 {
            self.pending = Some(order);
        } else {
            self.apply_state(&order);
        }
    }

    fn web_waiting(&mut self) -> bool {
        if self.shell != Shell::Web || !self.in_player() || self.video {
            self.no_video_since = 0;
            return false;
        }
        if self.no_video_since == 0 {
            self.no_video_since = self.now;
        }
        true
    }

    fn is_stuck(&self) -> bool {
        matches!(self.device.state(), 1 | 2)
    }

    fn is_buffering(&mut self) -> bool {
        if !self.in_player() {
            return false;
        }
        if self.web_waiting() {
            return self.now - self.no_video_since > BUFFER_REPORT_MS;
        }
        self.loading || (!self.device.paused && self.is_stuck())
    }

    fn report_buffering(&mut self) {
        if self.fill.is_some() {
            return self.update_fill();
        }
        if self.is_buffering() {
            if self.buf_since == 0 {
                self.buf_since = self.now;
            }
            if !self.buf_reported && self.now - self.buf_since >= BUFFER_REPORT_MS {
                self.buf_stall = !self.loading && self.no_video_since == 0;
                self.report_buffer_start();
            }
            return;
        }
        self.buf_since = 0;
        if !self.buf_reported {
            return;
        }
        let waits = self.waiting && self.clock_host.is_some();
        let stands = self.preparing.is_some() || self.start.is_some() || waits;
        if stands && self.in_player() && self.is_stuck() {
            return;
        }
        let fills = self.shell == Shell::Web || (self.shell == Shell::Five && self.ours);
        if fills && self.buf_stall && self.room_size != 1 && self.in_player() {
            if self.waited_for {
                return self.start_fill();
            }
            if self.now - self.buf_reported_at < 2000 {
                return;
            }
        }
        self.end_buffer(None);
    }

    fn lag_behind(&mut self) {
        if self.buf_reported || self.fill.is_some() {
            return;
        }
        self.buf_stall = true;
        self.report_buffer_start();
    }

    fn report_buffer_start(&mut self) {
        self.buf_reported = true;
        self.buf_reported_at = self.now;
        if self.buf_stall {
            let now = self.now;
            self.stalls.retain(|t| now - t < STALL_MEMORY_MS);
            self.stalls.push(now);
        }
        self.say_with_ids(Msg::typed("buffer").with("on", true).with("progress", 0));
    }

    fn end_buffer(&mut self, time: Option<f64>) {
        self.buf_reported = false;
        let mut msg = Msg::typed("buffer").with("on", false);
        if let Some(time) = time {
            msg.set("time", time);
        }
        self.say_with_ids(msg);
    }

    fn start_fill(&mut self) {
        let level = self.stalls.len().clamp(1, FILL_MARGINS.len()) - 1;
        self.fill = Some(Fill::new(FILL_MARGINS[level], self.now));
        self.silent_pause();
        self.update_fill();
    }

    /// How much of a reserve is there, 1 for all of it.
    fn reserved(&self, fill: &mut Fill) -> f64 {
        if self.shell != Shell::Web && self.device.state() == 2 {
            *fill = Fill {
                sent: fill.sent,
                sent_at: fill.sent_at,
                ..Fill::new(fill.margin, self.now)
            };
            return 0.0;
        }
        let ahead = self.device.ahead;
        let need = fill
            .margin
            .min((self.device.length - self.time() - 1000.0).max(0.0));
        if ahead > fill.best + 300.0 {
            fill.best = ahead;
            fill.grew_at = self.now;
        }
        let patience = if ahead >= 2000.0 { 6000 } else { 20_000 };
        if need <= 0.0 || self.now - fill.grew_at > patience {
            1.0
        } else {
            ahead / need
        }
    }

    fn update_fill(&mut self) {
        let Some(mut fill) = self.fill.take() else {
            return;
        };
        if !self.is_playing_something() || !self.device.paused {
            return self.end_buffer(None);
        }
        let progress = self.reserved(&mut fill);
        let pct = (progress * 100.0).floor().clamp(0.0, 100.0) as i64;
        if pct != fill.sent && (pct >= 100 || self.now - fill.sent_at >= 1000) {
            fill.sent = pct;
            fill.sent_at = self.now;
            if pct < 100 {
                self.say_with_ids(Msg::typed("buffer").with("on", true).with("progress", pct));
            }
        }
        if pct < 100 {
            self.fill = Some(fill);
            return;
        }
        let time = self.time();
        self.end_buffer(Some(time));
    }

    fn check_watched(&mut self) {
        if !self.in_player() || self.loading || self.is_next_film() {
            return;
        }
        let key = video_key(&self.location);
        let parts: Vec<&str> = key.split('/').collect();
        let (Some(kind @ ("movie" | "series")), Some(imdb)) =
            (parts.get(2).copied(), parts.get(3).copied())
        else {
            return;
        };
        if !is_film(imdb) || self.watched_key.as_ref() == Some(&key) || self.device.length <= 0.0 {
            return;
        }
        if self.time() / self.device.length < WATCHED_RATIO {
            return;
        }
        let msg = Msg::typed("watched").with("imdb", imdb).with("kind", kind);
        self.watched_key = Some(key);
        self.say(msg);
    }
}

/// The message in `window.__wt.onNode({…})`.
pub fn message_in(js_text: &str) -> Option<&str> {
    let (_, rest) = js_text.split_once(".onNode(")?;
    rest.trim_end().trim_end_matches(';').strip_suffix(')')
}

/// The video a link plays, without its source: what two people have in common.
pub fn video_key(hash: &str) -> String {
    let parts: Vec<&str> = no_query(hash).split('/').collect();
    let kind = parts.get(2).copied().unwrap_or_default();
    if parts.get(1) != Some(&"player") || TYPES.contains(&kind) || parts.len() < 3 {
        return parts[..parts.len().min(5)].join("/");
    }
    if parts.len() >= 8 && TYPES.contains(&dec(parts[5]).as_str()) {
        return format!(
            "#/player/{}/{}/{}",
            dec(parts[5]),
            dec(parts[6]),
            dec(parts[7])
        );
    }
    format!(
        "#/player/other/{}",
        kind.chars().take(24).collect::<String>()
    )
}

fn no_query(hash: &str) -> &str {
    hash.split('?').next().unwrap_or_default()
}

fn is_torrent(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_film(id: &str) -> bool {
    id.strip_prefix("tt")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Int(i) => Some(*i as f64),
        Value::Dec(d) => Some(d.to_f64()),
        Value::Double(d) => Some(*d),
        _ => None,
    }
}

/// `!!value`
fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Str(s)) => !s.is_empty(),
        Some(Value::Arr(_) | Value::Obj(_)) => true,
        Some(n) => number(Some(n)).is_some_and(|n| n != 0.0),
    }
}

/// `decodeURIComponent`, giving the text back when it is not valid.
pub(crate) fn dec(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let digit = |b: Option<u8>| b.and_then(|b| char::from(b).to_digit(16));
        match (digit(bytes.next()), digit(bytes.next())) {
            (Some(high), Some(low)) => out.push((high * 16 + low) as u8),
            _ => return text.to_owned(),
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// `encodeURIComponent`
fn enc(text: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b);
    text.bytes()
        .map(|b| {
            if plain(b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
