//! One turn of the wheel, on the host: ask everyone's tastes, choose films, ask who saw them, draw.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use rand::RngCore;
use wt_protocol::room::{Compat, Spin, SpinItem};
use wt_protocol::{Msg, json, page, room};

use crate::catalog::{GENRES, strings};
use crate::draw;
use crate::game::{Game, State};
use crate::taste::{self, Film, MIN_TITLES, Mode, Profile};

const TASTE_WAIT: Duration = Duration::from_secs(8);
const SEEN_WAIT: Duration = Duration::from_secs(5);
/// Films the room is asked about.
pub const SHORTLIST: usize = 60;
const REEL: usize = 12;
const BATTLE_REEL: usize = 20;
const MAX_CHOSEN_GENRES: usize = 4;
/// The vote opens by itself when the host's page never says that the wheel stopped.
const SPIN_WAIT: Duration = Duration::from_secs(30);
const BATTLE_WAIT: Duration = Duration::from_secs(60);

/// Anything that stops a turn. The room only learns that there was an error.
pub type Failure = Box<dyn std::error::Error + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Taste,
    Genres,
    /// The room's own list.
    List,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Taste => "taste",
            Source::Genres => "genres",
            Source::List => "list",
        }
    }
}

/// What the host chose before turning the wheel.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub mode: Mode,
    pub battle: bool,
    pub mystery: bool,
    pub source: Source,
    /// Empty unless they are the source.
    pub genres: Vec<String>,
}

impl Options {
    pub fn read(msg: &Msg) -> Options {
        let mut genres: Vec<String> = Vec::new();
        for genre in strings(msg.arr("genres").unwrap_or(&[])) {
            if GENRES.contains(&genre.as_str()) && !genres.contains(&genre) {
                genres.push(genre);
            }
        }
        genres.truncate(MAX_CHOSEN_GENRES);
        let source = match msg.str("source") {
            Some("genres") if !genres.is_empty() => Source::Genres,
            Some("list") => Source::List,
            _ => Source::Taste,
        };
        if source != Source::Genres {
            genres.clear();
        }
        Options {
            mode: match source {
                Source::List => Mode::Classic,
                _ => Mode::read(msg.str("mode")),
            },
            battle: msg.flag("battle"),
            mystery: msg.flag("mystery"),
            source,
            genres,
        }
    }
}

/// What the films were chosen from.
struct Choice {
    /// Everyone's tastes. Nobody's when the list was the source.
    people: Vec<(String, Profile)>,
    top: Vec<String>,
    films: Vec<Film>,
    /// Which of them are series. Only the list has any.
    series: HashSet<String>,
}

impl Game {
    /// Does nothing while the wheel is already turning. `guest`: who asked us for it. They do not end what goes on; we may.
    /// The turn is theirs when this returns, so that the first one who asks gets it.
    pub fn turn(self: &Arc<Self>, options: Options, guest: Option<String>) {
        let Ok(mut chance) = self.chance.clone().try_lock_owned() else {
            return;
        };
        if guest.is_some() && self.state().is_busy() {
            return;
        }
        let round = self.state().next_round();
        let game = self.clone();
        tokio::spawn(async move {
            if let Err(e) = game.draw(round, options, guest, &mut **chance).await {
                tracing::warn!("roulette: {e}");
                // Someone who is no longer the host cannot say so to the others, and need not.
                game.room.post(room::roulette_error());
                game.state().stop(round);
                game.room.to_page(room::roulette_error());
            }
        });
    }

    async fn draw(
        self: &Arc<Self>,
        round: i32,
        mut options: Options,
        guest: Option<String>,
        chance: &mut (dyn RngCore + Send),
    ) -> Result<(), Failure> {
        let me = self.room.my_name();
        tracing::info!("roulette: round {round}, {options:?}");
        let by = guest.as_deref().unwrap_or(&me);
        self.room.post(room::roulette_ask(round, by));
        let toi = self.texts.t("toi");
        self.room
            .to_page(page::roulette_wait(guest.as_deref().unwrap_or(&toi)));

        let choice = match options.source {
            Source::List => {
                let (films, series) = self.films_of_the_list(chance).await?;
                Choice {
                    people: Vec::new(),
                    top: Vec::new(),
                    films,
                    series,
                }
            }
            _ => {
                self.films_for_the_room(round, &me, &mut options, chance)
                    .await?
            }
        };

        let shown_lately: HashSet<String> = self.state().shown_lately.iter().cloned().collect();
        let scores: Vec<(&str, f64)> = choice
            .films
            .iter()
            .map(|f| (f.id.as_str(), f.score))
            .collect();
        let size = if options.battle { BATTLE_REEL } else { REEL };
        let items: Vec<&Film> = draw::reel(chance, &scores, size, &shown_lately)
            .into_iter()
            .map(|i| &choice.films[i])
            .collect();
        self.state().were_shown(items.iter().map(|f| f.id.clone()));

        let score_of =
            |places: &[usize]| -> Vec<f64> { places.iter().map(|i| items[*i].score).collect() };
        let mut left: Vec<usize> = (0..items.len()).collect();
        let mut picks = Vec::new();
        for _ in 0..if options.battle {
            items.len().min(3)
        } else {
            1
        } {
            picks.push(left.remove(draw::winner(chance, &score_of(&left))));
        }
        let eliminated = if options.battle {
            draw::eliminations(chance, &score_of(&picks))
        } else {
            Vec::new()
        };
        let winner = (0..picks.len())
            .find(|i| !eliminated.contains(i))
            .map(|i| picks[i])
            .ok_or("no film is left")?;
        let reels: Vec<Vec<usize>> = picks
            .iter()
            .map(|pick| {
                let others = draw::shuffle(chance, (0..items.len()).filter(|i| i != pick));
                // The room's list may be short: its films then appear more than once.
                let mut reel: Vec<usize> = others.into_iter().cycle().take(REEL - 1).collect();
                reel.push(*pick);
                draw::shuffle(chance, reel)
            })
            .collect();

        let veto_used = {
            let mut state = self.state();
            state.winner = Some((items[winner].id.clone(), items[winner].name.clone()));
            state.veto_used.clone()
        };
        let indexes = |places: &[usize]| places.iter().map(|i| *i as i32).collect::<Vec<i32>>();
        let spin = room::roulette_spin(&Spin {
            round,
            by: by.to_owned(),
            mode: options.mode.name().to_owned(),
            battle: options.battle,
            mystery: options.mystery,
            reels: reels.iter().map(|r| indexes(r)).collect(),
            picks: indexes(&picks),
            eliminated: indexes(&eliminated),
            winner: winner as i32,
            common: if options.mode == Mode::Classic || options.source == Source::Genres {
                choice.top
            } else {
                Vec::new()
            },
            source: options.source.name().to_owned(),
            compat: compat(&choice.people),
            fits: if choice.people.len() > 1 {
                taste::best_fit(&choice.people, &items[winner].genres).map(str::to_owned)
            } else {
                None
            },
            veto_used,
            items: items
                .iter()
                .map(|f| spin_item(f))
                .collect::<Result<_, Failure>>()?,
        });
        let with_series = items.iter().any(|f| choice.series.contains(&f.id));
        let spin = if with_series {
            self.series_on_the_wheel(choice.series.iter().cloned());
            room::rs_roulette_spin(&spin, |id| choice.series.contains(id))
        } else {
            spin
        };
        // A rating that is not a finite number cannot be sent.
        json::write_msg(&spin)?;
        if !self.room.is_host() {
            return Err("someone else is the host now".into());
        }
        if with_series && !self.everyone_can() {
            return Err("somebody came in whose program knows no series".into());
        }
        let for_us = self.for_our_page(&spin, true);
        self.room.post(spin);
        self.room.to_page(for_us);
        let wait = if options.battle {
            BATTLE_WAIT
        } else {
            SPIN_WAIT
        };
        self.later(wait, move |game| game.open_vote(round));
        Ok(())
    }

    /// The films the room chose, without tastes and without asking who saw them: they were chosen on purpose. Those
    /// refused tonight are left out as long as there are others. With them, which ones are series.
    async fn films_of_the_list(
        &self,
        chance: &mut (dyn RngCore + Send),
    ) -> Result<(Vec<Film>, HashSet<String>), Failure> {
        let list = if self.room.is_home() {
            self.list.load()
        } else {
            self.list_from_home().await?
        };
        let series = if self.everyone_can() {
            self.series()
        } else {
            Vec::new()
        };
        let which = series.iter().map(|s| s.id.clone()).collect();
        let all: Vec<Film> = list.into_iter().chain(series).map(from_list).collect();
        let refused = self.state().refused.clone();
        let mut films = draw::shuffle(
            chance,
            all.iter().filter(|f| !refused.contains(&f.id)).cloned(),
        );
        if films.is_empty() {
            films = draw::shuffle(chance, all);
        }
        if films.is_empty() {
            return Err("the list is empty".into());
        }
        Ok((films, which))
    }

    /// Films that suit everyone's tastes and that nobody saw. May change the mode.
    async fn films_for_the_room(
        &self,
        round: i32,
        me: &str,
        options: &mut Options,
        chance: &mut (dyn RngCore + Send),
    ) -> Result<Choice, Failure> {
        let mine = self.my_taste().await?;
        let others: Vec<String> = self
            .room
            .members()
            .into_iter()
            .filter(|m| m != me)
            .collect();
        self.wait_until(TASTE_WAIT, |s| {
            others
                .iter()
                .all(|m| s.tastes.iter().any(|(name, _)| name == m))
        })
        .await;
        let mut people = self.state().tastes.clone();
        crate::game::put(&mut people, me, mine);
        let answered: Vec<&str> = people
            .iter()
            .map(|(name, _)| name.as_str())
            .filter(|name| *name != me)
            .collect();

        let (combined, mut avoided) = taste::merge(people.iter().map(|(_, p)| p));
        let top = if options.source == Source::Genres {
            // Asked for by name, so nobody's history rules them out.
            avoided.retain(|g| !options.genres.iter().any(|chosen| chosen == g));
            options.genres.clone()
        } else {
            // The two genres the room shares most, and one of the next few, which changes from one draw to the next.
            let mut top = taste::top_genres(&combined, 6);
            let next = top.split_off(top.len().min(2));
            top.extend(draw::shuffle(chance, next).into_iter().next());
            top
        };
        let excluded: HashSet<String> = {
            let state = self.state();
            state.my_history.union(&state.refused).cloned().collect()
        };

        let mut films = self
            .ranked(&top, &combined, &avoided, &excluded, options, chance)
            .await?;
        if films.is_empty() && options.mode != Mode::Classic {
            tracing::info!("roulette: no film for this mode, classic instead");
            options.mode = Mode::Classic;
            films = self
                .ranked(&top, &combined, &avoided, &excluded, options, chance)
                .await?;
        }
        if films.is_empty() {
            return Err("the catalogue has no film for the room".into());
        }
        films.truncate(SHORTLIST);

        if !answered.is_empty() {
            let ids: Vec<String> = films.iter().map(|f| f.id.clone()).collect();
            self.room.post(room::roulette_check(round, &ids));
            self.wait_until(SEEN_WAIT, |s| {
                answered.iter().all(|name| s.seen_answered.contains(*name))
            })
            .await;
            let state = self.state();
            if films.iter().any(|f| !state.seen_by_room.contains(&f.id)) {
                films.retain(|f| !state.seen_by_room.contains(&f.id));
            }
        }
        Ok(Choice {
            people,
            top,
            films,
            series: HashSet::new(),
        })
    }

    async fn ranked(
        &self,
        top: &[String],
        combined: &taste::Shares,
        avoided: &[&str],
        excluded: &HashSet<String>,
        options: &Options,
        chance: &mut (dyn RngCore + Send),
    ) -> Result<Vec<Film>, Failure> {
        let pool = self.catalog.candidates(top, options.mode, chance).await?;
        let mut films = taste::rank(pool, combined, avoided, excluded, options.mode);
        // The catalogue by year knows nothing of genres.
        films.retain(|f| {
            options.genres.is_empty() || f.genres.iter().any(|g| options.genres.contains(g))
        });
        Ok(films)
    }

    /// Looks every 200 ms, as the original does.
    async fn wait_until(&self, limit: Duration, done: impl Fn(&State) -> bool) {
        const STEP: Duration = Duration::from_millis(200);
        let mut waited = Duration::ZERO;
        while waited < limit && !done(&self.state()) {
            tokio::time::sleep(STEP).await;
            waited += STEP;
        }
    }
}

/// The four closest pairs among those with enough history.
fn compat(people: &[(String, Profile)]) -> Vec<Compat> {
    let mut valid: Vec<&(String, Profile)> = people
        .iter()
        .filter(|(_, p)| p.titles >= MIN_TITLES)
        .collect();
    valid.sort_by(|a, b| taste::ordinal(&a.0, &b.0));
    let mut pairs = Vec::new();
    for (i, (a, ours)) in valid.iter().enumerate() {
        for (b, theirs) in &valid[i + 1..] {
            pairs.push(Compat {
                a: a.clone(),
                b: b.clone(),
                pct: taste::compatibility(ours, theirs),
            });
        }
    }
    pairs.sort_by_key(|c| std::cmp::Reverse(c.pct));
    pairs.truncate(4);
    pairs
}

fn spin_item(film: &Film) -> Result<SpinItem, Failure> {
    Ok(SpinItem {
        id: film.id.clone(),
        // Only a list edited by hand lacks one. The original fails here too.
        name: film.name.clone().ok_or("a film has no name")?,
        year: film.year.clone(),
        poster: film.poster.clone(),
        genres: film.genres.clone(),
        rating: film.rating,
        trailer: film.trailer.clone(),
    })
}

fn from_list(film: room::ListFilm) -> Film {
    Film {
        id: film.id,
        name: film.name,
        year: film.year,
        poster: film.poster,
        genres: film.genres,
        rating: film.rating,
        minutes: film.minutes,
        trailer: film.trailer,
        // The room chose them all, so they are all as likely.
        score: 1.0,
    }
}
