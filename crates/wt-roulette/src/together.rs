//! What only our programs can do: a guest starts the wheel, and the list has series. `docs/adr/roulette-together.md`
//!
//! Each of our programs says in the room that it can. The original and our older versions say nothing, so nothing of
//! this is offered to them, or about them.

use std::collections::HashSet;
use std::sync::Arc;

use wt_protocol::room::ListFilm;
use wt_protocol::{Msg, page, room};

use crate::catalog::is_film_id;
use crate::files::LIST_MAX;
use crate::game::Game;
use crate::list::read_films;
use crate::turn::Options;

/// Series in one message. With all 50 it would be longer than the relay takes.
const SERIES_AT_ONCE: usize = 12;

#[derive(Default)]
pub struct Together {
    /// Who said that their program can, by name.
    able: HashSet<String>,
    /// We said it since we came in.
    said: bool,
    /// The list's series as they last came from home. At home they are in a file.
    series: Vec<ListFilm>,
    /// The parts that came so far.
    coming: Vec<ListFilm>,
    /// What the wheels of tonight had that is no film.
    drawn: HashSet<String>,
    /// What our page knows.
    shown: Option<Msg>,
}

impl Game {
    // ---- Who can ----

    pub fn on_presence(&self, who: &str, joined: bool) {
        let ours = who == self.room.my_name();
        {
            let together = &mut self.state().together;
            // Somebody else may have the name now, with another program.
            together.able.remove(who);
            if ours && joined {
                together.able.clear();
                together.said = false;
                together.series.clear();
            }
        }
        // Whoever comes in heard nothing yet. And if somebody with our name left, the others forgot us with them.
        if joined || ours {
            self.say_that_we_can();
        }
        self.tell_our_page(false);
    }

    pub fn on_host_is(&self) {
        if !self.state().together.said {
            self.say_that_we_can();
        }
        self.tell_our_page(false);
    }

    /// Only where the relay is ours: the original's gives everything to everybody.
    fn say_that_we_can(&self) {
        if self.room.host().is_some() {
            self.state().together.said = true;
            self.room.post(room::rs_roulette_here());
        }
    }

    /// Two people with one name are only one to us, and one of them may not be able.
    fn can(&self, name: &str, members: &[String]) -> bool {
        members.iter().filter(|m| *m == name).count() == 1
            && (name == self.room.my_name() || self.state().together.able.contains(name))
    }

    /// Series are for a room where every program knows them.
    pub fn everyone_can(&self) -> bool {
        let members = self.room.members();
        members.iter().all(|name| self.can(name, &members))
    }

    /// A guest starts the wheel through the host's program.
    fn host_can(&self) -> bool {
        let host = self.room.host();
        host.is_some_and(|host| self.can(&host, &self.room.members()))
    }

    /// An older relay of ours lets anybody say what is only the host's to say.
    pub fn is_from_host(&self, from: &str) -> bool {
        self.room.host().as_deref() == Some(from) && self.host_can()
    }

    fn anyone_else_can(&self) -> bool {
        !self.state().together.able.is_empty()
    }

    /// `again`: the page forgot, or is a new one.
    fn tell_our_page(&self, again: bool) {
        let series = self.everyone_can();
        let items = if series { self.series() } else { Vec::new() };
        let start = self.room.is_host() || self.host_can();
        let msg = page::rs_roulette(start, series, room::listed(&items));
        let before = self.state().together.shown.replace(msg.clone());
        if again || before.as_ref() != Some(&msg) {
            self.room.to_page(msg);
        }
    }

    // ---- The wheel ----

    /// A guest wants to turn the wheel. The host's program knows if one turns already.
    pub fn ask_for_a_turn(&self, options: &Msg) {
        if self.host_can() {
            self.room.post(room::rs_roulette_start(options));
        }
    }

    /// Remembers what is a series, since the vote, the veto and the film that opens only have its identifier.
    pub fn series_on_the_wheel(&self, ids: impl IntoIterator<Item = String>) {
        self.state().together.drawn.extend(ids);
    }

    pub fn is_series(&self, id: &str) -> bool {
        self.state().together.drawn.contains(id)
    }

    /// Its page opens, and the room chooses the episode there. The statistics are only about films.
    pub fn series_opens(&self, id: &str) {
        let picks = self.stats.load().picks;
        self.room
            .to_page(page::roulette_open(id, picks).with("series", true));
        if self.room.is_home() && self.series_file.load().iter().any(|s| s.id == id) {
            self.remove_series(id);
        }
    }

    // ---- Series in the room's list ----

    pub fn series(&self) -> Vec<ListFilm> {
        if self.room.is_home() {
            self.series_file.load()
        } else {
            self.state().together.series.clone()
        }
    }

    /// Goes before the films, so that whoever waits for those has everything then.
    pub fn send_series(&self) {
        if self.anyone_else_can() {
            let series = self.series();
            let mut at = 0;
            loop {
                let part = &series[at..series.len().min(at + SERIES_AT_ONCE)];
                let next = at + part.len();
                let more = next < series.len();
                self.room
                    .post(room::rs_roulette_list(at as i32, part, more));
                if !more {
                    break;
                }
                at = next;
            }
        }
        // Before anybody is in the room there is nothing to say.
        if self.state().together.shown.is_some() {
            self.tell_our_page(false);
        }
    }

    fn series_come(&self, msg: &Msg) {
        {
            let mut state = self.state();
            let together = &mut state.together;
            let at = msg.get("at").and_then(|at| at.to_i32().ok());
            let Some(at) = at.and_then(|at| usize::try_from(at).ok()) else {
                return;
            };
            if at > together.coming.len() {
                return;
            }
            together.coming.truncate(at);
            together.coming.extend(read_films(msg, "series"));
            together.coming.truncate(LIST_MAX);
            if msg.flag("more") {
                return;
            }
            together.series = std::mem::take(&mut together.coming);
        }
        self.tell_our_page(false);
    }

    fn add_series(self: &Arc<Self>, by: String, id: &str) {
        if !self.everyone_can() {
            return;
        }
        let films = self.list.load();
        let current = self.series_file.load();
        if current.iter().any(|s| s.id == id) {
            return self.send_list(&films, None);
        }
        if films.len() + current.len() >= LIST_MAX {
            return self.send_list(&films, Some("full"));
        }
        let game = self.clone();
        let id = id.to_owned();
        tokio::spawn(async move {
            let found = match game.catalog.series(&id).await {
                Ok(found) => found,
                Err(e) => return tracing::warn!("roulette: {id}: {e}"),
            };
            let Some(series) = found else {
                tracing::info!("roulette: the series {id} is not in the catalogue");
                return game.send_list(&game.list.load(), Some("notfound"));
            };
            // Nobody adds a film meanwhile: both count for the same 50.
            let films = game.list.change(|films| {
                game.series_file.change(|list| {
                    let fits = films.len() + list.len() < LIST_MAX;
                    let is_new = fits && !list.iter().any(|s| s.id == id);
                    if is_new {
                        list.push(crate::list::to_list(series, &by));
                    }
                    is_new
                });
                false
            });
            game.send_list(&films, None);
        });
    }

    fn remove_series(&self, id: &str) {
        self.series_file.change(|list| {
            let before = list.len();
            list.retain(|s| s.id != id);
            list.len() < before
        });
        self.send_list(&self.list.load(), None);
    }

    /// Not while they are hidden: whoever clears the list doesn't know of them.
    pub fn clear_series(&self) {
        if !self.everyone_can() {
            return;
        }
        self.series_file.change(|list| {
            let some = !list.is_empty();
            list.clear();
            some
        });
    }

    // ---- Messages ----

    pub fn together_on_page(self: &Arc<Self>, kind: &str, msg: &Msg) {
        let id = msg.str("id").filter(|id| is_film_id(id));
        match (kind, id) {
            ("rs-roulette-get", _) => self.tell_our_page(true),
            ("rs-roulette-list-add", Some(id)) if self.room.is_home() => {
                self.add_series(self.room.my_name(), id);
            }
            ("rs-roulette-list-remove", Some(id)) if self.room.is_home() => self.remove_series(id),
            ("rs-roulette-list-add", Some(id)) if self.everyone_can() => {
                self.room.post(room::rs_roulette_list_add(id));
            }
            ("rs-roulette-list-remove", Some(id)) if self.everyone_can() => {
                self.room.post(room::rs_roulette_list_remove(id));
            }
            _ => {}
        }
    }

    /// The relay sees to it that the list comes from home. An older one doesn't, but then its owner's program can't do
    /// this, and no series is shown.
    pub fn together_on_room(self: &Arc<Self>, kind: &str, msg: &Msg) {
        let from = msg.from_name();
        let id = msg.str("id").filter(|id| is_film_id(id));
        match (kind, id) {
            ("rs-roulette-here", _) => {
                self.state().together.able.insert(from.to_owned());
                self.tell_our_page(false);
            }
            ("rs-roulette-start", _) if self.room.is_host() => {
                self.turn(Options::read(msg), Some(from.to_owned()));
            }
            ("rs-roulette-open", Some(id)) if self.is_from_host(from) => {
                self.state().its_over();
                self.series_opens(id);
            }
            ("rs-roulette-list", _) if !self.room.is_home() => self.series_come(msg),
            ("rs-roulette-list-add", Some(id)) if self.room.is_home() => {
                self.add_series(from.to_owned(), id);
            }
            ("rs-roulette-list-remove", Some(id)) if self.room.is_home() && self.everyone_can() => {
                self.remove_series(id);
            }
            _ => {}
        }
    }
}
