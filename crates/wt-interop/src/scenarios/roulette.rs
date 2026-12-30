//! The roulette: a film drawn for the room, a vote, a veto, and the film opening for everyone.

use std::collections::BTreeSet;
use std::time::Duration;

use wt_protocol::{Msg, Value};

use super::list::{FILE as LIST, kept, listed, on_the_list};
use super::{FILM, scenarios, watch};
use crate::log::Outcome;
use crate::mocks::Film;
use crate::person::{Person, Side, Who};
use crate::text::{js, plain};

/// The host's click on "Lancer la roulette".
pub fn launch(source: &str, mode: &str) -> Msg {
    Msg::typed("roulette")
        .with("mode", mode)
        .with("battle", false)
        .with("mystery", false)
        .with("source", source)
        .with("genres", Vec::<Value>::new())
}

pub fn vote(yes: bool) -> Msg {
    Msg::typed("roulette-vote").with("yes", yes)
}

fn numbers(msg: &Msg, field: &str) -> Vec<usize> {
    let all = msg.arr(field).unwrap_or_default();
    all.iter().filter_map(number).collect()
}

fn number(value: &Value) -> Option<usize> {
    match value {
        Value::Int(i) => usize::try_from(*i).ok(),
        _ => None,
    }
}

fn items(spin: &Msg) -> Vec<&Msg> {
    let all = spin.arr("items").unwrap_or_default();
    all.iter()
        .filter_map(|item| match item {
            Value::Obj(film) => Some(film),
            _ => None,
        })
        .collect()
}

fn ids(spin: &Msg) -> Vec<&str> {
    items(spin).iter().filter_map(|f| f.str("id")).collect()
}

fn winner(spin: &Msg) -> Outcome<&str> {
    let at = spin.get("winner").and_then(number);
    let id = at.and_then(|at| ids(spin).get(at).copied());
    id.ok_or_else(|| format!("no winner in {}", js(&spin.clone().into())))
}

fn check(what: &str, right: bool, spin: &Msg) -> Outcome {
    if right {
        return Ok(());
    }
    Err(format!("{what}: {}", js(&spin.clone().into())))
}

/// The host posts a draw, and every page gets the same with its own share of it.
pub async fn drawn(host: &Person, guests: &[&Person], round: u32) -> Outcome<Msg> {
    // Eight seconds for the tastes and five for the films seen, at worst.
    let patience = Duration::from_secs(16);
    let pattern = format!(r#"{{"type":"roulette-spin","round":{round},…"#);
    let spin = host.tap.posts().gets_within(patience, &pattern).await?;
    let text = js(&spin.clone().into());
    let start = text.strip_suffix('}').unwrap_or_default();
    host.sees(&format!(
        r#"{start},"host":true,"vetoLeft":*,"stats":{{"picks":*,"good":*,"rated":*}}}}"#
    ))
    .await?;
    let from = &host.name;
    for guest in guests {
        guest
            .sees(&format!(
                r#"{start},"from":"{from}","host":false,"vetoLeft":*,"stats":{{"picks":*,"good":*,"rated":*}}}}"#
            ))
            .await?;
    }
    sound(&spin)?;
    Ok(spin)
}

/// The wheels stop where the draw says, and only one finalist is left.
fn sound(spin: &Msg) -> Outcome {
    let films = items(spin).len();
    let battle = spin.flag("battle");
    let picks = numbers(spin, "picks");
    let finalists = if battle { films.min(3) } else { 1 };
    let different: BTreeSet<_> = picks.iter().collect();
    check("picks", picks.len() == finalists, spin)?;
    check(
        "different picks",
        different.len() == finalists && picks.iter().all(|p| *p < films),
        spin,
    )?;
    let out = numbers(spin, "eliminated");
    let left: Vec<usize> = (0..finalists).filter(|i| !out.contains(i)).collect();
    check(
        "eliminated",
        out.len() == finalists - 1 && left.len() == 1,
        spin,
    )?;
    check(
        "winner",
        spin.get("winner").and_then(number) == Some(picks[left[0]]),
        spin,
    )?;
    let reels = spin.arr("reels").unwrap_or_default();
    check("one reel for each pick", reels.len() == finalists, spin)?;
    for (reel, pick) in reels.iter().zip(&picks) {
        let Value::Arr(reel) = reel else {
            return check("a reel", false, spin);
        };
        let reel: Vec<usize> = reel.iter().filter_map(number).collect();
        let long = if films == 1 { 1 } else { 12 };
        check("a reel's length", reel.len() == long, spin)?;
        check(
            "a reel has its pick once",
            reel.iter().filter(|at| *at == pick).count() == 1,
            spin,
        )?;
        let different: BTreeSet<_> = reel.iter().collect();
        check(
            "a reel shows as many films as it can",
            different.len() == films.min(12) && reel.iter().all(|at| *at < films),
            spin,
        )?;
    }
    Ok(())
}

/// Whether someone may still veto, as their page was told with the last draw.
fn veto_left(person: &Person) -> Outcome<bool> {
    let all = person.page.heard().all(r#"{"type":"roulette-spin",…"#);
    let last = all.last().ok_or("no draw")?;
    Ok(last.contains(r#""vetoLeft":true"#))
}

pub async fn vote_opens(host: &Person, guests: &[&Person], round: u32) -> Outcome {
    let open = format!(r#"{{"type":"roulette-vote-open","round":{round},"seconds":12"#);
    everywhere(host, guests, &open).await
}

pub async fn votes(
    host: &Person,
    guests: &[&Person],
    round: u32,
    (yes, no): (u32, u32),
    result: &str,
) -> Outcome {
    let tally = format!(
        r#"{{"type":"roulette-votes","round":{round},"yes":{yes},"no":{no},"result":{result}"#
    );
    everywhere(host, guests, &tally).await
}

/// The host posts it and their page gets the same; the guests' get it with who said it. `start` lacks its last brace.
async fn everywhere(host: &Person, guests: &[&Person], start: &str) -> Outcome {
    let patience = Duration::from_secs(16);
    let from = &host.name;
    let whole = format!("{start}}}");
    host.tap.posts().gets_within(patience, &whole).await?;
    host.sees(&whole).await?;
    for guest in guests {
        guest.sees(&format!(r#"{start},"from":"{from}"}}"#)).await?;
    }
    Ok(())
}

/// The film opens on everyone's page.
pub async fn opens(host: &Person, guests: &[&Person], id: &str, name: &str, picks: u32) -> Outcome {
    host.posts(&format!(
        r#"{{"type":"roulette-open","id":"{id}","name":{name}}}"#
    ))
    .await?;
    let place = format!("#/detail/movie/{id}/{id}");
    for person in std::iter::once(&host).chain(guests) {
        person
            .sees(&format!(
                r#"{{"type":"roulette-open","id":"{id}","picks":{picks}}}"#
            ))
            .await?;
        person
            .page
            .is("on the film's page", |s| s.location() == place)
            .await?;
    }
    Ok(())
}

/// What someone's own roulette statistics are, on their disk, once they are written.
async fn statistics(person: &Person, expected: &str) -> Outcome {
    let mut kept = String::new();
    for _ in 0..100 {
        kept = plain(&person.file("roulette.json"));
        if kept == expected {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(format!("{}'s statistics are {kept}", person.name))
}

/// What a Stremio says its user watched, long ago: the latest first.
fn watched(films: &[&Film]) -> String {
    let mut all = Vec::new();
    for (i, film) in films.iter().enumerate() {
        all.push(js(&Msg::new()
            .with("id", film.id.as_str())
            .with("type", "movie")
            .with("name", film.name.as_str())
            .with("year", film.year.to_string())
            .with("poster", film.poster())
            .with("last", format!("2020-01-{:02}T20:00:00.000Z", 28 - i))
            .with("watched", "")
            .with("video", film.id.as_str())
            .into()));
    }
    format!("[{}]", all.join(","))
}

fn films(from: u32, n: u32, genres: &[&'static str]) -> Vec<Film> {
    (from..from + n)
        .map(|i| Film::new(&format!("tt{i:07}"), &format!("Film {i}"), 2000, genres))
        .collect()
}

fn quoted(ids: &[&str]) -> String {
    js(&Value::from(ids.to_vec()))
}

scenarios! {
    /// A film from the shared list, the only one, so the draw is known: from the wheel to the vote, the film, and what they thought of it.
    async fn roulette_from_our_list(room) {
        let mut film = Film::new("tt0111161", "Les Évadés", 1994, &["Drama", "Crime"]);
        film.trailer = Some("PLl99DlL6b4");
        room.mocks.films([film.clone()]);
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        room.step("Bea puts a film on the list");
        bea.page.send(Msg::typed("roulette-list-add").with("id", "tt0111161"));
        listed(&ana, &[&bea], &[on_the_list(&film, "Bea")], None).await?;

        // A list has no theme: "horror" does not hold.
        let wheel = launch("list", "horror");
        // A guest can only between two of our programs.
        let guest_can = ana.side != Side::Cs && bea.side != Side::Cs;
        let (by, on_anas_page, on_beas_page) = if guest_can { ("Bea", "Bea", "toi") } else { ("Ana", "toi", "Ana") };
        if guest_can {
            room.step("Bea launches the wheel");
            bea.page.send(wheel);
            bea.posts(r#"{"type":"rs-roulette-start","mode":"horror","battle":false,"mystery":false,"source":"list","genres":[]}"#).await?;
        } else {
            room.step("Bea cannot launch the wheel, Ana does");
            bea.page.send(launch("list", "classic"));
            room.wait(500).await;
            bea.tap.posts().never(r#"{"type":"rs-roulette-start",…"#)?;
            ana.page.send(wheel);
        }
        ana.posts(&format!(r#"{{"type":"roulette-ask","round":1,"by":"{by}"}}"#)).await?;
        ana.sees(&format!(r#"{{"type":"roulette-wait","by":"{on_anas_page}"}}"#)).await?;
        bea.sees(&format!(r#"{{"type":"roulette-wait","by":"{on_beas_page}"}}"#)).await?;
        bea.posts(r#"{"type":"roulette-taste","round":1,"genres":{},"titles":0}"#).await?;
        ana.posts(&format!(
            r#"{{"type":"roulette-spin","round":1,"by":"{by}","mode":"classic","battle":false,"mystery":false,"reels":[[0]],"picks":[0],"eliminated":[],"winner":0,"common":[],"source":"list","compat":[],"fits":null,"vetoUsed":[],"items":[{{"id":"tt0111161","name":"Les Évadés","year":"1994","poster":"{}","genres":["Drama","Crime"],"rating":7.5,"trailer":"PLl99DlL6b4"}}]}}"#,
            film.poster()
        )).await?;
        ana.sees(r#"{"type":"roulette-spin","round":1,…"#).await?;
        bea.sees(r#"{"type":"roulette-spin","round":1,…"#).await?;
        let fresh = r#""vetoLeft":true,"stats":{"picks":0,"good":0,"rated":0}}"#;
        for person in [&ana, &bea] {
            let all = person.page.heard().all(r#"{"type":"roulette-spin",…"#);
            if !all.iter().all(|spin| spin.ends_with(fresh)) {
                return Err(format!("{}'s page got {all:?}", person.name));
            }
        }
        vote_opens(&ana, &[&bea], 1).await?;
        bea.tap.posts().never(r#"{"type":"roulette",…"#)?;
        ana.page.heard().never(r#"{"type":"roulette-list",…"#)?;

        room.step("they react");
        ana.page.send(Msg::typed("roulette-react").with("e", "🔥"));
        ana.posts(r#"{"type":"roulette-react","e":"🔥"}"#).await?;
        bea.sees(r#"{"type":"roulette-react","e":"🔥","from":"Ana"}"#).await?;
        bea.page.send(Msg::typed("roulette-react").with("e", "🧨"));
        bea.page.send(Msg::typed("roulette-react").with("e", "🍿"));
        ana.sees(r#"{"type":"roulette-react","e":"🍿","from":"Bea"}"#).await?;
        ana.page.heard().never(r#"{"type":"roulette-react","e":"🧨",…"#)?;
        // Each page draws its own reaction by itself.
        bea.page.heard().never(r#"{"type":"roulette-react","e":"🍿",…"#)?;

        room.step("Bea looks at the trailer");
        bea.page.send(Msg::typed("roulette-trailer").with("yt", "PLl99DlL6b4&x"));
        bea.page.send(Msg::typed("roulette-trailer").with("yt", Value::Null));
        bea.page.send(Msg::typed("roulette-trailer").with("yt", "PLl99DlL6b4"));
        room.wait(1000).await;
        if bea.opened() != ["https://www.youtube.com/watch?v=PLl99DlL6b4"] {
            return Err(format!("Bea's program opened {:?}", bea.opened()));
        }

        room.step("they vote");
        ana.page.send(vote(true));
        votes(&ana, &[&bea], 1, (1, 0), "null").await?;
        bea.page.send(vote(true));
        bea.posts(r#"{"type":"roulette-vote","round":1,"yes":true}"#).await?;
        votes(&ana, &[&bea], 1, (2, 0), "null").await?;
        votes(&ana, &[&bea], 1, (2, 0), r#""yes""#).await?;
        opens(&ana, &[&bea], "tt0111161", r#""Les Évadés""#, 1).await?;
        // It leaves the list.
        listed(&ana, &[&bea], &[], None).await?;
        let drawn = r#"{"Picks":1,"Good":0,"Bad":0,"Last":"tt0111161","LastName":"Les Évadés","Asked":false}"#;
        statistics(&ana, drawn).await?;
        statistics(&bea, drawn).await?;

        watch(&room, &[&ana, &bea], FILM).await?;
        room.step("they watch it to the end");
        ana.page.seek(6_200_000.0);
        for person in [&ana, &bea] {
            person.shows(r#"{"ev":"film","imdb":"tt0111161"}"#).await?;
            person.sees(r#"{"type":"roulette-feedback-ask","name":"Les Évadés"}"#).await?;
        }
        ana.page.send(Msg::typed("roulette-feedback").with("good", true));
        ana.page.send(Msg::typed("roulette-feedback").with("good", false));
        bea.page.send(Msg::typed("roulette-feedback").with("good", false));
        room.wait(500).await;
        statistics(&ana, r#"{"Picks":1,"Good":1,"Bad":0,"Last":"tt0111161","LastName":"Les Évadés","Asked":true}"#).await?;
        statistics(&bea, r#"{"Picks":1,"Good":0,"Bad":1,"Last":"tt0111161","LastName":"Les Évadés","Asked":true}"#).await
    }

    /// A film refused by vote or veto does not come back while others are left, and each person has one veto.
    async fn roulette_refused_and_vetoed(room) {
        let two = films(1, 2, &["Drama"]);
        let list = kept(&two, "Ana");
        let [ana, bea] = room.gather([Who::new("Ana").file(LIST, list), Who::new("Bea")]).await?;
        room.step("the first draw");
        ana.page.send(launch("list", "classic"));
        let spin = drawn(&ana, &[&bea], 1).await?;
        check("both films", ids(&spin).len() == 2, &spin)?;
        let refused = winner(&spin)?.to_owned();
        vote_opens(&ana, &[&bea], 1).await?;
        // Bea thinks again.
        bea.page.send(vote(true));
        votes(&ana, &[&bea], 1, (1, 0), "null").await?;
        bea.page.send(vote(false));
        votes(&ana, &[&bea], 1, (0, 1), "null").await?;
        ana.page.send(vote(false));
        votes(&ana, &[&bea], 1, (0, 2), "null").await?;
        votes(&ana, &[&bea], 1, (0, 2), r#""no""#).await?;
        room.wait(2000).await;
        ana.tap.posts().never(r#"{"type":"roulette-open",…"#)?;

        room.step("the second draw, which Bea vetoes");
        ana.page.send(launch("list", "classic"));
        let spin = drawn(&ana, &[&bea], 2).await?;
        check("only the other film", ids(&spin).len() == 1 && winner(&spin)? != refused, &spin)?;
        vote_opens(&ana, &[&bea], 2).await?;
        bea.page.send(Msg::typed("roulette-veto"));
        bea.posts(r#"{"type":"roulette-veto","round":2}"#).await?;
        everywhere(&ana, &[&bea], r#"{"type":"roulette-vetoed","by":"Bea""#).await?;
        // The vote is over.
        ana.page.send(vote(true));
        bea.page.send(vote(true));
        room.wait(1500).await;
        ana.tap.posts().never(r#"{"type":"roulette-votes",…"#)?;

        room.step("the third, when nothing else is left");
        ana.page.send(launch("list", "classic"));
        let spin = drawn(&ana, &[&bea], 3).await?;
        check("both films again", ids(&spin).len() == 2, &spin)?;
        check("Bea's veto is spent", js(&spin.clone().into()).contains(r#""vetoUsed":["Bea"]"#), &spin)?;
        check("whose veto is left", veto_left(&ana)? && !veto_left(&bea)?, &spin)?;
        vote_opens(&ana, &[&bea], 3).await?;
        bea.page.send(Msg::typed("roulette-veto"));
        bea.posts(r#"{"type":"roulette-veto","round":3}"#).await?;
        room.wait(500).await;
        ana.tap.posts().never(r#"{"type":"roulette-vetoed",…"#)?;
        ana.page.send(Msg::typed("roulette-veto"));
        ana.posts(r#"{"type":"roulette-vetoed","by":"Ana"}"#).await?;
        ana.sees(r#"{"type":"roulette-vetoed","by":"toi"}"#).await?;
        bea.sees(r#"{"type":"roulette-vetoed","by":"Ana","from":"Ana"}"#).await?;

        room.step("the fourth");
        ana.page.send(launch("list", "classic"));
        let spin = drawn(&ana, &[&bea], 4).await?;
        check("both vetoes are spent", js(&spin.clone().into()).contains(r#""vetoUsed":["Bea","Ana"]"#), &spin)?;
        check("whose veto is left", !veto_left(&ana)? && !veto_left(&bea)?, &spin)
    }

    /// A tie decides nothing, and neither does silence: the host then opens the film they want.
    async fn roulette_without_a_majority(room) {
        let one = films(1, 1, &["Drama"]);
        let list = kept(&one, "Ana");
        let [ana, bea] = room.gather([Who::new("Ana").file(LIST, list), Who::new("Bea")]).await?;
        room.step("one for and one against");
        ana.page.send(launch("list", "classic"));
        drawn(&ana, &[&bea], 1).await?;
        vote_opens(&ana, &[&bea], 1).await?;
        ana.page.send(vote(true));
        votes(&ana, &[&bea], 1, (1, 0), "null").await?;
        bea.page.send(vote(false));
        votes(&ana, &[&bea], 1, (1, 1), "null").await?;
        votes(&ana, &[&bea], 1, (1, 1), r#""none""#).await?;
        room.wait(2000).await;
        ana.tap.posts().never(r#"{"type":"roulette-open",…"#)?;

        room.step("Ana opens it anyway");
        bea.page.send(Msg::typed("roulette-go").with("id", "tt0000001"));
        ana.page.send(Msg::typed("roulette-go").with("id", "0000001"));
        ana.page.send(Msg::typed("roulette-go").with("id", "tt0000001"));
        opens(&ana, &[&bea], "tt0000001", r#""Film 1""#, 1).await?;
        listed(&ana, &[&bea], &[], None).await?;
        bea.tap.posts().never(r#"{"type":"roulette-*",…"#)?;

        room.step("Ana opens another, which the wheel did not choose");
        ana.page.send(Msg::typed("roulette-go").with("id", "tt0000009"));
        opens(&ana, &[&bea], "tt0000009", "null", 2).await?;
        room.wait(500).await;
        ana.tap.posts().never(r#"{"type":"roulette-list",…"#)?;

        room.step("nobody votes in time");
        room.mocks.films(one);
        ana.page.send(Msg::typed("roulette-list-add").with("id", "tt0000001"));
        ana.posts(r#"{"type":"roulette-list",…"#).await?;
        ana.page.send(launch("list", "classic"));
        drawn(&ana, &[&bea], 2).await?;
        vote_opens(&ana, &[&bea], 2).await?;
        let opened = tokio::time::Instant::now();
        // A vote for the draw before, from a program that is late.
        room.raw_poll("zed", "Zed").await?;
        room.raw_send("zed", r#"{"type":"roulette-vote","round":1,"yes":true}"#).await?;
        votes(&ana, &[&bea], 2, (0, 0), r#""none""#).await?;
        let took = opened.elapsed().as_secs_f64();
        if !(12.0..13.5).contains(&took) {
            return Err(format!("the vote lasted {took} s"));
        }
        // Too late.
        bea.page.send(vote(true));
        bea.posts(r#"{"type":"roulette-vote","round":2,"yes":true}"#).await?;
        room.wait(1500).await;
        ana.tap.posts().never(r#"{"type":"roulette-votes","round":2,"yes":1,…"#)
    }

    /// Nothing to draw: an empty list, then a catalogue without films.
    async fn roulette_with_nothing_to_draw(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        for (what, source, mode) in [
            ("an empty list", "list", "classic"),
            ("an empty catalogue", "taste", "classic"),
            ("an empty catalogue, with a theme", "taste", "horror"),
        ] {
            room.step(what);
            ana.page.send(launch(source, mode));
            everywhere(&ana, &[&bea], r#"{"type":"roulette-error""#).await?;
            // The wheel is free again a moment later.
            room.wait(200).await;
        }
        ana.tap.posts().never(r#"{"type":"roulette-spin",…"#)
    }

    /// A film drawn from what both like: genres only are told, then who has seen which, and what is left is one film.
    async fn roulette_from_tastes(room) {
        let mut crime = films(11, 3, &["Drama", "Crime"]);
        crime.extend(films(14, 3, &["Drama"]));
        let mut comedy = films(21, 3, &["Comedy"]);
        comedy.extend(films(24, 3, &["Comedy", "Drama"]));
        let unseen = films(31, 1, &["Drama"]);
        // Too short, badly rated, or of a genre nobody asked for: never proposed.
        let mut short = films(41, 1, &["Drama"]);
        short[0].minutes = 60;
        let mut bad = films(42, 1, &["Drama"]);
        bad[0].rating = "5.9";
        let other = films(43, 1, &["Western"]);
        for shelf in [&crime, &comedy, &unseen, &short, &bad, &other] {
            room.mocks.films(shelf.clone());
        }
        let [ana, bea] = room.gather([
            Who::new("Ana").history(watched(&crime.iter().collect::<Vec<_>>())),
            Who::new("Bea").history(watched(&comedy.iter().collect::<Vec<_>>())),
        ]).await?;
        room.step("Ana launches the wheel, twice");
        ana.page.send(launch("taste", "classic"));
        ana.page.send(launch("taste", "classic"));
        ana.posts(r#"{"type":"roulette-ask","round":1,"by":"Ana"}"#).await?;
        bea.posts(r#"{"type":"roulette-taste","round":1,"genres":{"Comedy":1,"Drama":0.5},"titles":6}"#).await?;
        // By how well they fit both, then by id.
        let asked = ["tt0000024", "tt0000025", "tt0000026", "tt0000031", "tt0000021", "tt0000022", "tt0000023"];
        ana.posts(&format!(r#"{{"type":"roulette-check","round":1,"ids":{}}}"#, quoted(&asked))).await?;
        let seen = ["tt0000024", "tt0000025", "tt0000026", "tt0000021", "tt0000022", "tt0000023"];
        bea.posts(&format!(r#"{{"type":"roulette-seen","round":1,"seen":{}}}"#, quoted(&seen))).await?;
        let spin = drawn(&ana, &[&bea], 1).await?;
        check(
            "the draw",
            js(&spin.clone().into()) == format!(
                r#"{{"type":"roulette-spin","round":1,"by":"Ana","mode":"classic","battle":false,"mystery":false,"reels":[[0]],"picks":[0],"eliminated":[],"winner":0,"common":["Drama","Comedy","Crime"],"source":"taste","compat":[{{"a":"Ana","b":"Bea","pct":40}}],"fits":"Ana","vetoUsed":[],"items":[{{"id":"tt0000031","name":"Film 31","year":"2000","poster":"{}","genres":["Drama"],"rating":7.5,"trailer":null}}]}}"#,
                unseen[0].poster()
            ),
            &spin,
        )?;
        room.wait(500).await;
        ana.tap.posts().never(r#"{"type":"roulette-ask","round":2,…"#)?;
        // The host's own tastes stay at home.
        ana.tap.posts().never(r#"{"type":"roulette-taste",…"#)
    }

    /// Someone who never answers holds the wheel for eight seconds, then five; and what they say is taken within limits.
    async fn roulette_without_an_answer(room) {
        let seen = films(1, 5, &["Drama", "Crime"]);
        let good = films(11, 2, &["Drama"]);
        // Whoever has seen much, and never this, is spared it.
        let horror = films(21, 1, &["Drama", "Horror"]);
        for shelf in [&seen, &good, &horror] {
            room.mocks.films(shelf.clone());
        }
        let [ana] = room.gather([Who::new("Ana").history(watched(&seen.iter().collect::<Vec<_>>()))]).await?;
        room.raw_poll("zed", "Zed").await?;
        room.wait(500).await;
        room.step("Zed says nothing");
        let asked = tokio::time::Instant::now();
        ana.page.send(launch("taste", "classic"));
        let spin = drawn(&ana, &[], 1).await?;
        let took = asked.elapsed().as_secs_f64();
        if !(8.0..10.5).contains(&took) {
            return Err(format!("the draw took {took} s"));
        }
        check("all three films", ids(&spin).len() == 3, &spin)?;
        check("nobody to compare with", js(&spin.clone().into()).contains(r#""compat":[],"fits":null"#), &spin)?;
        ana.tap.posts().never(r#"{"type":"roulette-check",…"#)?;

        room.step("Zed tells tastes out of bounds, and not what they saw");
        ana.page.send(launch("taste", "classic"));
        ana.posts(r#"{"type":"roulette-ask","round":2,"by":"Ana"}"#).await?;
        // For the draw before: not counted.
        room.raw_send("zed", r#"{"type":"roulette-taste","round":1,"genres":{"War":1},"titles":50}"#).await?;
        let far = format!("Drama{}", "a".repeat(26));
        room.raw_send("zed", &format!(
            r#"{{"type":"roulette-taste","round":2,"genres":{{"Drama":7,"Crime":-1,"{far}":1}},"titles":99999}}"#
        )).await?;
        ana.posts(r#"{"type":"roulette-check","round":2,"ids":["tt0000011","tt0000012"]}"#).await?;
        let asked = tokio::time::Instant::now();
        let spin = drawn(&ana, &[], 2).await?;
        let took = asked.elapsed().as_secs_f64();
        if !(4.5..7.0).contains(&took) {
            return Err(format!("the draw took {took} s"));
        }
        // Ana's tastes: Drama 1, Crime 1. Zed's: Drama 1, Crime 0.
        check("how alike they are", js(&spin.clone().into()).contains(r#""compat":[{"a":"Ana","b":"Zed","pct":71}],"fits":"Ana""#), &spin)
    }

    /// Battle royale, mystery, chosen genres and themes: every draw keeps its rules, whatever chance says.
    async fn roulette_options(room) {
        let mut horror = films(1, 5, &["Horror"]);
        horror[0].rating = "5.6";
        let mut western = films(11, 5, &["Western", "Drama"]);
        for film in &mut western[..2] {
            film.minutes = 95;
        }
        let mut comedy = films(21, 5, &["Comedy"]);
        comedy[0].rating = "8.9";
        comedy[1].minutes = 80;
        comedy[3].rating = "7.0";
        comedy[4].rating = "7.2";
        for shelf in [&mut horror, &mut western] {
            for film in shelf {
                if film.rating == "7.5" {
                    film.rating = "6.4";
                }
            }
        }
        // The original looks at four years of the nineties, and at eight from 1985 to 2024 for bad films.
        let mut nineties = films(1990, 10, &["War"]);
        let mut bad = films(1985, 40, &["War"]);
        for (film, year) in nineties.iter_mut().zip(1990..) {
            (film.year, film.rating) = (year, "6.1");
        }
        for (film, year) in bad.iter_mut().zip(1985..) {
            (film.id, film.year, film.rating) = (format!("tt9{year}"), year, "4.0");
        }
        for shelf in [&horror, &western, &comedy, &nineties, &bad] {
            room.mocks.films(shelf.clone());
        }
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;

        room.step("battle royale and mystery");
        ana.page.send(launch("taste", "classic").with("battle", true).with("mystery", true));
        let spin = drawn(&ana, &[&bea], 1).await?;
        check("both options", spin.flag("battle") && spin.flag("mystery"), &spin)?;
        check("twenty films", ids(&spin).len() == 20, &spin)?;
        check("no tastes", js(&spin.clone().into()).contains(r#""common":[],"source":"taste","compat":[],"fits":null"#), &spin)?;

        let chosen = |genres: &[&str]| launch("genres", "short").with("genres", genres.to_vec());
        type Case = (&'static str, Msg, &'static str, &'static [&'static str]);
        let cases: [Case; 6] = [
            (
                "genres and a theme",
                chosen(&["Horror", "Western", "Nope", "Horror"]),
                r#""mode":"short",*"common":["Horror","Western"],"source":"genres""#,
                &["tt0000011", "tt0000012"],
            ),
            (
                "a theme with no film in these genres",
                chosen(&["Horror"]),
                r#""mode":"classic",*"common":["Horror"],"source":"genres""#,
                &["tt0000002", "tt0000003", "tt0000004", "tt0000005"],
            ),
            (
                "no genre there is",
                chosen(&["Nope"]),
                r#""mode":"short",*"common":[],"source":"taste""#,
                &["tt0000011", "tt0000012", "tt0000022"],
            ),
            (
                "horror",
                launch("taste", "horror"),
                r#""mode":"horror",*"common":[],"source":"taste""#,
                &["tt0000001", "tt0000002", "tt0000003", "tt0000004", "tt0000005"],
            ),
            (
                "gems",
                launch("taste", "gem"),
                r#""mode":"gem",*"common":[],"source":"taste""#,
                &["tt0000021", "tt0000022", "tt0000023"],
            ),
            (
                "a theme that does not exist",
                launch("elsewhere", "silent"),
                r#""mode":"classic",*"common":[],"source":"taste""#,
                &[],
            ),
        ];
        for (n, (what, msg, says, films)) in cases.into_iter().enumerate() {
            room.step(what);
            ana.page.send(msg);
            let spin = drawn(&ana, &[&bea], n as u32 + 2).await?;
            let text = js(&spin.clone().into());
            let (mode, rest) = says.split_once('*').unwrap_or((says, ""));
            check(what, text.contains(mode) && text.contains(rest), &spin)?;
            let mut drawn = ids(&spin);
            drawn.sort_unstable();
            check("the films", films.is_empty() || drawn == films, &spin)?;
            // The wheel is free again a moment later.
            room.wait(100).await;
        }

        room.step("the nineties");
        ana.page.send(launch("taste", "90s"));
        let spin = drawn(&ana, &[&bea], 8).await?;
        let from = |start: &str| ids(&spin).iter().all(|id| id.starts_with(start));
        check("one film of each year", ids(&spin).len() == 4 && from("tt000199"), &spin)?;
        room.wait(100).await;
        room.step("bad films");
        ana.page.send(launch("taste", "nanar"));
        let spin = drawn(&ana, &[&bea], 9).await?;
        let from = |start: &str| ids(&spin).iter().all(|id| id.starts_with(start) || *id == "tt0000001");
        check("one film of each year", (8..=9).contains(&ids(&spin).len()) && from("tt9"), &spin)
    }
}
