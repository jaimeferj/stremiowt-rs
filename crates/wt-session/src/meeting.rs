//! Agreements that last only as long as everybody has a clock (docs/adr/stay-close.md).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use tokio::time::{Instant, sleep};
use wt_protocol::{Msg, Value, page};

use crate::core::{Core, unix_ms};
use crate::line::When;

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
    last: BTreeMap<String, Instant>,
    receipts: BTreeSet<String>,
    announcement: Option<i64>,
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

    pub fn page_clock(self: &Arc<Self>, mut msg: Msg) {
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
                Some("prepare") => self.to_page(msg),
                Some("meet" | "start") if self.accept_start(msg) => {
                    let mut msg = msg.clone();
                    if what == Some("start") {
                        self.on_go();
                        msg.set("type", "go");
                    }
                    self.to_page(&page::received_at(msg, said.at));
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
        let Some(time) = msg
            .get("time")
            .and_then(|v| v.to_f64().ok())
            .filter(|t| t.is_finite() && *t >= 0.0)
        else {
            return;
        };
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
            if (line.time - time).abs() > 100.0 {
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
            let Some(best) = integer(msg, "best").filter(|n| (0..=trip).contains(n)) else {
                return;
            };
            let revision = st.clock.revision;
            drop(st);
            let core = self.clone();
            let who = who.to_owned();
            self.begin(async move {
                core.meet(who, revision, time, said.at, best).await;
            });
        }
    }

    async fn meet(self: Arc<Self>, who: String, revision: u64, time: f64, at: i64, best: i64) {
        let Some(state) = self.page_state().await else {
            return;
        };
        let Some(here) = state.get("time").and_then(|v| v.to_f64().ok()) else {
            return;
        };
        let there = time + (unix_ms() - at) as f64;
        let gap = here - there;
        {
            let mut st = self.state();
            let Some(trip) = st.clock.trip else { return };
            if state.flag("paused")
                || !st.is_host
                || st.waiting.is_busy()
                || st.clock.revision != revision
                || !(300.0..=2500.0).contains(&gap)
                || (best + i64::from(trip.best)) as f64 >= gap
                || st
                    .clock
                    .last
                    .get(&who)
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(60))
            {
                return;
            }
            st.clock.last.insert(who, Instant::now());
        }
        self.announce(
            Msg::typed("rs-clock")
                .with("what", "meet")
                .with("time", there),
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

    /// The frame already carries the relay time at enqueue. A relative lead survives the relay clock wrapping.
    pub fn announce(self: &Arc<Self>, mut msg: Msg) {
        let id = i64::from(rand::random::<u32>());
        let (longest, lead) = {
            let mut st = self.state();
            let Some(trip) = st.clock.trip else { return };
            if st.clock.host.is_none() || !st.is_host {
                return;
            }
            let mut longest = trip.latest;
            for name in &st.members {
                if let Some(other) = st.clock.others.get(name) {
                    longest = longest.max(*other);
                }
            }
            st.clock.receipts = st
                .members
                .iter()
                .filter(|n| **n != self.name)
                .cloned()
                .collect();
            st.clock.announcement = Some(id);
            (longest, longest.saturating_mul(2).max(250))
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
        tracing::info!(
            lead_ms = lead,
            longest_trip_ms = longest,
            "planned playback"
        );
        let sent = Instant::now();
        let at = unix_ms();
        self.post(&msg);
        let local = page::received_at(msg.clone(), at);
        if start {
            self.surely_to_page(&local);
        } else {
            self.to_page(&local);
        }
        let core = self.clone();
        self.begin(async move {
            sleep(Duration::from_millis(u64::from(longest.clamp(40, 400)))).await;
            let st = core.state();
            if st.clock.announcement != Some(id) || st.clock.receipts.is_empty() || !st.is_host {
                return;
            }
            if start {
                msg.set("type", "rs-clock");
                msg.set("what", "start");
            }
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
    }
}

pub(crate) struct LineUp {
    pub id: i64,
    pub time: f64,
    pub pending: BTreeSet<String>,
}

impl LineUp {
    pub fn request(&self) -> Msg {
        clock("prepare", self.id).with("time", self.time)
    }
}
