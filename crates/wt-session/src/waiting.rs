//! Waiting for each other. Whoever loads is always waited for, however long it takes; only the host can choose
//! not to wait for someone. Everyone keeps track of who is loading and of whether the room waits, because the role may
//! come to them at any moment; the host alone acts on it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use tokio::time::sleep;
use wt_protocol::text::sort_names;
use wt_protocol::{Msg, Value, page, room};

use crate::core::{Core, Unreadable, unix_ms};
use crate::meeting::LineUp;

#[derive(Default)]
pub(crate) struct Waiting {
    pub line_up: Option<LineUp>,
    pub buffering: BTreeSet<String>,
    /// Who has not loaded the video someone else just opened. Without this the opener would start alone.
    opening: BTreeSet<String>,
    opened_key: Option<String>,
    pub not_waited: BTreeSet<String>,
    /// How much of their reserve those who load have, 0-100.
    progress: BTreeMap<String, i32>,
    /// Between `wait` and `go`.
    pub now: bool,
    /// As the host: how many `wait` and `go` we have begun to tell the room. Our page has heard them too once the
    /// [`WaitTurn`] is free again.
    pub turns: u64,
    /// Our player was paused already when that began. Only known where the host is, and at home.
    pub paused_before: bool,
    /// Whether somebody has paused this film. For when our own page cannot say: it is loaded again, and Stremio plays then.
    pub paused: bool,
    /// An [`Core::update_wait`] has not begun yet, because another is at work.
    due: bool,
    /// Where the last person waited for ended up, paused on what they loaded: everyone starts again from there.
    pub resume_at: Option<f64>,
}

impl Waiting {
    fn is_loading(&self, who: &str) -> bool {
        self.buffering.contains(who)
            || self.opening.contains(who)
            || self
                .line_up
                .as_ref()
                .is_some_and(|l| l.pending.contains(who))
    }

    /// Those the host does not wait for included, as in the original's window.
    pub fn loading(&self) -> Vec<String> {
        let mut names = self.buffering.clone();
        names.extend(self.opening.iter().cloned());
        if let Some(line) = &self.line_up {
            names.extend(line.pending.iter().cloned());
        }
        names.into_iter().collect()
    }

    /// Someone is waited for, or was until just now.
    pub fn is_busy(&self) -> bool {
        self.now || self.due || !self.waited_for().0.is_empty()
    }

    fn waited_for(&self) -> Shown {
        let mut names = self.loading();
        names.retain(|n| !self.not_waited.contains(n));
        sort_names(&mut names);
        let progress = names
            .iter()
            .filter_map(|n| Some((n.clone(), *self.progress.get(n)?)))
            .collect();
        (names, progress)
    }

    /// The host said `go`. If the role comes to us now, there is nobody to wait for.
    fn over(&mut self) {
        self.line_up = None;
        self.now = false;
        self.resume_at = None;
        self.opening.clear();
    }

    /// They were the host, who never tells the room that they load or no longer do. From now on they do tell.
    pub fn forget_host(&mut self, who: &str) {
        self.buffering.remove(who);
        self.progress.remove(who);
    }

    /// We come from outside, so what we knew of the others may be wrong by now.
    pub fn forget_others(&mut self, me: &str) {
        self.over();
        self.buffering.retain(|name| name == me);
        self.progress.retain(|name, _| name == me);
    }
}

/// Names, and the progress of those who gave one.
type Shown = (Vec<String>, Vec<(String, i32)>);

/// Belongs to whoever is telling the room to wait or to go.
#[derive(Default)]
pub(crate) struct WaitTurn {
    /// What we told the room, until we have told it to go.
    pub shown: Option<Shown>,
}

/// `(int)Math.Max(0, Math.Min(100, Convert.ToDouble(v)))`
fn percent(v: &Value) -> Result<i32, Unreadable> {
    Ok(v.to_f64()?.clamp(0.0, 100.0) as i32)
}

impl Core {
    pub fn is_loading(&self, who: &str) -> bool {
        self.state().waiting.is_loading(who)
    }

    pub fn toggle_dont_wait(self: &Arc<Self>, who: &str) {
        {
            let mut st = self.state();
            if !st.is_host || who == self.name {
                return;
            }
            let not_waited = &mut st.waiting.not_waited;
            if !not_waited.remove(who) {
                not_waited.insert(who.to_owned());
            }
        }
        self.look_who_loads();
        self.changed();
    }

    /// A number that cannot be read leaves what was already changed, and nobody is told, as in the original.
    pub fn on_buffer(
        self: &Arc<Self>,
        who: &str,
        on: bool,
        msg: Option<&Msg>,
    ) -> Result<(), Unreadable> {
        {
            let mut st = self.state();
            let w = &mut st.waiting;
            if on {
                w.buffering.insert(who.to_owned());
                if let Some(v) = msg.and_then(|m| m.get("progress")).filter(|v| !v.is_null()) {
                    w.progress.insert(who.to_owned(), percent(v)?);
                }
            } else {
                let waited = w.buffering.remove(who) && w.now && !w.not_waited.contains(who);
                w.opening.remove(who);
                if msg.is_none()
                    && let Some(line) = &mut w.line_up
                {
                    line.pending.remove(who);
                }
                w.progress.remove(who);
                if let Some(v) = msg.and_then(|m| m.get("time")) {
                    let time = v.to_f64()?;
                    if waited && !v.is_null() && time.is_finite() && time >= 0.0 {
                        w.resume_at = Some(time);
                    }
                }
            }
        }
        self.look_who_loads();
        self.changed();
        Ok(())
    }

    /// Someone opens a video, so everyone else is waited for until their player is ready. The same video from another
    /// source does not start that again.
    pub fn on_open(self: &Arc<Self>, who: &str, msg: &Msg) {
        let Some(hash) = msg.str("hash") else { return };
        if !hash.starts_with("#/player/") {
            return;
        }
        let key = hash.split('/').take(5).collect::<Vec<_>>().join("/");
        {
            let mut st = self.state();
            st.waiting.paused = false;
            if st.waiting.opened_key.as_ref() == Some(&key) {
                st.waiting.opening.remove(who);
            } else {
                st.waiting.line_up = None;
                if st.is_host {
                    st.clock.call_off();
                }
                st.waiting.resume_at = None;
                st.waiting.opening = st.members.iter().filter(|m| *m != who).cloned().collect();
                st.waiting.opened_key = Some(key);
            }
        }
        if self.look_who_loads() {
            self.changed();
        }
    }

    /// Their player is ready on what someone else opened: their page then asks where the host is.
    pub fn on_ready(self: &Arc<Self>, who: &str) {
        if !self.state().waiting.opening.remove(who) {
            return;
        }
        if self.look_who_loads() {
            self.changed();
        }
    }

    /// Host. `false` for anyone else. One that waits for its turn is enough: it looks when it begins.
    pub fn look_who_loads(self: &Arc<Self>) -> bool {
        let due = {
            let mut st = self.state();
            if !st.is_host {
                return false;
            }
            std::mem::replace(&mut st.waiting.due, true)
        };
        if !due {
            self.begin(self.clone().update_wait());
        }
        true
    }

    /// Host: pauses everyone while someone waited for is loading, then starts everyone again together.
    /// If the role goes meanwhile it stops where it is, and [`Core::step_down`] sees to what it left.
    async fn update_wait(self: Arc<Self>) {
        let mut turn = self.wait_turn.lock().await;
        let ((names, progress), waiting) = {
            let mut st = self.state();
            st.waiting.due = false;
            if !st.is_host {
                return;
            }
            (st.waiting.waited_for(), st.waiting.now)
        };
        if !names.is_empty() {
            if !waiting {
                let paused = self.is_paused().await;
                let mut st = self.state();
                if !st.is_host {
                    return;
                }
                st.waiting.paused_before = paused;
                st.waiting.now = true;
                st.waiting.resume_at = None;
                st.clock.call_off();
            }
            let (together, is_new) = {
                let st = self.state();
                let line = st.waiting.line_up.as_ref();
                (st.clock.host.is_some(), line.is_some_and(LineUp::is_new))
            };
            let shown = (names, progress);
            if !is_new && turn.shown.as_ref() != Some(&shown) {
                self.state().waiting.turns += 1;
                let (names, progress) = &shown;
                let of_all: Msg = progress
                    .iter()
                    .map(|(n, p)| (n.clone(), Value::from(*p)))
                    .collect();
                let sent = self.post(&room::wait(names, of_all));
                // With a clock nobody waits for the answer: `go` comes after it anyway.
                if !together {
                    let _ = sent.await;
                    if !self.is_host() {
                        return;
                    }
                }
                self.show_wait(names, progress);
                turn.shown = Some(shown);
            }
        } else if waiting {
            let state = self.page_state().await;
            let (go, timed) = {
                let mut st = self.state();
                if !st.is_host || !st.waiting.waited_for().0.is_empty() {
                    return;
                }
                let mut go = room::go(
                    st.waiting.paused_before,
                    state.as_ref(),
                    st.waiting.resume_at,
                );
                let time = go.get("time").and_then(|v| v.to_f64().ok());
                let line = st.waiting.line_up.take();
                let timed = line.is_some();
                if let Some(line) = line {
                    // They stand there, also if our own page has left meanwhile.
                    go.set("time", line.time);
                    go.set("hash", line.hash);
                    go.set("exact", true);
                } else if st.clock.host.is_some()
                    && !st.waiting.paused_before
                    && let Some(time) = time
                    // Without our page nobody knows which film the time is of.
                    && let Some(hash) = go.get("hash").filter(|h| !h.is_null()).cloned()
                {
                    let waited_for = |n: &&String| !st.waiting.not_waited.contains(*n);
                    let pending = st.members.iter().filter(waited_for).cloned().collect();
                    let line = LineUp::new(time, hash, pending);
                    let request = line.request();
                    st.waiting.line_up = Some(line);
                    drop(st);
                    self.post(&request);
                    self.to_page(&request);
                    self.answer_for_page();
                    self.changed();
                    let core = self.clone();
                    self.begin(async move {
                        sleep(LineUp::NEW).await;
                        core.look_who_loads();
                    });
                    return;
                }
                st.waiting.turns += 1;
                st.waiting.over();
                (go, timed)
            };
            if !timed || !self.announce(go.clone()) {
                let _ = self.post(&go).await;
                if !self.is_host() {
                    return;
                }
                self.surely_to_page(&page::received_at(go, unix_ms()));
            }
            turn.shown = None;
        }
    }

    async fn is_paused(&self) -> bool {
        match self.page_state().await {
            Some(state) => state.flag("paused"),
            None => self.state().waiting.paused,
        }
    }

    pub fn on_wait(self: &Arc<Self>, msg: &Msg) -> Result<(), Unreadable> {
        let names: Vec<String> = match msg.get("names").ok_or(Unreadable)? {
            Value::Arr(names) => names
                .iter()
                .map(|n| n.as_str().unwrap_or_default().to_owned())
                .collect(),
            _ => Vec::new(),
        };
        let mut progress = Vec::new();
        for (name, v) in msg.obj("progress").iter().flat_map(|p| p.iter()) {
            if !v.is_null() {
                progress.push((name.to_owned(), percent(v)?));
            }
        }
        self.host_waits();
        self.show_wait(&names, &progress);
        Ok(())
    }

    /// The role comes home if the host is lost, and then it is for us to let everyone go on: from where, and playing or
    /// not, depends on what our player did before.
    fn host_waits(self: &Arc<Self>) {
        {
            let mut st = self.state();
            if st.is_host || std::mem::replace(&mut st.waiting.now, true) {
                return;
            }
            st.waiting.resume_at = None;
        }
        if self.relay.is_some() {
            let core = self.clone();
            self.begin(async move {
                let paused = core.is_paused().await;
                core.state().waiting.paused_before = paused;
            });
        }
    }

    pub fn on_go(&self) {
        let mut st = self.state();
        if !st.is_host {
            st.waiting.over();
            st.clock.prepared = None;
        }
    }

    /// Our own name becomes `toi`; the page does not pause when it is us they wait for.
    fn show_wait(self: &Arc<Self>, names: &[String], progress: &[(String, i32)]) {
        let shown = |n: &String| if *n == self.name { "toi" } else { n }.to_owned();
        let names: Vec<String> = names.iter().map(shown).collect();
        let mine = names.iter().any(|n| n == "toi");
        let progress = progress
            .iter()
            .map(|(n, p)| (shown(n), Value::from(*p)))
            .collect();
        self.surely_to_page(&page::wait(&names, mine, progress));
    }
}
