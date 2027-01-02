//! What each message does, from the room and from our own page. An error means the message is dropped where the
//! original's code throws: what was done before that point stays done.

use std::sync::Arc;

use tracing::{debug, info};
use wt_fast::host::HostIs;
use wt_ports::SessionEvent;
use wt_protocol::{Msg, Value, page, room};

use crate::chat::gif_from_link;
use crate::core::{Core, Unreadable};
use crate::line::When;

impl Core {
    pub fn on_room(self: &Arc<Self>, mut msg: Msg, said: When) -> Result<(), Unreadable> {
        if let Some(is) = HostIs::read(&msg) {
            let host = (said.known && msg.flag("rsClock")).then(|| is.who.clone());
            self.on_host_is(is);
            self.agree(host);
            return Ok(());
        }
        let kind = msg.kind().unwrap_or("").to_owned();
        if !said.known || self.state().clock.host.is_none() {
            msg.remove("rsClock");
            if kind == "rs-clock" {
                return Ok(());
            }
        }
        match kind.as_str() {
            "rs-clock" => self.clock_message(&msg, said),
            "presence" => return self.on_presence(&msg),
            "info" => self.on_shell_info(msg.str("from"), msg.str("shell")),
            "chat" => self.on_chat(&msg),
            "rating" => return self.on_rating(&msg),
            "buffer" => return self.on_buffer(msg.from_name(), msg.flag("on"), Some(&msg)),
            "slow" => return self.on_slow(&msg),
            "wait" => return self.on_wait(&msg),
            "admin" => self.on_admin(msg.flag("on")),
            "need-sync" => {
                let from = msg.get("from").ok_or(Unreadable)?;
                let from = from.as_str().unwrap_or("?");
                self.on_ready(from);
                if self.is_host() {
                    self.answer_need_sync();
                } else {
                    self.nobody_answered_yet(from);
                }
            }
            // The relay keeps it back, but not an older one of ours.
            "rs-roulette-start" if self.state().admin => {}
            _ if kind.starts_with("roulette-") || kind.starts_with("rs-roulette") => {
                self.roulette().on_room(&kind, msg);
            }
            "rs-ping" => self.on_ping(&msg),
            "rs-pong" => self.on_pong(&msg),
            _ if kind.starts_with("rs-call") => self.emit(SessionEvent::Call(msg)),
            _ if kind.starts_with("rs-subtitle") => return self.on_subtitle_room(&kind, &msg),
            // What only we tell our page.
            _ if kind.starts_with("subtitle") => {}
            // Playback, and whatever a later version may add: the page decides.
            _ => {
                if kind == "sync" && !self.heard_all(&msg) {
                    return Ok(());
                }
                match kind.as_str() {
                    "open" => self.on_open(msg.from_name(), &msg),
                    "go" => {
                        if !self.accept_start(&msg) {
                            return Ok(());
                        }
                        self.on_go();
                        // It says where everyone is.
                        self.host_answered();
                    }
                    "sync" if msg.flag("force") => self.host_answered(),
                    _ => {}
                }
                // The original reads the time only to log it, and does not log ordinary syncs.
                if kind != "sync" || msg.flag("force") {
                    check_time(&msg)?;
                    if matches!(
                        kind.as_str(),
                        "open" | "go" | "sync" | "play" | "pause" | "seek"
                    ) {
                        info!("received {kind}");
                    }
                }
                // Only then the page can tell a small gap to the host from the way of the message. We say so, not the sender.
                let timed = said.known && (kind != "sync" || self.state().clock.host.is_some());
                let msg = if timed || msg.get("timed").is_some() {
                    msg.with("timed", timed)
                } else {
                    msg
                };
                let mut msg = page::received_at(msg, said.at);
                if timed && kind == "sync" {
                    msg.set("doubt", self.clock_doubt(&msg));
                }
                match kind.as_str() {
                    "open" | "go" => self.surely_to_page(&msg),
                    _ => self.to_page(&msg),
                }
                if matches!(kind.as_str(), "play" | "pause" | "seek") {
                    self.person_acted(msg.from_name(), &msg);
                }
            }
        }
        Ok(())
    }

    fn on_presence(self: &Arc<Self>, msg: &Msg) -> Result<(), Unreadable> {
        // The relay says who sent something. Its own have nobody there, so somebody in the room made this one up.
        if msg.get("from").is_some() {
            return Ok(());
        }
        let members = match msg.get("members").ok_or(Unreadable)? {
            Value::Arr(names) => names
                .iter()
                .map(|n| n.as_str().unwrap_or_default().to_owned())
                .collect(),
            _ => Vec::new(),
        };
        self.state().members = members;
        self.push_status();
        let who = msg.str("who").ok_or(Unreadable)?;
        let joined = msg.get("event").ok_or(Unreadable)?.as_str() == Some("join");
        let other = who != self.name;
        if joined && !other {
            self.we_came_in();
        }
        self.roulette().on_presence(who, joined);
        if other || !joined {
            let text = if joined {
                "{0} a rejoint le salon"
            } else {
                "{0} est parti"
            };
            self.to_page(&page::toast(&self.texts.f(text, &[who])));
        }
        if joined && other {
            // A newcomer must know that host controls are on, and which Stremio we use.
            let tell = {
                let st = self.state();
                st.is_host && st.admin
            };
            if tell {
                self.post(&room::admin(true));
            }
            self.announce_shell();
            self.subtitle_for_newcomer(who);
        }
        if !joined {
            self.forget_shell(who);
            self.forget_subtitle_of(who);
            self.forget_clock_of(who);
            if self.is_loading(who) {
                self.on_buffer(who, false, None)?;
            }
        }
        Ok(())
    }

    /// The host switched host controls. Nobody can switch them for the host.
    pub fn on_admin(&self, on: bool) {
        {
            let mut st = self.state();
            if st.is_host || std::mem::replace(&mut st.admin, on) == on {
                return;
            }
        }
        self.to_page(&page::admin(on, false));
        self.push_status();
    }

    pub fn set_admin(&self, on: bool) {
        {
            let mut st = self.state();
            if !st.is_host || std::mem::replace(&mut st.admin, on) == on {
                return;
            }
        }
        // Elsewhere, the message below switches the relay's rule.
        if let Some(relay) = &self.relay {
            relay.set_admin(on);
        }
        self.to_page(&page::admin(on, true));
        self.post(&room::admin(on));
        self.changed();
    }

    pub fn on_page(self: &Arc<Self>, mut msg: Msg) -> Result<(), Unreadable> {
        let kind = msg.kind().unwrap_or("").to_owned();
        match kind.as_str() {
            "rs-applied" => self.applied(&msg),
            "rs-clock" => self.page_clock(msg),
            "debug" => debug!("page: {}", msg.str("text").unwrap_or("")),
            "torrent" => return self.on_torrent(&msg),
            "chat" => {
                let text = msg.str("text").unwrap_or("");
                let gif = msg.str("gif").map(str::to_owned);
                self.send_chat(text, gif.or_else(|| gif_from_link(text)).as_deref());
            }
            "gif-search" => self.search_gifs(&msg),
            "watched" => {
                // Series only feed the original's film diary, which is not ported.
                let film = msg.get("kind").is_none_or(|k| k.as_str() != Some("series"));
                if let Some(imdb) = msg.str("imdb").filter(|_| film) {
                    self.roulette().on_watched(imdb);
                    self.emit(SessionEvent::FilmFinished {
                        imdb: imdb.to_owned(),
                    });
                }
            }
            "buffer" => {
                self.on_buffer(&self.name, msg.flag("on"), Some(&msg))?;
                if !self.is_host() {
                    self.post(&msg);
                }
            }
            "open" => {
                let readable = check_time(&msg);
                // Before the wait it starts: the original has them race, and guests should open first.
                if readable.is_ok() {
                    info!("local open");
                    self.post(&msg);
                }
                self.on_open(&self.name, &msg);
                return readable;
            }
            "play" | "pause" | "seek" => {
                check_time(&msg)?;
                info!("local {kind}");
                if self.state().clock.host.is_none() {
                    msg.remove("rsClock");
                }
                self.post(&msg);
                self.person_acted(&self.name, &msg);
            }
            "need-sync" => {
                self.on_ready(&self.name);
                // A host posts it too, though nobody answers.
                self.post(&msg);
            }
            _ if kind.starts_with("roulette") || kind.starts_with("rs-roulette") => {
                self.roulette().on_page(&kind, msg);
            }
            _ if kind.starts_with("subtitle") => return self.on_subtitle_page(&kind, &msg),
            _ => {}
        }
        Ok(())
    }
}

fn check_time(msg: &Msg) -> Result<(), Unreadable> {
    if let Some(time) = msg.get("time") {
        time.to_f64()?;
    }
    Ok(())
}
