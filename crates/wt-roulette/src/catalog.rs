//! Stremio's film catalogue: the genres of what people watched, films for the wheel, and one film for the list.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::future::join_all;
use futures_util::stream::{self, StreamExt};
use rand::RngCore;
use regex::Regex;
use wt_protocol::text::{cut_utf16, escape_url};
use wt_protocol::{Msg, Value, json};

use crate::draw;
use crate::files;
use crate::history::Watched;
use crate::taste::{Film, Mode};

const GENRES_AT_ONCE: usize = 6;
const GENRES_WAIT: Duration = Duration::from_secs(15);
const PAGE_WAIT: Duration = Duration::from_secs(6);
const FILM_WAIT: Duration = Duration::from_secs(8);

/// Genres anyone may choose for the wheel.
pub const GENRES: [&str; 19] = [
    "Action",
    "Adventure",
    "Animation",
    "Biography",
    "Comedy",
    "Crime",
    "Documentary",
    "Drama",
    "Family",
    "Fantasy",
    "History",
    "Horror",
    "Mystery",
    "Romance",
    "Sci-Fi",
    "Sport",
    "Thriller",
    "War",
    "Western",
];

/// .NET's `\d` takes any decimal digit of the basic plane, and its `$` lets one line feed follow.
fn dotnet_regex(pattern: &str) -> Regex {
    let pattern = pattern
        .replace(r"\d", r"[\p{Nd}&&[\x00-\x{FFFF}]]")
        .replace('$', r"\n?\z");
    Regex::new(&pattern).expect("a pattern of ours")
}

/// An IMDb identifier, as accepted from the room and the page.
pub fn is_film_id(id: &str) -> bool {
    static ID: LazyLock<Regex> = LazyLock::new(|| dotnet_regex(r"^tt\d{1,10}$"));
    ID.is_match(id)
}

/// A YouTube identifier.
pub fn is_trailer(yt: &str) -> bool {
    static YT: LazyLock<Regex> = LazyLock::new(|| dotnet_regex(r"^[A-Za-z0-9_-]{11}$"));
    YT.is_match(yt)
}

/// A film's length does not fit in 32 bits, or is not written in ASCII digits. The original gives up on the whole
/// answer then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadRuntime;

impl std::fmt::Display for BadRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("unreadable length of a film")
    }
}
impl std::error::Error for BadRuntime {}

#[derive(Clone)]
pub struct Catalog(Arc<Inner>);

struct Inner {
    http: reqwest::Client,
    base: String,
    cache_file: PathBuf,
    /// Title → list of genres, in the order they were learnt. None until first needed.
    genres: Mutex<Option<Msg>>,
}

impl Catalog {
    pub fn new(base: &str, cache_file: PathBuf) -> Catalog {
        let http = reqwest::Client::builder()
            // What .NET's client does.
            .http1_only()
            .http1_title_case_headers()
            .build()
            .expect("a client without special settings");
        Catalog(Arc::new(Inner {
            http,
            base: base.trim_end_matches('/').to_owned(),
            cache_file,
            genres: Mutex::new(None),
        }))
    }

    /// The genres of each title, as far as they are known after 15 s. Only new titles are asked for.
    pub async fn genres_for(&self, titles: &[Watched]) -> HashMap<String, Vec<String>> {
        let missing: Vec<(String, String)> = {
            let mut cache = self.0.genres();
            let known = cache.get_or_insert_with(|| read_genres(&self.0.cache_file));
            titles
                .iter()
                .filter(|t| !known.contains(&t.imdb))
                .map(|t| {
                    let kind = if t.kind == "series" {
                        "series"
                    } else {
                        "movie"
                    };
                    (t.imdb.clone(), format!("/meta/{kind}/{}.json", t.imdb))
                })
                .collect()
        };
        let learnt = !missing.is_empty();
        if learnt {
            let inner = self.0.clone();
            // A task of its own: what comes after the 15 s is still kept for the next draw.
            let all = tokio::spawn(async move {
                let inner = &*inner;
                stream::iter(missing)
                    .for_each_concurrent(GENRES_AT_ONCE, |(imdb, path)| async move {
                        let answer = inner.get(&path, PAGE_WAIT).await;
                        if let Some(meta) = answer.as_ref().and_then(|a| a.obj("meta"))
                            && let Some(known) = inner.genres().as_mut()
                        {
                            known.set(&imdb, genres_of(meta));
                        }
                    })
                    .await;
            });
            let _ = tokio::time::timeout(GENRES_WAIT, all).await;
        }
        let known = self.0.genres();
        let empty = Msg::new();
        let known = known.as_ref().unwrap_or(&empty);
        if learnt {
            files::save(&self.0.cache_file, known.clone());
        }
        titles
            .iter()
            .filter_map(|t| Some((t.imdb.clone(), strings(known.arr(&t.imdb)?))))
            .collect()
    }

    /// Films to choose from. Pages that do not answer in time are left out.
    pub async fn candidates(
        &self,
        genres: &[String],
        mode: Mode,
        rng: &mut (dyn RngCore + Send),
    ) -> Result<Vec<Film>, BadRuntime> {
        let pages = pages(genres, mode, rng);
        let answers = join_all(pages.iter().map(|path| self.0.get(path, PAGE_WAIT))).await;
        answers
            .iter()
            .flatten()
            .filter_map(|answer| answer.arr("metas"))
            .flatten()
            .filter_map(Value::as_obj)
            .filter_map(|meta| to_film(meta).transpose())
            .collect()
    }

    /// One film, or None if the catalogue does not know it.
    pub async fn film(&self, id: &str) -> Result<Option<Film>, BadRuntime> {
        self.title("movie", id).await
    }

    /// The same for a series.
    pub async fn series(&self, id: &str) -> Result<Option<Film>, BadRuntime> {
        self.title("series", id).await
    }

    async fn title(&self, kind: &str, id: &str) -> Result<Option<Film>, BadRuntime> {
        // `is_film_id` accepts a line feed at the end, which our client would drop and .NET's escapes.
        let id = id.replace('\n', "%0A");
        let answer = self
            .0
            .get(&format!("/meta/{kind}/{id}.json"), FILM_WAIT)
            .await;
        match answer.as_ref().and_then(|a| a.obj("meta")) {
            Some(meta) => to_film(meta),
            None => Ok(None),
        }
    }
}

impl Inner {
    fn genres(&self) -> MutexGuard<'_, Option<Msg>> {
        self.genres.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The object at `path`; None whatever went wrong.
    async fn get(&self, path: &str, wait: Duration) -> Option<Msg> {
        let answer = tokio::time::timeout(wait, async {
            let answer = self.http.get(format!("{}{path}", self.base)).send().await?;
            let status = answer.status();
            Ok::<_, reqwest::Error>((status, answer.text().await?))
        })
        .await;
        match answer {
            Ok(Ok((status, body))) if status.is_success() => match json::parse_msg(&body) {
                Ok(msg) => msg,
                Err(e) => {
                    tracing::warn!("catalogue: {path}: {e}");
                    None
                }
            },
            Ok(Ok((status, _))) => {
                tracing::warn!("catalogue: {path}: {status}");
                None
            }
            Ok(Err(e)) => {
                tracing::warn!("catalogue: {path}: {}", e.without_url());
                None
            }
            Err(_) => {
                tracing::warn!("catalogue: {path}: no answer in {wait:?}");
                None
            }
        }
    }
}

/// `genres.json`: title → genres. Whatever is not a list becomes an empty one.
pub fn read_genres(file: &std::path::Path) -> Msg {
    match files::load(file) {
        Some(Value::Obj(raw)) => raw
            .iter()
            .map(|(imdb, genres)| {
                let genres = match genres {
                    Value::Arr(all) => strings(all),
                    _ => Vec::new(),
                };
                (imdb.to_owned(), genres.into())
            })
            .collect(),
        _ => Msg::new(),
    }
}

/// The catalogue pages a draw looks at: other ones each time, or the room would always see the same films.
pub fn pages(genres: &[String], mode: Mode, rng: &mut dyn RngCore) -> Vec<String> {
    let mut page = |catalog: &str, genre: Option<&str>, from: u32, to: u32| {
        let genre = genre.map_or(String::new(), |g| format!("genre={}&", escape_url(g)));
        let skip = draw::within(rng, from..=to) * 50;
        format!("/catalog/movie/{catalog}/{genre}skip={skip}.json")
    };
    let year = |year: u32, more: &str| format!("/catalog/movie/year/genre={year}{more}.json");
    match mode {
        Mode::Horror => vec![
            page("top", Some("Horror"), 0, 3),
            page("top", Some("Horror"), 0, 3),
            page("imdbRating", Some("Horror"), 0, 3),
            page("imdbRating", Some("Horror"), 1, 4),
        ],
        Mode::Nineties => draw::shuffle(rng, 1990..2000)
            .into_iter()
            .take(4)
            .map(|y| year(y, ""))
            .collect(),
        // Well rated, but far down the list: less known than the great classics.
        Mode::Gem => {
            let genres: Vec<Option<&str>> = if genres.is_empty() {
                vec![None, None]
            } else {
                genres.iter().map(|g| Some(g.as_str())).collect()
            };
            genres
                .into_iter()
                .flat_map(|g| [g, g])
                .map(|g| page("imdbRating", g, 2, 6))
                .collect()
        }
        // The popular films are all rated 6 or more. The bad ones are in the catalogue by year, whose second pages
        // are often slow.
        Mode::Nanar => draw::shuffle(rng, 1985..2025)
            .into_iter()
            .take(8)
            .enumerate()
            .map(|(i, y)| year(y, if i % 3 == 2 { "&skip=50" } else { "" }))
            .collect(),
        Mode::Classic | Mode::Short if genres.is_empty() => vec![
            page("top", None, 0, 3),
            page("top", None, 0, 3),
            page("imdbRating", None, 0, 3),
        ],
        Mode::Classic | Mode::Short => {
            let mut pages = Vec::new();
            for g in genres {
                pages.push(page("top", Some(g), 0, 3));
                pages.push(page("imdbRating", Some(g), 0, 3));
            }
            pages
        }
    }
}

/// Reads an entry of the catalogue. None without a usable identifier.
pub fn to_film(meta: &Msg) -> Result<Option<Film>, BadRuntime> {
    static ID: LazyLock<Regex> = LazyLock::new(|| dotnet_regex(r"^tt\d+$"));
    static DIGITS: LazyLock<Regex> = LazyLock::new(|| dotnet_regex(r"\d+"));
    let Some(id) = meta.str("id").filter(|id| ID.is_match(id)) else {
        return Ok(None);
    };
    let minutes = match DIGITS.find(meta.str("runtime").unwrap_or("")) {
        Some(digits) => digits.as_str().parse().map_err(|_| BadRuntime)?,
        None => 0,
    };
    let year = meta.get("year").or_else(|| meta.get("releaseInfo"));
    let trailer = meta
        .arr("trailerStreams")
        .unwrap_or(&[])
        .iter()
        .filter_map(|t| t.as_obj()?.str("ytId"))
        .find(|yt| is_trailer(yt));
    Ok(Some(Film {
        id: id.to_owned(),
        name: Some(meta.str("name").unwrap_or(id).to_owned()),
        year: Some(cut_utf16(&year.map_or(String::new(), to_text), 4)),
        poster: meta.str("poster").map(str::to_owned),
        genres: genres_of(meta),
        rating: meta
            .get("imdbRating")
            .and_then(|r| parse_double(&to_text(r)))
            .unwrap_or(0.0),
        minutes,
        trailer: trailer.map(str::to_owned),
        score: 0.0,
    }))
}

fn genres_of(meta: &Msg) -> Vec<String> {
    let genres = meta.get("genres").or_else(|| meta.get("genre"));
    let mut genres = match genres {
        Some(Value::Arr(all)) => strings(all),
        _ => Vec::new(),
    };
    genres.truncate(6);
    genres
}

/// `OfType<string>()`
pub fn strings(list: &[Value]) -> Vec<String> {
    list.iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// `ToString()`
fn to_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Int(i) => i.to_string(),
        Value::Dec(d) => d.to_string(),
        Value::Double(d) => d.to_string(),
        Value::Str(s) => s.clone(),
        Value::Arr(_) | Value::Obj(_) => "System.Collections".to_owned(),
    }
}

/// `double.TryParse` with `NumberStyles.Float` and the invariant culture.
fn parse_double(text: &str) -> Option<f64> {
    let space = |c: char| matches!(c, '\t'..='\r' | ' ');
    let number = text.trim_end_matches('\0').trim_matches(space);
    if number
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
    {
        return number.parse().ok();
    }
    let word = text.trim();
    let (sign, word) = match word.strip_prefix('-') {
        Some(word) => (-1.0, word),
        None => (1.0, word.strip_prefix('+').unwrap_or(word)),
    };
    if word.eq_ignore_ascii_case("infinity") {
        Some(sign * f64::INFINITY)
    } else if word.eq_ignore_ascii_case("nan") {
        Some(f64::NAN)
    } else {
        None
    }
}
