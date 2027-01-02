//! Passing the host. The relay decides who it is and says so (`docs/FAST.md`, section 8); here is what changes for us
//! when it does, and how to ask for it. Nothing changes before the relay says so.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::task::AbortHandle;
use tokio::time::sleep;
use wt_fast::host::{HostIs, Kept, ToRelay};
use wt_ports::Role;
use wt_protocol::{Msg, page, room};

use crate::core::{Core, unix_ms};
use crate::meeting::LineUp;

/// How often a host who is about to pass the role looks whether something is still under way.
const LOOK_AGAIN: Duration = Duration::from_millis(300);
/// The relay always answers. If the question was lost with a connection, it is asked again.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

/// What a session keeps for the role.
#[derive(Default)]
pub(crate) struct Passing {
    /// As the relay last said it. `None` from one that does not know of it.
    pub role: Option<Role>,
    /// We gave the role away, and wait to hear that it went.
    given: bool,
    /// Someone wants to know where the host is, and we did not hear the answer. The next host owes it to them.
    unanswered: bool,
    /// The sync of every 5 s.
    syncing: Option<AbortHandle>,
    /// [`Core::pass_when_quiet`].
    passer: Option<AbortHandle>,
}

impl Core {
    // ---- What the relay says ----

    pub fn on_host_is(self: &Arc<Self>, is: HostIs) {
        let role = Role {
            host: is.who,
            asks_me: is.asks,
            asked: is.asked,
            yes: is.yes,
            can: is.can,
        };
        let (was_host, given, before) = {
            let mut st = self.state();
            if let Some(passer) = st.passing.passer.take() {
                passer.abort();
            }
            let before = st.passing.role.replace(role.clone());
            if let Some(Role { host, .. }) = &before
                && *host != role.host
                && *host != self.name
            {
                st.waiting.forget_host(host);
            }
            (
                std::mem::replace(&mut st.is_host, is.you),
                std::mem::take(&mut st.passing.given),
                before,
            )
        };
        if was_host == is.you {
            self.on_admin(is.admin);
        } else {
            self.state().admin = is.admin;
            if is.you {
                self.take_over(is.kept.unwrap_or_default());
            } else {
                self.step_down(given);
            }
        }
        if let Some(news) = self.news_of_the_role(before.as_ref(), &role, was_host != is.you) {
            self.to_page(&page::toast(&news));
        }
        if was_host == is.you {
            self.changed();
        } else {
            self.push_status();
        }
        self.roulette().on_host_is();
        if let Some(to) = role.asked.filter(|_| is.you && role.yes) {
            let passer = self.begin(self.clone().pass_when_quiet(to));
            self.state().passing.passer = passer;
        }
    }

    fn news_of_the_role(&self, before: Option<&Role>, now: &Role, moved: bool) -> Option<String> {
        // When we come in there is nothing to tell: the role is where it was.
        let before = before?;
        if moved || before.host != now.host {
            return Some(if self.is_host() {
                self.texts.t("Tu es l'hôte maintenant.").to_string()
            } else {
                self.texts.f("{0} est l'hôte maintenant.", &[&now.host])
            });
        }
        // Taking it back ourselves leaves nobody in `before`, see `pass_host`.
        let asked = before.asked.as_ref().filter(|_| now.asked.is_none())?;
        Some(self.texts.f("{0} ne sera pas l'hôte.", &[asked]))
    }

    /// We are the host now, and go on from where the last one was.
    fn take_over(self: &Arc<Self>, kept: Kept) {
        let unanswered = {
            let mut st = self.state();
            let not_waited = kept.not_waited.into_iter();
            st.waiting.not_waited = not_waited.filter(|name| *name != self.name).collect();
            std::mem::take(&mut st.passing.unanswered)
        };
        self.start_syncing();
        self.look_who_loads();
        if unanswered {
            self.answer_need_sync();
        }
        self.roulette().take_over(&kept.refused);
    }

    /// `given`: we wanted it, so what the room does is what we did last. Otherwise the relay lost us for a while.
    fn step_down(self: &Arc<Self>, given: bool) {
        {
            let mut st = self.state();
            if let Some(syncing) = st.passing.syncing.take() {
                syncing.abort();
            }
            st.waiting.not_waited.clear();
            st.waiting.now = false;
            if !given {
                st.waiting.forget_others(&self.name);
            }
        }
        let core = self.clone();
        self.begin(async move {
            let told = core.wait_turn.lock().await.shown.take().is_some();
            let (loading, waits) = {
                let st = core.state();
                if st.is_host {
                    return;
                }
                let loading = st.waiting.buffering.contains(&core.name);
                (loading, st.waiting.now)
            };
            // Nobody knows of the wait that we began, unless the new host goes on with it.
            if told && !waits {
                let go = Msg::typed("go").with("paused", true);
                core.surely_to_page(&page::received_at(go, unix_ms()));
            }
            if told || !given {
                core.post(&room::need_sync());
            }
            // The host's own page only ever told us.
            if loading {
                core.post(&Msg::typed("buffer").with("on", true));
            }
        });
    }

    // ---- What everyone keeps, in case the role comes to them ----

    pub fn nobody_answered_yet(&self, from: &str) {
        let passing = &mut self.state().passing;
        // Nobody answers the host.
        if passing.role.as_ref().is_some_and(|role| role.host != from) {
            passing.unanswered = true;
        }
    }

    pub fn host_answered(&self) {
        self.state().passing.unanswered = false;
    }

    /// Everyone hears it when someone comes in, themselves included.
    pub fn we_came_in(&self) {
        let mut st = self.state();
        // At home nothing was missed: the relay is in this process.
        if !st.is_host && self.relay.is_none() {
            st.waiting.forget_others(&self.name);
            st.passing.unanswered = false;
        }
    }

    pub fn start_syncing(self: &Arc<Self>) {
        let syncing = self.begin(self.clone().keep_in_sync());
        let before = std::mem::replace(&mut self.state().passing.syncing, syncing);
        if let Some(before) = before {
            before.abort();
        }
    }

    // ---- What people ask for ----

    /// Host: asks someone to take the role, or takes the question back.
    pub fn pass_host(&self, to: Option<&str>) {
        {
            let mut st = self.state();
            let is_host = st.is_host;
            let passing = &mut st.passing;
            let Some(role) = passing.role.as_mut().filter(|_| is_host) else {
                return;
            };
            match to {
                Some(name) if !role.can.iter().any(|can| can == name) => return,
                Some(_) => {}
                None => {
                    role.asked = None;
                    role.yes = false;
                    if let Some(passer) = passing.passer.take() {
                        passer.abort();
                    }
                }
            }
        }
        self.post(&ToRelay::Ask(to.map(str::to_owned)).into_msg());
        self.changed();
    }

    /// We are asked to be the host: yes or no.
    pub fn answer_host(&self, yes: bool) {
        {
            let mut st = self.state();
            let Some(role) = st.passing.role.as_mut().filter(|role| role.asks_me) else {
                return;
            };
            role.asks_me = yes;
            role.yes = yes;
        }
        self.post(&ToRelay::Answer(yes).into_msg());
        self.changed();
    }

    /// Passes the role as soon as the host has nothing under way. The next `host-is` ends this, whatever it says.
    async fn pass_when_quiet(self: Arc<Self>, to: String) {
        loop {
            let given = self.pass_if_quiet(&to);
            sleep(if given { ANSWER_WITHIN } else { LOOK_AGAIN }).await;
        }
    }

    /// Everyone waits for a host who loads, also when they did not wait for that person before.
    fn pass_if_quiet(self: &Arc<Self>, to: &str) -> bool {
        // Held until it is said: a wait that begins now comes after it.
        let Ok(turn) = self.wait_turn.try_lock() else {
            return false;
        };
        let mut st = self.state();
        let late = st.waiting.line_up.as_mut().is_some_and(LineUp::give_up);
        drop(st);
        if late {
            self.look_who_loads();
            self.changed();
        }
        if turn.shown.is_some() || self.state().is_busy() || self.is_loading(to) {
            return false;
        }
        let Some(refused) = self.roulette().hand_over() else {
            return false;
        };
        drop(self.hand_over(Some(to), refused));
        true
    }

    /// Host elsewhere: the role goes home, whatever is under way. The future ends when that was sent.
    pub fn give_back(&self) -> impl Future<Output = ()> + Send + use<> {
        let away = self.relay.is_none() && self.is_host();
        let sent = away.then(|| {
            let refused = self.roulette().hand_over().unwrap_or_default();
            self.hand_over(None, refused)
        });
        async move {
            if let Some(sent) = sent {
                let _ = sent.await;
            }
        }
    }

    fn hand_over(&self, to: Option<&str>, refused: Vec<String>) -> oneshot::Receiver<()> {
        let not_waited = {
            let mut st = self.state();
            st.passing.given = true;
            st.waiting.not_waited.iter().cloned().collect()
        };
        let pass = ToRelay::Pass {
            to: to.map(str::to_owned),
            kept: Kept {
                not_waited,
                refused,
            },
        };
        self.post(&pass.into_msg())
    }
}
