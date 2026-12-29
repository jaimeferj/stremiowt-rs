//! `roulette.json` and `roulette-list.json`, in the original's format, so that its files can be taken over.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use wt_protocol::room::ListFilm;
use wt_protocol::{Msg, Value, json};

use crate::catalog::{is_film_id, strings};

pub const LIST_MAX: usize = 50;

/// None when the file is missing or is not JSON.
pub fn load(file: &Path) -> Option<Value> {
    let bytes = fs::read(file).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    json::parse(text.strip_prefix('\u{feff}').unwrap_or(&text)).ok()
}

/// A failure is logged and otherwise ignored, as in the original: the evening goes on.
pub fn save(file: &Path, value: impl Into<Value>) {
    let written = json::write(&value.into())
        .map_err(|e| e.to_string())
        .and_then(|text| {
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            replace(file, &text).map_err(|e| e.to_string())
        });
    if let Err(e) = written {
        tracing::warn!("cannot save {}: {e}", file.display());
    }
}

/// Written beside the old one and then put in its place. The old one can have a second name, in the original's folder, where
/// nothing is ours to write.
fn replace(file: &Path, text: &str) -> io::Result<()> {
    let part = file.with_extension("part");
    match fs::remove_file(&part) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => File::create_new(&part)?.write_all(text.as_bytes())?,
    }
    fs::rename(part, file)
}

/// How often the wheel chose on this machine, and whether it was right.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub picks: i32,
    pub good: i32,
    pub bad: i32,
    /// The last film the wheel chose.
    pub last: Option<String>,
    pub last_name: Option<String>,
    /// Its viewer already said whether it was a good choice.
    pub asked: bool,
}

pub struct StatsFile {
    path: PathBuf,
    gate: Mutex<()>,
}

impl StatsFile {
    pub fn new(path: PathBuf) -> StatsFile {
        StatsFile {
            path,
            gate: Mutex::new(()),
        }
    }

    pub fn load(&self) -> Stats {
        let _gate = lock(&self.gate);
        self.read()
    }

    fn read(&self) -> Stats {
        load(&self.path)
            .and_then(|v| read_stats(v.as_obj()?))
            .unwrap_or_default()
    }

    fn change(&self, change: impl FnOnce(&mut Stats)) -> Stats {
        let _gate = lock(&self.gate);
        let mut stats = self.read();
        change(&mut stats);
        save(
            &self.path,
            Msg::new()
                .with("Picks", stats.picks)
                .with("Good", stats.good)
                .with("Bad", stats.bad)
                .with("Last", stats.last.as_deref())
                .with("LastName", stats.last_name.as_deref())
                .with("Asked", stats.asked),
        );
        stats
    }

    /// The film opens. Opening the same one again does not count.
    pub fn picked(&self, id: &str, name: Option<&str>) -> Stats {
        self.change(|s| {
            if s.last.as_deref() != Some(id) {
                s.picks = s.picks.wrapping_add(1);
            }
            s.last = Some(id.to_owned());
            s.last_name = name.map(str::to_owned);
            s.asked = false;
        })
    }

    pub fn feedback(&self, good: bool) {
        self.change(|s| {
            if !s.asked {
                let count = if good { &mut s.good } else { &mut s.bad };
                *count = count.wrapping_add(1);
                s.asked = true;
            }
        });
    }
}

/// The films the room chose itself, kept by the host from one evening to the next.
pub struct ListFile {
    path: PathBuf,
    gate: Mutex<()>,
}

impl ListFile {
    pub fn new(path: PathBuf) -> ListFile {
        ListFile {
            path,
            gate: Mutex::new(()),
        }
    }

    pub fn load(&self) -> Vec<ListFilm> {
        let _gate = lock(&self.gate);
        self.read()
    }

    fn read(&self) -> Vec<ListFilm> {
        let mut list: Vec<ListFilm> = Vec::new();
        let films = match load(&self.path) {
            Some(Value::Arr(films)) => read_films(&films).unwrap_or_default(),
            _ => Vec::new(),
        };
        for film in films {
            if list.len() < LIST_MAX
                && is_film_id(&film.id)
                && !list.iter().any(|f| f.id == film.id)
            {
                list.push(film);
            }
        }
        list
    }

    /// Returns the list as `change` left it. It is saved when `change` says so.
    pub fn change(&self, change: impl FnOnce(&mut Vec<ListFilm>) -> bool) -> Vec<ListFilm> {
        let _gate = lock(&self.gate);
        let mut list = self.read();
        if change(&mut list) {
            let films: Vec<Msg> = list.iter().map(write_film).collect();
            save(&self.path, films);
        }
        list
    }
}

fn lock(gate: &Mutex<()>) -> MutexGuard<'_, ()> {
    gate.lock().unwrap_or_else(PoisonError::into_inner)
}

// One field of the wrong type and the original's reader gives up on the whole file, hence all the options below.

fn read_stats(m: &Msg) -> Option<Stats> {
    Some(Stats {
        picks: whole(m, "Picks")?,
        good: whole(m, "Good")?,
        bad: whole(m, "Bad")?,
        last: text(m, "Last")?,
        last_name: text(m, "LastName")?,
        asked: match m.get("Asked") {
            None => false,
            Some(Value::Bool(asked)) => *asked,
            Some(_) => return None,
        },
    })
}

fn read_films(films: &[Value]) -> Option<Vec<ListFilm>> {
    let films = films.iter().filter(|f| !f.is_null());
    films.map(|f| read_film(f.as_obj()?)).collect()
}

fn read_film(m: &Msg) -> Option<ListFilm> {
    Some(ListFilm {
        // Without one it is dropped later on.
        id: text(m, "Id")?.unwrap_or_default(),
        name: text(m, "Name")?,
        year: text(m, "Year")?,
        poster: text(m, "Poster")?,
        genres: match m.get("Genres") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Arr(all)) if all.iter().all(|g| g.is_null() || g.as_str().is_some()) => {
                strings(all)
            }
            Some(_) => return None,
        },
        rating: match m.get("Rating") {
            None => 0.0,
            Some(Value::Int(i)) => *i as f64,
            Some(Value::Dec(d)) => d.to_f64(),
            Some(_) => return None,
        },
        minutes: whole(m, "Minutes")?,
        trailer: text(m, "Trailer")?,
        by: text(m, "By")?,
    })
}

fn write_film(f: &ListFilm) -> Msg {
    Msg::new()
        .with("Id", f.id.as_str())
        .with("Name", f.name.as_deref())
        .with("Year", f.year.as_deref())
        .with("Poster", f.poster.as_deref())
        .with("Genres", f.genres.as_slice())
        .with("Rating", f.rating)
        .with("Minutes", f.minutes)
        .with("Trailer", f.trailer.as_deref())
        .with("By", f.by.as_deref())
}

fn whole(m: &Msg, key: &str) -> Option<i32> {
    match m.get(key) {
        None => Some(0),
        Some(Value::Int(i)) => i32::try_from(*i).ok(),
        Some(_) => None,
    }
}

fn text(m: &Msg, key: &str) -> Option<Option<String>> {
    match m.get(key) {
        None | Some(Value::Null) => Some(None),
        Some(Value::Str(s)) => Some(Some(s.clone())),
        Some(_) => None,
    }
}
