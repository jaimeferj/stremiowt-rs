//! "Notre liste": the films the room chose, kept by the host from one evening to the next.

use wt_protocol::{Msg, Value};

use super::scenarios;
use crate::log::Outcome;
use crate::mocks::Film;
use crate::person::{Person, Who};
use crate::text::js;

pub const FILE: &str = "roulette-list.json";

/// A film of the list, as the host tells everyone.
pub fn on_the_list(film: &Film, by: &str) -> String {
    let film = Msg::new()
        .with("id", film.id.as_str())
        .with("name", film.name.as_str())
        .with("year", film.year.to_string())
        .with("poster", film.poster())
        .with(
            "genres",
            film.genres.iter().take(3).copied().collect::<Vec<_>>(),
        )
        .with("rating", Value::Double(film.rating.parse().unwrap_or(0.0)))
        .with("minutes", film.minutes)
        .with("trailer", film.trailer)
        .with("by", by);
    js(&film.into())
}

/// The list as the original keeps it on the host's disk.
pub fn kept(films: &[Film], by: &str) -> String {
    let films: Vec<Msg> = films
        .iter()
        .map(|film| {
            Msg::new()
                .with("Id", film.id.as_str())
                .with("Name", film.name.as_str())
                .with("Year", film.year.to_string())
                .with("Poster", film.poster())
                .with("Genres", film.genres.clone())
                .with("Rating", Value::Double(film.rating.parse().unwrap_or(0.0)))
                .with("Minutes", film.minutes)
                .with("Trailer", film.trailer)
                .with("By", by)
        })
        .collect();
    js(&films.into())
}

/// The host tells the whole room what is on the list, and their own page.
pub async fn listed(
    host: &Person,
    guests: &[&Person],
    films: &[String],
    note: Option<&str>,
) -> Outcome {
    let note = note.map_or(String::new(), |n| format!(r#","note":"{n}""#));
    let list = format!(
        r#"{{"type":"roulette-list","films":[{}],"max":50{note}"#,
        films.join(",")
    );
    let from = &host.name;
    host.posts(&format!("{list}}}")).await?;
    host.sees(&format!(r#"{list},"host":true}}"#)).await?;
    for guest in guests {
        guest
            .sees(&format!(r#"{list},"from":"{from}","host":false}}"#))
            .await?;
    }
    Ok(())
}

fn add(id: &str) -> Msg {
    Msg::typed("roulette-list-add").with("id", id)
}

fn remove(id: &str) -> Msg {
    Msg::typed("roulette-list-remove").with("id", id)
}

/// `n` films already in the host's file, each as long as `name` makes it, as the original writes them.
fn full_of(n: usize, name: &str) -> (String, Vec<String>) {
    let (mut file, mut page) = (Vec::new(), Vec::new());
    for i in 0..n {
        let id = format!("tt{i}");
        let film = Msg::new()
            .with("Id", id.as_str())
            .with("Name", name)
            .with("Year", "2000")
            .with("Poster", Value::Null)
            .with("Genres", Vec::<Value>::new())
            .with("Rating", 7)
            .with("Minutes", 90)
            .with("Trailer", Value::Null)
            .with("By", "Ana");
        file.push(js(&film.into()));
        page.push(format!(
            r#"{{"id":"{id}","name":"{name}","year":"2000","poster":null,"genres":[],"rating":*,"minutes":90,"trailer":null,"by":"Ana"}}"#
        ));
    }
    (format!("[{}]", file.join(",")), page)
}

scenarios! {
    /// The shared list: asked for, added to and removed from by the host and by a guest, cleared by the host only.
    async fn our_list(room) {
        let mut long = Film::new("tt0000003", &"Très long ".repeat(9), 2003, &["Drama", "Crime", "War", "Sport"]);
        long.rating = "8.25";
        let mut first = Film::new("tt0111161", "Les Évadés & \"co\"", 1994, &["Drama"]);
        first.trailer = Some("PLl99DlL6b4");
        first.rating = "9.3";
        room.mocks.films([first.clone(), long.clone()]);
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;

        room.step("Ana looks at the list");
        ana.page.send(Msg::typed("roulette-list-get"));
        ana.sees(r#"{"type":"roulette-list","films":[],"max":50,"host":true}"#).await?;
        room.step("Bea looks at the list");
        bea.page.send(Msg::typed("roulette-list-get"));
        bea.posts(r#"{"type":"roulette-list-get"}"#).await?;
        ana.hears(r#"{"type":"roulette-list-get","from":"Bea"}"#).await?;
        listed(&ana, &[&bea], &[], None).await?;

        room.step("Bea adds a film");
        bea.page.send(add(&first.id));
        bea.posts(r#"{"type":"roulette-list-add","id":"tt0111161"}"#).await?;
        ana.hears(r#"{"type":"roulette-list-add","id":"tt0111161","from":"Bea"}"#).await?;
        let one = on_the_list(&first, "Bea");
        listed(&ana, &[&bea], std::slice::from_ref(&one), None).await?;
        room.mocks.asked().gets(r#"{"method":"GET","path":"/catalog/meta/movie/tt0111161.json"}"#).await?;

        room.step("Ana adds one with a long name and many genres");
        ana.page.send(add(&long.id));
        long.name = long.name.chars().take(80).collect();
        long.rating = "8.2";
        let two = on_the_list(&long, "Ana");
        listed(&ana, &[&bea], &[one.clone(), two.clone()], None).await?;

        room.step("Ana adds the first again");
        ana.page.send(add(&first.id));
        listed(&ana, &[&bea], &[one.clone(), two.clone()], None).await?;

        room.step("Bea adds what no catalogue knows");
        room.wait(10_000).await;
        bea.page.send(add("tt0999999"));
        listed(&ana, &[&bea], &[one.clone(), two.clone()], Some("notfound")).await?;

        room.step("Bea sends no film, and clears");
        for msg in [
            add("tt12345678901"),
            add("0111161"),
            remove("../x"),
            Msg::typed("roulette-list-add"),
            Msg::typed("roulette-list-clear"),
        ] {
            bea.page.send(msg);
        }
        ana.page.send(add("nm0000001"));
        ana.page.send(Msg::typed("roulette-list-remove"));
        room.wait(1000).await;
        bea.tap.posts().never(r#"{"type":"roulette-list*",…"#)?;
        ana.tap.posts().never(r#"{"type":"roulette-list",…"#)?;

        room.step("a guest's program says what the page would not");
        room.raw_poll("zed", "Zed").await?;
        for body in [
            r#"{"type":"roulette-list-add","id":"tt1 "}"#,
            r#"{"type":"roulette-list-remove","id":7}"#,
            r#"{"type":"roulette-list-remove"}"#,
            // These two are the host's: the relay says nothing and lets them fall.
            r#"{"type":"roulette-list-clear"}"#,
            r#"{"type":"roulette-list","films":[],"max":50}"#,
        ] {
            let answer = room.raw_send("zed", body).await?;
            if !answer.starts_with("HTTP/1.1 204") {
                return Err(format!("{body} was answered {answer}"));
            }
        }
        ana.hears(r#"{"type":"roulette-list-remove","from":"Zed"}"#).await?;
        room.wait(500).await;
        ana.tap.told().never(r#"{"type":"roulette-list-clear",…"#)?;
        ana.page.heard().never(r#"{"type":"roulette-list",…"#)?;
        bea.page.heard().never(r#"{"type":"roulette-list",…"#)?;

        room.step("Bea removes hers");
        bea.page.send(remove(&first.id));
        bea.posts(r#"{"type":"roulette-list-remove","id":"tt0111161"}"#).await?;
        listed(&ana, &[&bea], std::slice::from_ref(&two), None).await?;
        room.step("Ana removes one that is not there");
        ana.page.send(remove(&first.id));
        listed(&ana, &[&bea], &[two], None).await?;
        room.step("Ana clears the list");
        ana.page.send(Msg::typed("roulette-list-clear"));
        listed(&ana, &[&bea], &[], None).await?;
        match ana.file(FILE).as_str() {
            "[]" => Ok(()),
            other => Err(format!("Ana's list is kept as {other}")),
        }
    }

    /// The list is the host's file: found again the next evening, and fifty films at most.
    async fn full_list(room) {
        let film = Film::new("tt0111161", "Un de trop", 1994, &["Drama"]);
        room.mocks.films([film.clone()]);
        let (file, films) = full_of(50, "F");
        let [ana, bea] = room.gather([Who::new("Ana").file(FILE, file), Who::new("Bea")]).await?;
        room.step("Bea adds one more");
        bea.page.send(add(&film.id));
        listed(&ana, &[&bea], &films, Some("full")).await?;
        room.step("Ana makes room and adds it");
        ana.page.send(remove("tt0"));
        listed(&ana, &[&bea], &films[1..], None).await?;
        ana.page.send(add(&film.id));
        let mut films = films[1..].to_vec();
        films.push(on_the_list(&film, "Ana"));
        listed(&ana, &[&bea], &films, None).await
    }

    /// A list that does not fit in one message (8,192 bytes): the relay refuses it, and only the host sees it.
    async fn list_too_long_to_send(room) {
        let (file, films) = full_of(50, &"long ".repeat(12));
        let [ana, bea] = room.gather([Who::new("Ana").file(FILE, file), Who::new("Bea")]).await?;
        room.step("Bea looks at the list");
        bea.page.send(Msg::typed("roulette-list-get"));
        let films = films.join(",");
        ana.sees(&format!(r#"{{"type":"roulette-list","films":[{films}],"max":50,"host":true}}"#)).await?;
        if !ana.fast {
            ana.hears(r#"{"status":"400 Bad Request","body":"bad length"}"#).await?;
        }
        room.wait(1000).await;
        if ana.fast {
            // Our program knows that it would be refused, and does not even send it.
            ana.tap.posts().never(r#"{"type":"roulette-list",…"#)?;
        }
        bea.page.heard().never(r#"{"type":"roulette-list",…"#)?;
        room.step("they still hear each other");
        bea.chat("rien ?", None);
        ana.sees(r#"{"type":"chat","from":"Bea",…"#).await?;
        ana.chat("si !", None);
        bea.sees(r#"{"type":"chat","from":"Ana",…"#).await?;
        Ok(())
    }

    /// `$` in the original's check of an id also stands before a last line break. Only a guest's own program can send that.
    async fn list_id_with_a_line_break(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        room.raw_poll("zed", "Zed").await?;
        room.wait(500).await;
        room.step("Zed adds tt1 and a line break");
        room.raw_send("zed", r#"{"type":"roulette-list-add","id":"tt1\n"}"#).await?;
        room.mocks.asked().gets(r#"{"method":"GET","path":"/catalog/meta/movie/tt1%0A.json"}"#).await?;
        listed(&ana, &[&bea], &[], Some("notfound")).await
    }
}
