//! Every function against the original's answers in `taste.tsv`: kind, input, output. Doubles that matter to the last
//! bit are written there as 16 hex digits.

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use wt_protocol::{Msg, Value, json, room};

use super::{FakeCatalogue, Known, golden};
use crate::catalog::{Catalog, pages, strings, to_film};
use crate::files::{ListFile, StatsFile};
use crate::history::{self, Watched};
use crate::taste::{self, Film, Mode, Profile, Shares};
use crate::turn::Options;
use crate::{draw, files};

/// Runs each case of a kind, and lists those that differ.
fn check(kind: &str, expected: usize, run: impl Fn(&Msg) -> Option<Value>) {
    let mut count = 0;
    let mut wrong = Vec::new();
    for line in golden("taste.tsv").lines() {
        let [of, input, output] = line.splitn(3, '\t').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        if of != kind {
            continue;
        }
        count += 1;
        let got = match run(&json::parse_msg(input).unwrap().unwrap()) {
            Some(value) => json::write(&value).unwrap(),
            None => "THROW".to_owned(),
        };
        if got != output {
            wrong.push(format!("{input}\n  original {output}\n  ours     {got}"));
        }
    }
    let shown = wrong.iter().take(20).cloned().collect::<Vec<_>>();
    assert!(
        wrong.is_empty(),
        "{kind}: {} of {count} differ\n{}",
        wrong.len(),
        shown.join("\n")
    );
    assert_eq!(count, expected, "cases of {kind}");
}

fn bits(d: f64) -> String {
    // The sign of "not a number" says nothing and is not the same on both sides.
    if d.is_nan() {
        "fff8000000000000".to_owned()
    } else {
        format!("{:016x}", d.to_bits())
    }
}

fn int(m: &Msg, key: &str) -> i32 {
    m.get(key).unwrap().to_i32().unwrap()
}

fn list(m: &Msg, key: &str) -> Vec<String> {
    strings(m.arr(key).unwrap())
}

fn objects<'a>(m: &'a Msg, key: &str) -> impl Iterator<Item = &'a Msg> {
    m.arr(key).unwrap().iter().map(|v| v.as_obj().unwrap())
}

fn texts(all: impl IntoIterator<Item = impl Into<String>>) -> Value {
    Value::Arr(all.into_iter().map(|t| Value::Str(t.into())).collect())
}

fn numbers(all: impl IntoIterator<Item = usize>) -> Value {
    Value::Arr(all.into_iter().map(|i| Value::Int(i as i64)).collect())
}

fn shares(genres: &Msg) -> Shares {
    genres
        .iter()
        .map(|(g, v)| (g.to_owned(), v.to_f64().unwrap()))
        .collect()
}

fn profile(m: &Msg) -> Profile {
    Profile {
        genres: shares(m.obj("genres").unwrap()),
        titles: int(m, "titles"),
    }
}

fn film(m: &Msg) -> Film {
    Film {
        id: m.str("id").unwrap().to_owned(),
        genres: list(m, "genres"),
        rating: m.get("rating").unwrap().to_f64().unwrap(),
        minutes: int(m, "minutes"),
        year: m.str("year").map(str::to_owned),
        ..Film::default()
    }
}

fn title(imdb: &str, kind: &str) -> Watched {
    Watched {
        imdb: imdb.to_owned(),
        kind: kind.to_owned(),
        title: String::new(),
        year: String::new(),
        poster: None,
        date: date(2000, 1, 1),
        episodes: 0,
        last_episode: None,
    }
}

#[test]
fn the_script_that_reads_the_library() {
    check("script", 1, |_| Some(history::SCRIPT.into()));
}

#[test]
fn history() {
    // In no case, so it stands out.
    let today = date(2031, 5, 5);
    let zone = TimeZone::get("Europe/Madrid").unwrap();
    check("history", 265, |i| {
        let history = history::parse(i.get("page").unwrap(), today, &zone).ok()?;
        let shown = history.into_iter().map(|w| {
            Value::from(
                Msg::new()
                    .with("id", w.imdb)
                    .with("type", w.kind)
                    .with("title", w.title)
                    .with("year", w.year)
                    .with("poster", w.poster)
                    .with(
                        "date",
                        if w.date == today {
                            "today".to_owned()
                        } else {
                            w.date.to_string()
                        },
                    )
                    .with("episodes", w.episodes)
                    .with("last", w.last_episode),
            )
        });
        Some(Value::Arr(shown.collect()))
    });
}

#[test]
fn tastes_from_a_history() {
    check("build", 120, |i| {
        let day = |m: &Msg, key| m.str(key).unwrap().parse::<Date>().unwrap();
        let history: Vec<Watched> = objects(i, "history")
            .map(|h| Watched {
                date: day(h, "date"),
                episodes: int(h, "episodes"),
                ..title(h.str("id").unwrap(), h.str("type").unwrap())
            })
            .collect();
        let genres = i.obj("genres").unwrap();
        let genres: HashMap<String, Vec<String>> = genres
            .iter()
            .map(|(id, _)| (id.to_owned(), list(genres, id)))
            .collect();
        let taste = taste::build(&history, &genres, day(i, "today"));
        let shares: Msg = taste
            .genres
            .into_iter()
            .map(|(g, v)| (g, v.into()))
            .collect();
        Some(
            Msg::new()
                .with(
                    "recent",
                    texts(taste::recent(&history).iter().map(|w| w.imdb.as_str())),
                )
                .with("genres", shares)
                .with("titles", taste.titles)
                .into(),
        )
    });
}

#[test]
fn tastes_of_a_room() {
    check("merge", 200, |i| {
        let people: Vec<Profile> = objects(i, "profiles").map(profile).collect();
        let (combined, avoided) = taste::merge(&people);
        let shown: Msg = combined
            .iter()
            .map(|(g, v)| (g.clone(), bits(*v).into()))
            .collect();
        Some(
            Msg::new()
                .with("combined", shown)
                .with("avoided", texts(avoided))
                .with("top", texts(taste::top_genres(&combined, 6)))
                .into(),
        )
    });
}

#[test]
fn films_in_order() {
    check("rank", 150, |i| {
        let people: Vec<Profile> = objects(i, "profiles").map(profile).collect();
        let (combined, avoided) = taste::merge(&people);
        let pool = objects(i, "pool").map(film).collect();
        let seen: HashSet<String> = list(i, "seen").into_iter().collect();
        let ranked = taste::rank(pool, &combined, &avoided, &seen, Mode::read(i.str("mode")));
        let shown = ranked.into_iter().map(|f| texts([f.id, bits(f.score)]));
        Some(Value::Arr(shown.collect()))
    });
}

#[test]
fn films_a_mode_accepts() {
    check("accepts", 1584, |i| {
        Some(
            Mode::read(i.str("mode"))
                .accepts(&film(i.obj("film").unwrap()))
                .into(),
        )
    });
}

#[test]
fn compatibility_of_two() {
    check("compat", 200, |i| {
        let of = |key| profile(i.obj(key).unwrap());
        Some(taste::compatibility(&of("a"), &of("b")).into())
    });
}

#[test]
fn best_fit() {
    check("fit", 150, |i| {
        let people: Vec<(String, Profile)> = i
            .obj("people")
            .unwrap()
            .iter()
            .map(|(name, p)| (name.to_owned(), profile(p.as_obj().unwrap())))
            .collect();
        Some(taste::best_fit(&people, &list(i, "genres")).into())
    });
}

fn scores(i: &Msg) -> Vec<f64> {
    let scores = i.arr("scores").unwrap();
    scores.iter().map(|s| s.to_f64().unwrap()).collect()
}

fn seeded(i: &Msg) -> Known {
    Known(int(i, "seed") as u64)
}

#[test]
fn draws() {
    check("pick", 200, |i| {
        Some((draw::winner(&mut seeded(i), &scores(i)) as i32).into())
    });
    check("eliminate", 200, |i| {
        Some(numbers(draw::eliminations(&mut seeded(i), &scores(i))))
    });
    check("sample", 220, |i| {
        let scores = scores(i);
        let ids: Vec<String> = (0..scores.len()).map(|n| format!("tt{n:07}")).collect();
        let films: Vec<(&str, f64)> = ids.iter().map(String::as_str).zip(scores).collect();
        let recent = list(i, "recent").into_iter().collect();
        let reel = draw::reel(&mut seeded(i), &films, int(i, "size") as usize, &recent);
        Some(texts(reel.into_iter().map(|n| ids[n].as_str())))
    });
}

#[test]
fn catalogue_pages() {
    check("urls", 124, |i| {
        let mode = Mode::read(i.str("mode"));
        Some(texts(pages(&list(i, "genres"), mode, &mut seeded(i))))
    });
}

#[test]
fn catalogue_entries() {
    check("film", 137, |i| {
        let film = to_film(i).ok()?;
        Some(film.map_or(Value::Null, |f| {
            Msg::new()
                .with("id", f.id)
                .with("name", f.name)
                .with("year", f.year)
                .with("poster", f.poster)
                .with("genres", texts(f.genres))
                .with("rating", bits(f.rating))
                .with("minutes", f.minutes)
                .with("trailer", f.trailer)
                .into()
        }))
    });
}

#[test]
fn options() {
    check("options", 181, |i| {
        let o = Options::read(i);
        Some(
            Msg::new()
                .with("mode", o.mode.name())
                .with("battle", o.battle)
                .with("mystery", o.mystery)
                .with("source", o.source.name())
                .with("genres", texts(o.genres))
                .into(),
        )
    });
}

#[test]
fn statistics_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roulette.json");
    let read = || std::fs::read_to_string(&path).unwrap();
    check("stats", 23, |i| {
        std::fs::write(&path, i.str("file").unwrap()).unwrap();
        let file = StatsFile::new(path.clone());
        let s = file.load();
        let then = file.picked("tt7", Some("É \"x\"")).picks;
        let picked = read();
        file.feedback(false);
        Some(
            Msg::new()
                .with("picks", s.picks)
                .with("good", s.good)
                .with("bad", s.bad)
                .with("last", s.last)
                .with("name", s.last_name)
                .with("asked", s.asked)
                .with("then", then)
                .with("picked", picked)
                .with("rated", read())
                .into(),
        )
    });
}

#[test]
fn list_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roulette-list.json");
    check("list", 27, |i| {
        std::fs::write(&path, i.str("file").unwrap()).unwrap();
        let file = ListFile::new(path.clone());
        let list = room::roulette_list(&file.load(), 50, None);
        file.change(|_| true);
        Some(
            Msg::new()
                .with("films", list.get("films").unwrap().clone())
                .with("written", std::fs::read_to_string(&path).unwrap())
                .into(),
        )
    });
}

/// Somebody copied the original's folder with hard links.
#[test]
fn a_file_with_a_second_name_stays_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let [theirs, ours] = ["theirs.json", "roulette-list.json"].map(|name| dir.path().join(name));
    std::fs::write(&theirs, "[]").unwrap();
    std::fs::hard_link(&theirs, &ours).unwrap();
    for text in ["[1]", "[2]"] {
        files::save(&ours, json::parse(text).unwrap());
        assert_eq!(std::fs::read_to_string(&ours).unwrap(), text);
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "[]");
    }
}

/// The order of `genres.json` is that in which the answers came, so it is not compared.
#[tokio::test(start_paused = true)]
async fn genres_file() {
    let catalogue = FakeCatalogue::start().await;
    let sorted = |text: &str| -> BTreeMap<String, String> {
        let known = json::parse_msg(text).unwrap().unwrap();
        let written = |v| json::write(v).unwrap();
        known
            .iter()
            .map(|(k, v)| (k.to_owned(), written(v)))
            .collect()
    };
    let mut count = 0;
    for line in golden("taste.tsv").lines() {
        let Some(case) = line.strip_prefix("genres\t") else {
            continue;
        };
        let (input, output) = case.split_once('\t').unwrap();
        let input = json::parse_msg(input).unwrap().unwrap();
        let output = json::parse_msg(output).unwrap().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("genres.json");
        std::fs::write(&path, input.str("file").unwrap()).unwrap();
        let mut titles: Vec<Watched> = (1..=5)
            .map(|n| title(&format!("tt000000{n}"), "movie"))
            .collect();
        titles.push(title("tt0000404", "movie"));
        let known = Catalog::new(&catalogue.url, path.clone())
            .genres_for(&titles)
            .await;
        let known: Msg = known.into_iter().map(|(id, g)| (id, texts(g))).collect();
        assert_eq!(
            sorted(&json::write_msg(&known).unwrap()),
            sorted(&json::write_msg(output.obj("known").unwrap()).unwrap()),
            "{input:?}"
        );
        assert_eq!(
            sorted(&std::fs::read_to_string(&path).unwrap()),
            sorted(output.str("written").unwrap()),
            "{input:?}"
        );
        count += 1;
    }
    assert_eq!(count, 7);
    assert!(files::load(std::path::Path::new("/nowhere/genres.json")).is_none());
}
