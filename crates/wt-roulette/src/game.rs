//! The state of the wheel and what each message does to it, on the host and on everyone else.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jiff::Zoned;
use rand::RngCore;
use tokio::sync::{Semaphore, oneshot};
use tokio::time::Instant;
use wt_i18n::Texts;
use wt_ports::{PageError, RoomPort};
use wt_protocol::room::ListFilm;
use wt_protocol::text::{cut_utf16, len_utf16};
use wt_protocol::{MAX_CLIENTS_PER_ROOM, Msg, Value, page, room};

use crate::catalog::{Catalog, is_film_id, is_trailer, strings};
use crate::files::{ListFile, StatsFile};
use crate::history;
use crate::taste::{self, Profile};
use crate::together::Together;
use crate::turn::{Failure, Options, SHORTLIST};

const VOTE_SECONDS: i32 = 12;
/// A little more than what the page counts down.
const VOTE: Duration = Duration::from_millis(VOTE_SECONDS as u64 * 1000 + 500);
/// Everyone voted: time to see the last vote before the result.
const VOTE_SEEN: Duration = Duration::from_millis(800);
const RESULT_SEEN: Duration = Duration::from_millis(1500);
const TASTE_KEPT: Duration = Duration::from_secs(600);
/// Films of the last draws, left out of the next ones.
const SHOWN_LATELY: usize = 48;
/// More than any wheel has. The page shows no more either.
const MOST_SHOWN: usize = 24;
/// Answers to the host under way at once. One turn of the wheel needs two.
pub const ANSWERS: usize = 8;
const REACTIONS: [&str; 8] = ["🔥", "😂", "😱", "🤞", "😍", "💀", "👏", "🍿"];

pub struct Game {
    pub room: Arc<dyn RoomPort>,
    pub texts: Texts,
    pub open_url: Arc<dyn Fn(&str) + Send + Sync>,
    pub catalog: Catalog,
    pub stats: StatsFile,
    pub list: ListFile,
    /// The list's series, apart from the films so that the original never takes them for some.
    pub series_file: ListFile,
    /// Everything random. Held for a whole turn, so that there is only one at a time.
    pub chance: Arc<tokio::sync::Mutex<Box<dyn RngCore + Send>>>,
    /// [`ANSWERS`] places. Each may wait for a question to our page, and the page may hang.
    pub answering: Arc<Semaphore>,
    pub state: Mutex<State>,
}

/// Never locked across an await, nor while calling the room.
///
/// Everyone keeps the parts that the room hears of: the host may be someone else later.
#[derive(Default)]
pub struct State {
    round: i32,
    /// From the question for everyone's tastes until the film opens or is refused, and the host has told everyone. Then
    /// the role may go, and what the old host says after that is not passed on.
    turning: bool,
    /// The film of the turn before opened during this one and closed its vote before it began, as in the original. So
    /// this turn ends with its wheel.
    no_vote: bool,
    /// Films that won and open in a moment. Only the host can say so, whatever turn there is by then.
    to_open: usize,
    /// What people sent this round, in the order it came.
    pub tastes: Vec<(String, Profile)>,
    pub seen_answered: HashSet<String>,
    pub seen_by_room: HashSet<String>,
    pub shown_lately: VecDeque<String>,
    /// Voted down or vetoed. Not proposed again tonight.
    pub refused: HashSet<String>,
    /// Once per person and evening. In order, since it goes to the room.
    pub veto_used: Vec<String>,
    votes: HashMap<String, bool>,
    /// Identifier and name.
    pub winner: Option<(String, Option<String>)>,
    /// The round whose vote is open, or minus that round once it is closed.
    ///
    /// Both are 0 before the first turn, so round 0 looks open then, and votes for it are counted. So it is in the
    /// original.
    vote_round: i32,
    my_taste: Option<(Profile, Instant)>,
    pub my_history: HashSet<String>,
    /// Where the room's list goes when the host does not keep it.
    pub list_wanted: Option<oneshot::Sender<Vec<ListFilm>>>,
    pub together: Together,
}

impl State {
    pub fn next_round(&mut self) -> i32 {
        self.round = self.round.wrapping_add(1);
        self.tastes.clear();
        self.seen_answered.clear();
        self.seen_by_room.clear();
        self.votes.clear();
        self.vote_round = 0;
        self.no_vote = false;
        self.turning = true;
        self.round
    }

    /// The wheel stops here, unless another one began.
    pub fn stop(&mut self, round: i32) {
        self.turning &= round != self.round;
    }

    /// Whoever is the host said that this turn ended.
    pub fn its_over(&mut self) {
        self.turning = false;
    }

    /// The wheel turns, the room votes, or a film is to open.
    pub fn is_busy(&self) -> bool {
        self.turning || self.to_open > 0
    }

    pub fn were_shown(&mut self, films: impl IntoIterator<Item = String>) {
        self.shown_lately.extend(films);
        while self.shown_lately.len() > SHOWN_LATELY {
            self.shown_lately.pop_front();
        }
    }

    fn vote_is_open(&self, round: i32) -> bool {
        round == self.vote_round && round == self.round
    }

    fn close_vote(&mut self) {
        self.vote_round = self.round.wrapping_neg();
    }

    /// Not proposed again tonight.
    fn refuse_winner(&mut self) {
        self.refused
            .extend(self.winner.as_ref().map(|(id, _)| id.clone()));
    }

    fn veto_by(&mut self, who: &str) {
        self.veto_used.push(who.to_owned());
        self.refuse_winner();
        self.close_vote();
    }

    fn tally(&self, round: i32, result: Option<&str>) -> Msg {
        let yes = self.votes.values().filter(|yes| **yes).count();
        let no = self.votes.len() - yes;
        room::roulette_votes(round, yes as i32, no as i32, result)
    }
}

/// Sets a value in a list that keeps its order.
pub fn put<T>(list: &mut Vec<(String, T)>, key: &str, value: T) {
    match list.iter_mut().find(|(k, _)| k == key) {
        Some(slot) => slot.1 = value,
        None => list.push((key.to_owned(), value)),
    }
}

impl Game {
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Does something later, unless the session is over by then.
    pub fn later(self: &Arc<Self>, delay: Duration, act: impl FnOnce(&Arc<Game>) + Send + 'static) {
        let game = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            if let Some(game) = game.upgrade() {
                act(&game);
            }
        });
    }

    fn tell_everyone(&self, msg: Msg) {
        self.room.post(msg.clone());
        self.room.to_page(msg);
    }

    /// Our own tastes, worked out again after ten minutes. Fails when the page does not answer in time.
    pub async fn my_taste(&self) -> Result<Profile, Failure> {
        if let Some((taste, at)) = &self.state().my_taste
            && at.elapsed() < TASTE_KEPT
        {
            return Ok(taste.clone());
        }
        let library = match self.room.eval(history::SCRIPT).await {
            Ok(library) => library,
            // Without Stremio, or if its library cannot be read, there is no history rather than an error.
            Err(PageError::Detached | PageError::Script(_)) => Value::Null,
            Err(e @ PageError::Timeout) => return Err(e.into()),
        };
        let now = Zoned::now();
        let history = history::parse(&library, now.date(), now.time_zone())?;
        let recent: Vec<_> = taste::recent(&history).into_iter().cloned().collect();
        let genres = self.catalog.genres_for(&recent).await;
        let taste = taste::build(&recent, &genres, now.date());
        tracing::info!("roulette: tastes from {} titles", taste.titles);
        let mut state = self.state();
        state.my_history = history.into_iter().map(|w| w.imdb).collect();
        state.my_taste = Some((taste.clone(), Instant::now()));
        Ok(taste)
    }

    /// The spin, plus what only concerns the person looking at it.
    pub fn for_our_page(&self, spin: &Msg, host: bool) -> Msg {
        let me = self.room.my_name();
        let veto_used = spin.arr("vetoUsed").unwrap_or(&[]);
        let veto_left = !veto_used.iter().any(|name| name.as_str() == Some(&me));
        let stats = self.stats.load();
        page::roulette_spin(
            // The page takes both kinds of draw the same way.
            &spin.clone().with("type", "roulette-spin"),
            host,
            veto_left,
            page::RouletteStats {
                picks: stats.picks,
                good: stats.good,
                rated: stats.good.wrapping_add(stats.bad),
            },
        )
    }

    // ---- When the host changes ----

    /// The films refused tonight, for the next host. None while a wheel turns, the room votes or a film is to open.
    pub fn hand_over(&self) -> Option<Vec<String>> {
        let state = self.state();
        (!state.is_busy()).then(|| state.refused.iter().cloned().collect())
    }

    /// We are the host now. A wheel that the last one left turning is called off: only they knew its films.
    pub fn take_over(&self, refused: &[String]) {
        let called_off = {
            let mut state = self.state();
            let films = refused.iter().filter(|id| is_film_id(id));
            state.refused.extend(films.cloned());
            state.close_vote();
            state.turning.then_some(state.round)
        };
        if let Some(round) = called_off {
            self.tell_everyone(room::roulette_error());
            self.state().stop(round);
        }
    }

    // ---- Vote and veto, on the host ----

    pub fn open_vote(self: &Arc<Self>, round: i32) {
        if !self.room.is_host() {
            return;
        }
        {
            let mut state = self.state();
            if state.no_vote {
                state.stop(round);
            }
            if round != state.round
                || state.vote_round == round
                || state.vote_round == round.wrapping_neg()
                || state.winner.is_none()
            {
                return;
            }
            state.vote_round = round;
            state.votes.clear();
        }
        self.tell_everyone(room::roulette_vote_open(round, VOTE_SECONDS));
        self.later(VOTE, move |game| game.close_vote(round));
    }

    fn add_vote(self: &Arc<Self>, who: &str, round: i32, yes: bool) {
        let people = self.room.members().len().max(1);
        let (tally, everyone) = {
            let mut state = self.state();
            if !state.vote_is_open(round) {
                return;
            }
            state.votes.insert(who.to_owned(), yes);
            (state.tally(round, None), state.votes.len() >= people)
        };
        self.tell_everyone(tally);
        if everyone {
            self.later(VOTE_SEEN, move |game| game.close_vote(round));
        }
    }

    fn close_vote(self: &Arc<Self>, round: i32) {
        if !self.room.is_host() {
            return;
        }
        let (tally, chosen) = {
            let mut state = self.state();
            if !state.vote_is_open(round) {
                return;
            }
            state.close_vote();
            let yes = state.votes.values().filter(|yes| **yes).count();
            let no = state.votes.len() - yes;
            let winner = state.winner.as_ref().map(|(id, _)| id.clone());
            let (result, chosen) = match yes.cmp(&no) {
                std::cmp::Ordering::Greater => ("yes", winner),
                std::cmp::Ordering::Equal => ("none", None),
                std::cmp::Ordering::Less => {
                    state.refuse_winner();
                    ("no", None)
                }
            };
            state.to_open += usize::from(chosen.is_some());
            (state.tally(round, Some(result)), chosen)
        };
        self.tell_everyone(tally);
        match chosen {
            Some(id) => self.later(RESULT_SEEN, move |game| {
                game.open_film(round, &id);
                game.state().to_open -= 1;
            }),
            None => self.state().stop(round),
        }
    }

    fn veto(&self, who: &str, round: i32) {
        {
            let mut state = self.state();
            if state.winner.is_none()
                || round != state.round
                || state.veto_used.iter().any(|name| name == who)
            {
                return;
            }
            state.veto_by(who);
        }
        self.room.post(room::roulette_vetoed(who));
        self.state().stop(round);
        let shown = if who == self.room.my_name() {
            self.texts.t("toi").to_string()
        } else {
            who.to_owned()
        };
        self.room.to_page(room::roulette_vetoed(&shown));
    }

    /// The host may have turned the wheel again since `round`. The film opens all the same, as in the original, and the
    /// new turn goes on.
    fn open_film(&self, round: i32, id: &str) {
        if !self.room.is_host() || !is_film_id(id) {
            return;
        }
        let name = {
            let mut state = self.state();
            state.close_vote();
            state.no_vote = round != state.round;
            match &state.winner {
                Some((winner, name)) if winner == id => name.clone(),
                _ => None,
            }
        };
        if self.is_series(id) {
            // Somebody came in during the vote whose program knows no series. It stays in the list.
            if !self.everyone_can() {
                self.tell_everyone(room::roulette_error());
                return self.state().stop(round);
            }
            self.room.post(room::rs_roulette_open(id, name.as_deref()));
            self.state().stop(round);
            return self.series_opens(id);
        }
        self.room.post(room::roulette_open(id, name.as_deref()));
        self.state().stop(round);
        self.film_opens(id, name.as_deref());
    }

    fn film_opens(&self, id: &str, name: Option<&str>) {
        let stats = self.stats.picked(id, name);
        self.room.to_page(page::roulette_open(id, stats.picks));
        if self.room.is_home() && self.list.load().iter().any(|f| f.id == id) {
            self.remove_from_list(id);
        }
    }

    /// If it was the last film the wheel chose, asks whether it was a good choice.
    pub fn film_watched(&self, imdb: &str) {
        let stats = self.stats.load();
        if stats.last.as_deref() == Some(imdb) && !stats.asked {
            self.room.to_page(page::roulette_feedback_ask(
                stats.last_name.as_deref().unwrap_or(""),
            ));
        }
    }

    // ---- Clicks in Stremio ----

    pub fn on_page(self: &Arc<Self>, kind: &str, msg: &Msg) -> Result<(), Failure> {
        if kind.starts_with("roulette-list") {
            self.on_list_page(kind, msg);
            return Ok(());
        }
        if kind.starts_with("rs-roulette") {
            self.together_on_page(kind, msg);
            return Ok(());
        }
        let host = self.room.is_host();
        let round = self.state().round;
        match kind {
            "roulette" if host => {
                self.turn(Options::read(msg), None);
            }
            "roulette" => self.ask_for_a_turn(msg),
            "roulette-go" => self.open_film(round, msg.str("id").unwrap_or("")),
            "roulette-done" if host => {
                if given(msg, "round").map(Value::to_i32).transpose()? == Some(round) {
                    self.open_vote(round);
                }
            }
            "roulette-vote" if host => {
                self.add_vote(&self.room.my_name(), round, msg.flag("yes"));
            }
            "roulette-vote" => self.room.post(room::roulette_vote(round, msg.flag("yes"))),
            "roulette-veto" if host => self.veto(&self.room.my_name(), round),
            "roulette-veto" => self.room.post(room::roulette_veto(round)),
            "roulette-react" => {
                if let Some(emoji) = msg.str("e").filter(|e| REACTIONS.contains(e)) {
                    self.room.post(room::roulette_react(emoji));
                }
            }
            "roulette-trailer" => {
                if let Some(yt) = msg.str("yt").filter(|yt| is_trailer(yt)) {
                    (self.open_url)(&format!("https://www.youtube.com/watch?v={yt}"));
                }
            }
            "roulette-feedback" => self.stats.feedback(msg.flag("good")),
            _ => {}
        }
        Ok(())
    }

    // ---- From the room ----

    /// The relay only lets the host send what is the host's to say.
    pub fn on_room(self: &Arc<Self>, kind: &str, msg: Msg) -> Result<(), Failure> {
        if kind.starts_with("roulette-list") {
            self.on_list_room(kind, &msg);
            return Ok(());
        }
        if kind.starts_with("rs-roulette") && kind != "rs-roulette-spin" {
            self.together_on_room(kind, &msg);
            return Ok(());
        }
        let host = self.room.is_host();
        let from = msg.from_name();
        let round = given(&msg, "round").map_or(Ok(0), Value::to_i32)?;
        match kind {
            "roulette-ask" => {
                {
                    let mut state = self.state();
                    state.round = round;
                    state.turning = true;
                }
                let by = msg.str("by").unwrap_or(from);
                // The host turns it, for one of us.
                let ours = by != from && by == self.room.my_name();
                let toi = self.texts.t("toi");
                self.room
                    .to_page(page::roulette_wait(if ours { &toi } else { by }));
                self.answer(move |_, taste| {
                    let genres = taste.genres.into_iter().map(|(g, v)| (g, v.into()));
                    room::roulette_taste(round, genres.collect(), taste.titles)
                });
            }
            "roulette-taste" if host => {
                let taste = read_taste(&msg)?;
                let mut state = self.state();
                if round == state.round {
                    put(&mut state.tastes, from, taste);
                }
            }
            "roulette-check" => {
                let mut asked = strings(msg.arr("ids").unwrap_or(&[]));
                asked.truncate(SHORTLIST);
                self.answer(move |game, _| {
                    let state = game.state();
                    asked.retain(|id| state.my_history.contains(id));
                    room::roulette_seen(round, &asked)
                });
            }
            "roulette-seen" if host => {
                let mut state = self.state();
                if round == state.round {
                    let seen = strings(msg.arr("seen").unwrap_or(&[]));
                    state.seen_by_room.extend(seen.into_iter().take(SHORTLIST));
                    state.seen_answered.insert(from.to_owned());
                }
            }
            "rs-roulette-spin" if !self.is_from_host(from) => {}
            "roulette-spin" | "rs-roulette-spin" => {
                self.keep_spin(round, &msg);
                self.room.to_page(self.for_our_page(&msg, false));
            }
            "roulette-vote" if host => self.add_vote(from, round, msg.flag("yes")),
            "roulette-veto" if host => self.veto(from, round),
            "roulette-react" => {
                if let Some(emoji) = msg.str("e").filter(|e| REACTIONS.contains(e)) {
                    self.room.to_page(page::roulette_react(emoji, from));
                }
            }
            "roulette-vote-open" | "roulette-votes" | "roulette-vetoed" | "roulette-error" => {
                {
                    let mut state = self.state();
                    let result = msg.str("result");
                    match (kind, result) {
                        ("roulette-votes", Some("no")) => state.refuse_winner(),
                        ("roulette-vetoed", _) => state.veto_by(msg.str("by").unwrap_or("")),
                        _ => {}
                    }
                    if matches!(kind, "roulette-vetoed" | "roulette-error")
                        || matches!(result, Some("no" | "none"))
                    {
                        state.turning = false;
                    }
                }
                self.room.to_page(msg);
            }
            "roulette-open" => {
                self.state().its_over();
                if let Some(id) = msg.str("id").filter(|id| is_film_id(id)) {
                    let name = msg.str("name").filter(|name| len_utf16(name) <= 80);
                    self.film_opens(id, name);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// What we need of someone else's wheel if we are the host after them.
    fn keep_spin(&self, round: i32, spin: &Msg) {
        let place = given(spin, "winner").and_then(|at| at.to_i32().ok());
        let films = spin.arr("items").unwrap_or(&[]).iter().take(MOST_SHOWN);
        let films: Vec<&Msg> = films.filter_map(Value::as_obj).collect();
        let id = |film: &&Msg| {
            film.str("id")
                .filter(|id| is_film_id(id))
                .map(str::to_owned)
        };
        let winner = place.and_then(|at| films.get(usize::try_from(at).ok()?));
        let series = films.iter().filter(|film| film.flag("series"));
        self.series_on_the_wheel(series.filter_map(id));
        let mut state = self.state();
        state.round = round;
        state.turning = true;
        state.winner = winner.and_then(|film| Some((id(film)?, film.str("name").map(cut_name))));
        state.veto_used = strings(spin.arr("vetoUsed").unwrap_or(&[]));
        state.veto_used.truncate(MAX_CLIENTS_PER_ROOM);
        state.were_shown(films.iter().filter_map(id));
    }

    /// Answers the host once we know our own tastes. If the page does not tell, or too many answers wait for it
    /// already, the host waits in vain.
    fn answer(self: &Arc<Self>, say: impl FnOnce(&Game, Profile) -> Msg + Send + 'static) {
        let Ok(place) = self.answering.clone().try_acquire_owned() else {
            tracing::warn!("roulette: no answer to the host: too many wait for the page");
            return;
        };
        let game = self.clone();
        tokio::spawn(async move {
            let _place = place;
            match game.my_taste().await {
                Ok(taste) => game.room.post(say(&game, taste)),
                Err(e) => tracing::warn!("roulette: no answer to the host: {e}"),
            }
        });
    }
}

fn cut_name(name: &str) -> String {
    cut_utf16(name, 80)
}

/// A field that is there and not null.
fn given<'a>(msg: &'a Msg, key: &str) -> Option<&'a Value> {
    msg.get(key).filter(|v| !v.is_null())
}

/// Someone else's tastes, kept within bounds. One unreadable number and the message does not count.
fn read_taste(msg: &Msg) -> Result<Profile, Failure> {
    let titles = given(msg, "titles").map_or(Ok(0), Value::to_i32)?;
    let mut genres = Vec::new();
    if let Some(sent) = msg.obj("genres") {
        for (genre, share) in sent.iter().take(40) {
            if len_utf16(genre) <= 30 && !share.is_null() {
                genres.push((genre.to_owned(), share.to_f64()?.clamp(0.0, 1.0)));
            }
        }
    }
    Ok(Profile {
        genres,
        titles: titles.clamp(0, 10_000),
    })
}
