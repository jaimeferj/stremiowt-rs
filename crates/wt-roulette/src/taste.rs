//! What a person likes, from what they watched, and how well a film suits a room. No files, no network, no chance.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use jiff::civil::Date;

use crate::history::Watched;

/// Older history teaches little more and would cost requests.
const MAX_TITLES: usize = 60;
/// With fewer titles there is no taste to speak of: the person does not count.
pub const MIN_TITLES: i32 = 5;
/// Genres that divide people: someone who never watches one, with enough history, probably does not want it.
const DIVISIVE: [&str; 10] = [
    "Horror",
    "Romance",
    "Animation",
    "Documentary",
    "Family",
    "Western",
    "War",
    "Sport",
    "Biography",
    "History",
];
const MIN_TITLES_TO_AVOID: i32 = 15;
const RECENT_DAYS: i32 = 90;

/// Genre → share. The order is that of the original's dictionaries, since sums of doubles depend on it.
pub type Shares = Vec<(String, f64)>;

/// One person's tastes: the share of each genre, and how many titles they come from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub genres: Shares,
    pub titles: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Film {
    pub id: String,
    pub name: Option<String>,
    pub year: Option<String>,
    pub poster: Option<String>,
    pub genres: Vec<String>,
    pub rating: f64,
    pub minutes: i32,
    /// A YouTube identifier.
    pub trailer: Option<String>,
    pub score: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Classic,
    Horror,
    Nanar,
    Nineties,
    Gem,
    Short,
}

impl Mode {
    /// Anything unknown is the classic mode.
    pub fn read(name: Option<&str>) -> Mode {
        match name {
            Some("horror") => Mode::Horror,
            Some("nanar") => Mode::Nanar,
            Some("90s") => Mode::Nineties,
            Some("gem") => Mode::Gem,
            Some("short") => Mode::Short,
            _ => Mode::Classic,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Classic => "classic",
            Mode::Horror => "horror",
            Mode::Nanar => "nanar",
            Mode::Nineties => "90s",
            Mode::Gem => "gem",
            Mode::Short => "short",
        }
    }

    pub fn accepts(self, film: &Film) -> bool {
        match self {
            Mode::Classic => film.rating >= 6.0,
            Mode::Horror => film.rating >= 5.5 && film.genres.iter().any(|g| g == "Horror"),
            Mode::Nanar => (2.5..=5.6).contains(&film.rating),
            Mode::Nineties => {
                film.rating >= 6.0 && film.year.as_deref().is_some_and(|y| y.starts_with("199"))
            }
            Mode::Gem => film.rating >= 7.3,
            Mode::Short => film.rating >= 6.0 && (70..=100).contains(&film.minutes),
        }
    }
}

/// `StringComparer.Ordinal`: by UTF-16 unit, which is not the order of code points above U+FFFF.
pub fn ordinal(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `OrderByDescending` on doubles: NaN is the lowest.
fn descending(a: f64, b: f64) -> Ordering {
    b.partial_cmp(&a)
        .unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()))
}

fn share(shares: &Shares, genre: &str) -> f64 {
    shares
        .iter()
        .find(|(g, _)| g == genre)
        .map_or(0.0, |(_, v)| *v)
}

/// The films and series that count, latest first.
pub fn recent(history: &[Watched]) -> Vec<&Watched> {
    let mut recent: Vec<&Watched> = history
        .iter()
        .filter(|w| w.kind == "movie" || w.kind == "series")
        .collect();
    recent.sort_by_key(|w| std::cmp::Reverse(w.date));
    recent.truncate(MAX_TITLES);
    recent
}

/// Recent titles weigh more, and a series a little more than a film once many episodes were watched.
pub fn build(
    history: &[Watched],
    genres_of: &HashMap<String, Vec<String>>,
    today: Date,
) -> Profile {
    let mut profile = Profile::default();
    let mut total = 0.0;
    for w in recent(history) {
        let Some(genres) = genres_of.get(&w.imdb).filter(|g| !g.is_empty()) else {
            continue;
        };
        let mut weight = 1.0;
        if w.kind == "series" {
            weight += f64::from(w.episodes.wrapping_add(1)).ln() / 2f64.ln() / 2.0;
        }
        if (today - w.date).get_days() <= RECENT_DAYS {
            weight *= 1.5;
        }
        for g in genres {
            match profile.genres.iter_mut().find(|(known, _)| known == g) {
                Some((_, v)) => *v += weight,
                None => profile.genres.push((g.clone(), weight)),
            }
        }
        total += weight;
        profile.titles += 1;
    }
    for (_, v) in &mut profile.genres {
        *v = (*v / total * 1000.0).round_ties_even() / 1000.0;
    }
    profile
}

/// The room's tastes: the average share of each genre among those with enough history, and the genres nobody should
/// have to sit through because someone never watches them.
pub fn merge<'a>(profiles: impl IntoIterator<Item = &'a Profile>) -> (Shares, Vec<&'static str>) {
    let valid: Vec<&Profile> = profiles
        .into_iter()
        .filter(|p| p.titles >= MIN_TITLES)
        .collect();
    let avoided: Vec<&str> = DIVISIVE
        .into_iter()
        .filter(|g| {
            valid.iter().any(|p| {
                // Written this way round, a share that is not a number counts as avoided, as it does there.
                let watches = share(&p.genres, g) > 0.02;
                p.titles >= MIN_TITLES_TO_AVOID && !watches
            })
        })
        .collect();
    let mut combined = Shares::new();
    for (genre, _) in valid.iter().flat_map(|p| &p.genres) {
        if !avoided.contains(&genre.as_str()) && !combined.iter().any(|(g, _)| g == genre) {
            let sum: f64 = valid.iter().map(|p| share(&p.genres, genre)).sum();
            combined.push((genre.clone(), sum / valid.len() as f64));
        }
    }
    (combined, avoided)
}

pub fn top_genres(combined: &Shares, count: usize) -> Vec<String> {
    let mut all: Vec<&(String, f64)> = combined.iter().collect();
    all.sort_by(|a, b| descending(a.1, b.1).then_with(|| ordinal(&a.0, &b.0)));
    all.into_iter()
        .take(count)
        .map(|(g, _)| g.clone())
        .collect()
}

/// Mostly how well it suits the tastes, a little its rating. Without tastes, only the rating.
fn score(film: &Film, combined: &Shares, mode: Mode) -> f64 {
    let quality = match mode {
        // The worse, the better.
        Mode::Nanar => (6.0 - film.rating) / 3.0,
        _ => (film.rating - 5.0) / 4.0,
    }
    .clamp(0.0, 1.0);
    if combined.is_empty() || film.genres.is_empty() {
        return quality;
    }
    let shares: f64 = film.genres.iter().map(|g| share(combined, g)).sum();
    0.75 * (shares / (film.genres.len() as f64).sqrt()) + 0.25 * quality
}

/// Films nobody saw, of no avoided genre, long enough and right for the mode; best first.
pub fn rank(
    pool: Vec<Film>,
    combined: &Shares,
    avoided: &[&str],
    seen: &HashSet<String>,
    mode: Mode,
) -> Vec<Film> {
    let unwanted = |g: &String| {
        // Horror was asked for by name, so nobody's history rules it out.
        avoided.contains(&g.as_str()) && !(mode == Mode::Horror && g == "Horror")
    };
    let mut met = HashSet::new();
    let mut ranked: Vec<Film> = pool
        .into_iter()
        .filter(|f| {
            !seen.contains(&f.id)
                && !f.genres.iter().any(unwanted)
                && (f.minutes == 0 || f.minutes >= 70)
                && mode.accepts(f)
        })
        .filter(|f| met.insert(f.id.clone()))
        .map(|f| Film {
            score: score(&f, combined, mode),
            ..f
        })
        .collect();
    ranked.sort_by(|a, b| descending(a.score, b.score).then_with(|| ordinal(&a.id, &b.id)));
    ranked
}

/// How much two people watch the same genres, 0 to 100.
pub fn compatibility(a: &Profile, b: &Profile) -> i32 {
    let only_b = b
        .genres
        .iter()
        .filter(|(g, _)| !a.genres.iter().any(|(known, _)| known == g));
    let (mut dot, mut na, mut nb) = (0.0, 0.0, 0.0);
    for (g, _) in a.genres.iter().chain(only_b) {
        let (x, y) = (share(&a.genres, g), share(&b.genres, g));
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        return 0;
    }
    (100.0 * dot / (na * nb).sqrt()).round_ties_even() as i32
}

/// Whose tastes the film suits best, among those with enough history.
pub fn best_fit<'a>(people: &'a [(String, Profile)], genres: &[String]) -> Option<&'a str> {
    let mut fits: Vec<(&str, f64)> = people
        .iter()
        .filter(|(_, p)| p.titles >= MIN_TITLES)
        .map(|(name, p)| {
            (
                name.as_str(),
                genres.iter().map(|g| share(&p.genres, g)).sum(),
            )
        })
        .filter(|(_, fit)| *fit > 0.0)
        .collect();
    fits.sort_by(|a, b| descending(a.1, b.1).then_with(|| ordinal(a.0, b.0)));
    fits.first().map(|(name, _)| *name)
}
