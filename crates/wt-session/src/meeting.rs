//! Agreements that last only as long as everybody has a clock (docs/adr/stay-close.md).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use tokio::time::{Instant, sleep};
use tracing::info;
use wt_protocol::{Msg, Value, page};

use crate::core::{Core, unix_ms};
use crate::line::When;

/// Somebody whose computer is slow must not stop the room again and again.
const ONCE_IN: Duration = Duration::from_secs(60);
/// A page that only loads again is back by then, and until then the room waits for it.
const COMES_BACK: Duration = Duration::from_secs(3);

#[derive(Clone, Copy)]
pub(crate) struct Trip {
    pub best: u32,
    pub latest: u32,
}

#[derive(Default)]
pub(crate) struct Agreement {
    pub host: Option<String>,
    pub revision: u64,
    pub heard: Msg,
    trip: Option<Trip>,
    others: BTreeMap<String, u32>,
    /// The last numbered action of each guest that came to our page. As the host, also if the page was away.
    got: Msg,
    /// Guests who say that they are behind, until the host has looked at all of them.
    behind: BTreeMap<String, Behind>,
    /// When the room last met at somebody.
    last: BTreeMap<String, Instant>,
    receipts: BTreeSet<String>,
    announcement: Option<i64>,
    /// Guest: the last line-up, for a page that comes back during it.
    pub prepared: Option<Msg>,
}

struct Behind {
    time: f64,
    at: i64,
    best: i64,
}

impl Agreement {
    /// Host: what was announced holds no more.
    pub fn call_off(&mut self) {
        self.announcement = None;
        self.receipts.clear();
        self.behind.clear();
    }

    /// What the host's `sync` says.
    pub fn of_sync(&self) -> Msg {
        let said = Msg::new().with("heard", self.heard.clone());
        match self.trip {
            Some(trip) if trip.best > 0 => said.with("best", trip.best),
            // Usually the relay is on the host's computer.
            _ => said,
        }
    }

    fn longest_trip(&self, members: &[String]) -> Option<u32> {
        let others = members.iter().filter_map(|name| self.others.get(name));
        Some(others.copied().fold(self.trip?.latest, u32::max))
    }
}

fn integer(msg: &Msg, key: &str) -> Option<i64> {
    match msg.get(key)? {
        Value::Int(n) => Some(*n),
        _ => None,
    }
}

fn clock(what: &str, id: i64) -> Msg {
    Msg::typed("rs-clock").with("what", what).with("id", id)
}

impl Core {
    pub fn on_trip(self: &Arc<Self>, trip: Option<Trip>) {
        self.state().clock.trip = trip;
        if trip.is_none() {
            self.agree(None);
        }
    }

    pub fn agree(self: &Arc<Self>, host: Option<String>) {
        let waiting = {
            let mut st = self.state();
            let c = &mut st.clock;
            if c.host == host {
                return;
            }
            *c = Agreement {
                host,
                trip: c.trip,
                revision: c.revision + 1,
                ..Default::default()
            };
            st.waiting.line_up.take().is_some()
        };
        self.push_status();
        if waiting {
            self.look_who_loads();
        }
    }

    pub fn applied(self: &Arc<Self>, msg: &Msg) {
        let (Some(who), Some(number)) = (msg.str("from"), integer(msg, "number")) else {
            return;
        };
        {
            let mut st = self.state();
            if !st.is_host || st.clock.host.is_none() || !st.members.iter().any(|m| m == who) {
                return;
            }
            st.clock.heard.set(who, number);
            st.clock.revision += 1;
        }
        self.answer_need_sync();
    }

    /// After the page or the room has heard of it.
    pub fn person_acted(self: &Arc<Self>, who: &str, msg: &Msg) {
        let lined_up = {
            let mut st = self.state();
            if msg.kind() != Some("seek") {
                st.waiting.paused = msg.kind() == Some("pause");
            }
            if st.clock.host.is_none() {
                return;
            }
            if st.clock.host.as_deref() != Some(who)
                && who != self.name
                && let Some(number) = integer(msg, "rsClock")
            {
                st.clock.got.set(who, number);
            }
            if !st.is_host {
                return;
            }
            if who == self.name {
                // What the page said of itself before is old.
                st.clock.revision += 1;
            }
            st.clock.call_off();
            match msg.kind() {
                Some("seek") => st.waiting.resume_at = None,
                kind => st.waiting.paused_before = kind == Some("pause"),
            }
            st.waiting.line_up.take().is_some()
        };
        if lined_up {
            self.look_who_loads();
        }
    }

    /// Whether the host's page knew all that guests did before this `sync`. If not, it would undo that until the next one.
    pub fn heard_all(&self, sync: &Msg) -> bool {
        let heard = sync.obj("rsClock").and_then(|m| m.obj("heard"));
        let st = self.state();
        let mut got = st.clock.got.iter();
        st.is_host || got.all(|(who, number)| heard.and_then(|m| m.get(who)) == Some(number))
    }

    /// By how many ms our clock and the host's may be wrong together: neither by more than its shortest round trip.
    pub fn clock_doubt(&self, sync: &Msg) -> i64 {
        let theirs = sync.obj("rsClock").and_then(|m| integer(m, "best"));
        let ours = self.state().clock.trip.map_or(10_000, |t| t.best.into());
        theirs.unwrap_or(0).max(0).saturating_add(ours)
    }

    pub fn forget_clock_of(&self, who: &str) {
        let mut st = self.state();
        st.clock.got.remove(who);
        st.clock.others.remove(who);
        st.clock.behind.remove(who);
        st.clock.receipts.remove(who);
    }

    /// What the page heard before is gone with it.
    pub fn remind_page_of_meeting(&self) {
        let prepare = {
            let mut st = self.state();
            if st.is_host {
                // It will never answer for what came before.
                st.clock.heard = st.clock.got.clone();
                st.clock.revision += 1;
                st.waiting.line_up.as_ref().map(LineUp::request)
            } else {
                st.clock.prepared.clone()
            }
        };
        if let Some(prepare) = prepare {
            self.to_page(&prepare);
        }
    }

    pub fn page_lost(self: &Arc<Self>) {
        self.state().page_left = Some(Instant::now());
        self.answer_for_page();
        let core = self.clone();
        self.begin(async move {
            sleep(COMES_BACK).await;
            core.answer_for_page();
        });
    }

    /// What a page said of loading ends with it. A new one says it again if it loads too. Without a clock it stays, as in 3.6.
    pub fn forget_loading(self: &Arc<Self>) {
        {
            let st = self.state();
            if st.clock.host.is_none() || !st.waiting.buffering.contains(&self.name) {
                return;
            }
        }
        let off = Msg::typed("buffer").with("on", false);
        let _ = self.on_buffer(&self.name, false, Some(&off));
        if !self.is_host() {
            self.post(&off);
        }
    }

    /// A page that is gone cannot say that nobody has to wait for it.
    pub fn answer_for_page(self: &Arc<Self>) {
        let id = {
            let st = self.state();
            let gone = st.page_left.is_some_and(|t| t.elapsed() >= COMES_BACK);
            if !st.stremio_down && !gone {
                return;
            }
            drop(st);
            self.forget_loading();
            let st = self.state();
            if st.is_host {
                let line = st.waiting.line_up.as_ref();
                line.filter(|l| l.pending.contains(&self.name))
                    .map(|l| l.id)
            } else {
                st.clock.prepared.as_ref().and_then(|m| integer(m, "id"))
            }
        };
        if let Some(id) = id {
            self.page_clock(clock("ready", id).with("away", true));
        }
    }

    pub fn page_clock(self: &Arc<Self>, mut msg: Msg) {
        // `Attached` also comes for the same page, when only the connection was away. That one may still load.
        if msg.str("what") == Some("new") {
            self.forget_loading();
            return;
        }
        if msg.str("what") == Some("started") {
            let [lead_ms, longest_trip_ms, gap_ms] =
                ["lead", "trip", "gap"].map(|key| integer(&msg, key));
            info!(
                lead_ms,
                longest_trip_ms, gap_ms, "one second after a common start"
            );
            return;
        }
        let (host, trip) = {
            let st = self.state();
            if st.clock.host.is_none() {
                return;
            }
            (st.is_host, st.clock.trip)
        };
        let Some(trip) = trip else { return };
        if !matches!(msg.str("what"), Some("ready" | "gap")) {
            return;
        }
        msg.set("trip", trip.latest);
        msg.set("best", trip.best);
        if host {
            self.clock_message(
                &msg.with("from", &self.name),
                When {
                    at: unix_ms(),
                    known: true,
                },
            );
        } else {
            self.post(&msg);
        }
    }

    pub fn clock_message(self: &Arc<Self>, msg: &Msg, said: When) {
        let who = msg.from_name();
        let what = msg.str("what");
        let id = integer(msg, "id");
        if !self.is_host() {
            if self.state().clock.host.as_deref() != Some(who) {
                return;
            }
            match what {
                Some("prepare") => {
                    self.state().clock.prepared = Some(msg.clone());
                    self.to_page(msg);
                    self.answer_for_page();
                }
                Some("meet" | "start") if self.accept_start(msg) => {
                    let mut msg = page::received_at(msg.clone(), said.at);
                    if what == Some("start") {
                        self.on_go();
                        msg.set("type", "go");
                        self.surely_to_page(&msg);
                    } else {
                        self.to_page(&msg);
                    }
                }
                _ => {}
            }
            return;
        }
        if what == Some("ack") {
            let mut st = self.state();
            if st.clock.announcement == id {
                st.clock.receipts.remove(who);
            }
            return;
        }
        let Some(trip) = integer(msg, "trip").filter(|n| (0..=10_000).contains(n)) else {
            return;
        };
        let time = msg
            .get("time")
            .and_then(|v| v.to_f64().ok())
            .filter(|t| t.is_finite() && *t >= 0.0);
        let mut st = self.state();
        if !st.members.iter().any(|m| m == who) {
            return;
        }
        st.clock.others.insert(who.to_owned(), trip as u32);
        if what == Some("ready") {
            let Some(line) = &mut st.waiting.line_up else {
                return;
            };
            if Some(line.id) != id || !line.pending.contains(who) {
                return;
            }
            // Asked for once more only, because not every film has a picture there. Then they start from where they are.
            let is_off = time.is_none_or(|t| (line.time - t).abs() > 100.0);
            if is_off && !msg.flag("away") && line.asked_again.insert(who.to_owned()) {
                let again = line.request();
                drop(st);
                if who == self.name {
                    self.to_page(&again);
                } else {
                    self.post(&again);
                }
                return;
            }
            line.pending.remove(who);
            drop(st);
            self.look_who_loads();
            self.changed();
        } else if what == Some("gap")
            && !st.waiting.is_busy()
            && !st.waiting.not_waited.contains(who)
        {
            let best = integer(msg, "best").filter(|n| (0..=trip).contains(n));
            let (Some(best), Some(time)) = (best, time) else {
                return;
            };
            let at = said.at;
            st.clock
                .behind
                .insert(who.to_owned(), Behind { time, at, best });
            if st.clock.behind.len() == 1 {
                let revision = st.clock.revision;
                drop(st);
                self.begin(self.clone().meet(revision));
            }
        }
    }

    /// Everybody goes on at the one who is furthest behind, if that is not too far.
    async fn meet(self: Arc<Self>, revision: u64) {
        let longest = {
            let st = self.state();
            st.clock.longest_trip(&st.members).unwrap_or_default()
        };
        // Whoever hangs back for the same reason says so by then.
        sleep(one_trip(longest)).await;
        let behind = std::mem::take(&mut self.state().clock.behind);
        let Some(state) = self.page_state().await else {
            return;
        };
        let Some(here) = state.get("time").and_then(|v| v.to_f64().ok()) else {
            return;
        };
        let now = unix_ms();
        let there = {
            let mut st = self.state();
            let Some(trip) = st.clock.trip else { return };
            if state.flag("paused")
                || !st.is_host
                || st.waiting.is_busy()
                || st.clock.revision != revision
            {
                return;
            }
            let last = &st.clock.last;
            let furthest = behind
                .into_iter()
                .map(|(who, b)| (who, b.time + (now - b.at) as f64, b.best))
                .filter(|(who, there, best)| {
                    let gap = here - there;
                    (300.0..=2500.0).contains(&gap)
                        // The clocks must be better than the gap.
                        && ((best + i64::from(trip.best)) as f64) < gap
                        && last.get(who).is_none_or(|t| t.elapsed() >= ONCE_IN)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let Some((who, there, _)) = furthest else {
                return;
            };
            st.clock.last.insert(who, Instant::now());
            there
        };
        let hash = state.get("hash").cloned().unwrap_or(Value::Null);
        self.announce(
            Msg::typed("rs-clock")
                .with("what", "meet")
                .with("time", there)
                .with("hash", hash),
        );
    }

    pub fn accept_start(&self, msg: &Msg) -> bool {
        let Some(id) = msg.obj("rsClock").and_then(|m| integer(m, "id")) else {
            return true;
        };
        let mut st = self.state();
        if st.clock.host.as_deref() != msg.str("from") || st.is_host {
            return false;
        }
        self.post(&clock("ack", id));
        st.clock.announcement.replace(id) != Some(id)
    }

    /// Host. `false` if there is no agreement any more, and then nobody was told.
    /// The frame already carries the relay time at enqueue. A relative lead survives the relay clock wrapping.
    pub fn announce(self: &Arc<Self>, mut msg: Msg) -> bool {
        let id = i64::from(rand::random::<u32>());
        let (longest, lead, receipt) = {
            let mut st = self.state();
            let (Some(longest), Some(own)) = (
                st.clock.longest_trip(&st.members),
                st.clock.trip.map(|t| t.latest),
            ) else {
                return false;
            };
            // Our way to the relay and back, and theirs. But nobody waits for a bad network.
            let receipt = own.saturating_add(longest).saturating_add(50).min(400);
            if st.clock.host.is_none() || !st.is_host {
                return false;
            }
            st.clock.receipts = st
                .members
                .iter()
                .filter(|n| **n != self.name)
                .cloned()
                .collect();
            st.clock.announcement = Some(id);
            (longest, longest.saturating_mul(2).clamp(250, 2000), receipt)
        };
        let start = msg.kind() == Some("go");
        if !start {
            msg.set(
                "time",
                msg.get("time").unwrap().to_f64().unwrap() + f64::from(lead),
            );
        }
        msg.set(
            "rsClock",
            Msg::new()
                .with("id", id)
                .with("lead", lead)
                .with("trip", longest),
        );
        info!(
            lead_ms = lead,
            longest_trip_ms = longest,
            "planned playback"
        );
        let sent = Instant::now();
        let local = page::received_at(msg.clone(), unix_ms());
        if start {
            self.surely_to_page(&local);
        } else {
            self.to_page(&local);
        }
        {
            // A `sync` with what our page said before this must not come after it.
            let mut st = self.state();
            st.clock.revision += 1;
            self.post(&msg);
        }
        let core = self.clone();
        self.begin(async move {
            sleep(Duration::from_millis(receipt.into())).await;
            let st = core.state();
            if st.clock.announcement != Some(id) || st.clock.receipts.is_empty() || !st.is_host {
                return;
            }
            if start {
                msg.set("type", "rs-clock");
                msg.set("what", "start");
            }
            // In `time` nothing changes: the moment stays the same.
            let left = i64::from(lead) - sent.elapsed().as_millis() as i64;
            msg.set(
                "rsClock",
                Msg::new()
                    .with("id", id)
                    .with("lead", left)
                    .with("trip", longest),
            );
            core.post(&msg);
        });
        true
    }
}

/// As long as an answer should take, but nobody waits for a bad network.
fn one_trip(longest: u32) -> Duration {
    Duration::from_millis(u64::from(longest.clamp(40, 400)))
}

/// Everybody stands at the same place with something loaded before a common start.
pub(crate) struct LineUp {
    id: i64,
    since: Instant,
    pub time: f64,
    pub hash: Value,
    pub pending: BTreeSet<String>,
    asked_again: BTreeSet<String>,
}

impl LineUp {
    pub const NEW: Duration = Duration::from_secs(1);

    pub fn new(time: f64, hash: Value, pending: BTreeSet<String>) -> Self {
        Self {
            id: i64::from(rand::random::<u32>()),
            since: Instant::now(),
            time,
            hash,
            pending,
            asked_again: BTreeSet::new(),
        }
    }

    /// It is usually over before anybody could read who is not there yet, so the room hears it only after a while.
    pub fn is_new(&self) -> bool {
        self.since.elapsed() < Self::NEW
    }

    /// A page that never answers must not keep the role where it is. Then the room starts as it does without a clock.
    pub fn give_up(&mut self) -> bool {
        let late = self.since.elapsed() >= COMES_BACK && !self.pending.is_empty();
        if late {
            self.pending.clear();
        }
        late
    }

    pub fn request(&self) -> Msg {
        clock("prepare", self.id)
            .with("time", self.time)
            .with("hash", self.hash.clone())
    }
}
