//! Everything people tell each other: chat, GIFs, ratings, which Stremio they use, and downloads that cannot keep up.

use std::time::Duration;

use wt_protocol::{Msg, Value};

use super::{FILM, OTHER_FILM, scenarios, watch};
use crate::log::Outcome;
use crate::mocks::Torrent;
use crate::person::{Person, Who};
use crate::script::Shell;
use crate::text::js;

const GIF: &str = "https://media1.giphy.com/media/abc/giphy.gif";
const SMALL_GIF: &str = "https://media1.giphy.com/media/abc/200w.gif";

fn quoted(text: &str) -> String {
    js(&Value::from(text))
}

/// `from` said this in the chat: it was posted, their own page and window show it, and so do the others'.
async fn said(from: &Person, others: &[&Person], text: &str, gif: Option<&str>) -> Outcome {
    let (name, text) = (&from.name, quoted(text));
    let gif = gif.map_or("null".to_owned(), quoted);
    from.posts(&format!(r#"{{"type":"chat","text":{text},"gif":{gif}}}"#))
        .await?;
    from.sees(&format!(
        r#"{{"type":"chat","from":"toi","mine":true,"text":{text},"gif":{gif}}}"#
    ))
    .await?;
    from.shows(&format!(
        r#"{{"ev":"chat","from":"{name}","text":{text},"gif":{gif},"mine":true,"system":false}}"#
    ))
    .await?;
    for other in others {
        other
            .hears(&format!(
                r#"{{"type":"chat","text":{text},"gif":{gif},"from":"{name}"}}"#
            ))
            .await?;
        other
            .sees(&format!(
                r#"{{"type":"chat","from":"{name}","mine":false,"text":{text},"gif":{gif}}}"#
            ))
            .await?;
        other.shows(&format!(r#"{{"ev":"chat","from":"{name}","text":{text},"gif":{gif},"mine":false,"system":false}}"#)).await?;
    }
    Ok(())
}

/// A notice of the program's own, in the chat and nowhere else.
async fn noticed(person: &Person, text: &str) -> Outcome {
    let text = quoted(text);
    person.shows(&format!(r#"{{"ev":"chat","from":"StremioWT","text":{text},"gif":null,"mine":false,"system":true}}"#)).await?;
    person
        .sees(&format!(
            r#"{{"type":"chat","from":"StremioWT","mine":false,"text":{text},"gif":null}}"#
        ))
        .await?;
    Ok(())
}

scenarios! {
    /// Chat from the app and from the page, by the host and by a guest: shortcuts, line breaks, length, and too fast.
    async fn chat(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        room.step("Bea writes in the app");
        bea.chat(r#"  Salut "Ana" & <co>, ça va ? + `ok` \ 'non' 👨‍👩‍👧 "#, None);
        bea.shows(r#"{"ev":"sent","ok":true}"#).await?;
        said(&bea, &[&ana, &cleo], r#"Salut "Ana" & <co>, ça va ? + `ok` \ 'non' 👨‍👩‍👧"#, None).await?;

        room.step("Ana writes in the page");
        ana.page.chat("Bon film :feu: :coeur: :rien:\r\n:pop:");
        said(&ana, &[&bea, &cleo], "Bon film 🔥 ❤️ :rien:  🍿", None).await?;

        room.step("Bea writes in the page, then at once in the app");
        room.wait(800).await;
        bea.page.chat("un");
        said(&bea, &[&ana, &cleo], "un", None).await?;
        bea.chat("deux", None);
        bea.shows(r#"{"ev":"sent","ok":false}"#).await?;

        room.step("nothing to say");
        room.wait(800).await;
        bea.chat(" \n ", None);
        bea.shows(r#"{"ev":"sent","ok":false}"#).await?;
        bea.page.chat("");
        // A page's message without `text`.
        bea.page.send(Msg::typed("chat"));
        room.wait(500).await;
        bea.tap.posts().never(r#"{"type":"chat",…"#)?;
        bea.page.heard().never(r#"{"type":"chat",…"#)?;

        room.step("300 characters at most, as UTF-16 counts them");
        ana.chat(&format!("{}🔥 fin", "é".repeat(299)), None);
        ana.shows(r#"{"ev":"sent","ok":true}"#).await?;
        said(&ana, &[&bea, &cleo], &format!("{}\u{fffd}", "é".repeat(299)), None).await
    }

    /// GIFs: from the app, as a link typed in the page, and from anywhere but the two known servers.
    async fn gifs_in_the_chat(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        room.step("a GIF alone, from the app");
        ana.chat("", Some(GIF));
        said(&ana, &[&bea], "", Some(GIF)).await?;
        room.step("a GIF the page chose, with a text");
        bea.page.send(Msg::typed("chat").with("text", "regarde").with("gif", GIF));
        said(&bea, &[&ana], "regarde", Some(GIF)).await?;
        room.step("a link to a GIF's page");
        room.wait(800).await;
        let link = "https://giphy.com/gifs/cat-funny-3oEjI6SIIHBdRxXI40?utm=1";
        ana.page.chat(link);
        said(&ana, &[&bea], link, Some("https://media.giphy.com/media/3oEjI6SIIHBdRxXI40/giphy.gif")).await?;
        room.step("a link to a GIF");
        room.wait(800).await;
        bea.page.chat(GIF);
        said(&bea, &[&ana], GIF, Some(GIF)).await?;
        room.step("a GIF from elsewhere");
        room.wait(800).await;
        ana.chat("tiens", Some("https://images.example/spy.gif"));
        said(&ana, &[&bea], "tiens", None).await?;
        room.step("a GIF from elsewhere, alone");
        room.wait(800).await;
        ana.chat("", Some("http://media1.giphy.com/media/abc/giphy.gif"));
        ana.shows(r#"{"ev":"sent","ok":false}"#).await?;
        ana.tap.posts().never(r#"{"type":"chat",…"#)
    }

    /// The page's GIF button: the app searches, and says when the server has none to offer.
    async fn gif_search(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        room.step("the server has no GIFs");
        bea.page.send(Msg::typed("gif-search").with("q", "chat").with("id", 1));
        bea.sees(r#"{"type":"gifs","id":1,"off":true}"#).await?;
        room.step("it has some, one of them from elsewhere");
        room.mocks.gifs(&[
            (GIF, SMALL_GIF),
            ("https://images.example/spy.gif", SMALL_GIF),
            (GIF, "https://images.example/spy.gif"),
        ]);
        ana.page.send(Msg::typed("gif-search").with("q", " été & co ").with("id", 7));
        ana.sees(&format!(r#"{{"type":"gifs","id":7,"results":[{{"gif":"{GIF}","preview":"{SMALL_GIF}"}},{{"gif":"{GIF}","preview":"{GIF}"}}]}}"#)).await?;
        room.mocks.asked().gets(r#"{"method":"GET","path":"/worker/gif?q=%C3%A9t%C3%A9%20%26%20co&lang=fr"}"#).await?;
        // Only the one who searched.
        bea.page.heard().never(r#"{"type":"gifs",…"#)
    }

    /// Six messages in a row: the relay keeps the sixth to itself, and does not say so.
    async fn chatting_too_much(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        room.step("Bea writes six times in five seconds");
        for n in 1..=6 {
            bea.chat(&n.to_string(), None);
            bea.shows(r#"{"ev":"sent","ok":true}"#).await?;
            bea.posts(&format!(r#"{{"type":"chat","text":"{n}","gif":null}}"#)).await?;
            bea.sees(&format!(r#"{{"type":"chat","from":"toi","mine":true,"text":"{n}","gif":null}}"#)).await?;
            room.wait(800).await;
        }
        for n in 1..=5 {
            ana.sees(&format!(r#"{{"type":"chat","from":"Bea","mine":false,"text":"{n}","gif":null}}"#)).await?;
        }
        ana.tap.told().never(r#"{"type":"chat","text":"6",…"#)?;
        // Each person has their own count.
        ana.chat("moi", None);
        said(&ana, &[&bea], "moi", None).await?;
        room.step("ten seconds after the first");
        room.wait(6000).await;
        bea.chat("7", None);
        said(&bea, &[&ana], "7", None).await
    }

    /// Ratings both ways, and the room's average to the nearest half.
    async fn ratings(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        room.step("Bea rates a film");
        bea.rate("tt0111161", "Les Évadés (1994)", 4.5);
        bea.posts(r#"{"type":"rating","imdb":"tt0111161","title":"Les Évadés (1994)","rating":4.5}"#).await?;
        for person in [&ana, &bea, &cleo] {
            person.shows(r#"{"ev":"rating","who":"Bea","title":"Les Évadés (1994)","rating":4.5,"average":null}"#).await?;
        }
        ana.sees(r#"{"type":"toast","text":"Bea a noté Les Évadés (1994) : ★★★★½"}"#).await?;
        cleo.sees(r#"{"type":"toast","text":"Bea a noté Les Évadés (1994) : ★★★★½"}"#).await?;
        room.step("then Ana");
        ana.rate("tt0111161", "Les Évadés (1994)", 3.0);
        ana.posts(r#"{"type":"rating","imdb":"tt0111161","title":"Les Évadés (1994)","rating":3}"#).await?;
        // 3.75, and halves go to the even neighbour.
        for person in [&ana, &bea, &cleo] {
            person.shows(r#"{"ev":"rating","who":"Ana","title":"Les Évadés (1994)","rating":3,"average":4}"#).await?;
        }
        bea.sees(r#"{"type":"toast","text":"Ana a noté Les Évadés (1994) : ★★★"}"#).await?;
        ana.page.heard().never(r#"{"type":"toast",…"#)?;
        room.step("Bea changes their mind");
        bea.rate("tt0111161", "Les Évadés (1994)", 0.5);
        for person in [&ana, &bea, &cleo] {
            person.shows(r#"{"ev":"rating","who":"Bea","title":"Les Évadés (1994)","rating":0.5,"average":2}"#).await?;
        }
        room.step("another film");
        cleo.rate("tt0068646", "Le Parrain (1972)", 5.0);
        ana.shows(r#"{"ev":"rating","who":"Cleo","title":"Le Parrain (1972)","rating":5,"average":null}"#).await?;
        Ok(())
    }

    /// Stremio 4 and Stremio 5 in one room: each says which it has, and is warned once about each of the others.
    async fn different_stremios(room) {
        let warning = |who: &str, theirs: &str, mine: &str| format!(
            "{who} utilise {theirs} et toi {mine} : avec un torrent, l'un de vous arrivera sur la page de l'épisode et choisira sa source (un clic). \
             Avec Real-Debrid, rien ne change. Pour tout ouvrir directement, prenez la même version de Stremio.");
        let [ana] = room.gather(["Ana"]).await?;
        let bea = room.prepare(Who::new("Bea").on(Shell::Five)).await?;
        bea.join(&room.place);
        bea.posts(r#"{"type":"info","shell":"5"}"#).await?;
        ana.hears(r#"{"type":"info","shell":"5","from":"Bea"}"#).await?;
        ana.posts(r#"{"type":"info","shell":"4"}"#).await?;
        noticed(&ana, &warning("Bea", "Stremio 5", "Stremio 4")).await?;
        noticed(&bea, &warning("Ana", "Stremio 4", "Stremio 5")).await?;
        ana.shows(r#"{"ev":"state",…"#).await?;

        room.step("Cleo comes, with Stremio Web");
        let cleo = room.prepare(Who::new("Cleo").on(Shell::Web)).await?;
        cleo.join(&room.place);
        ana.hears(r#"{"type":"info","shell":"web","from":"Cleo"}"#).await?;
        noticed(&ana, &warning("Cleo", "Stremio Web", "Stremio 4")).await?;
        noticed(&cleo, &warning("Ana", "Stremio 4", "Stremio Web")).await?;
        room.wait(1000).await;
        // The same links work in both of the new ones.
        for person in [&bea, &cleo] {
            person.app.never(r#"{"ev":"chat","from":"StremioWT","text":"* utilise Stremio Web et*",…"#)?;
            person.app.never(r#"{"ev":"chat","from":"StremioWT","text":"* utilise Stremio 5 et*",…"#)?;
        }
        ana.app.never(r#"{"ev":"chat","from":"StremioWT","text":"Bea utilise*",…"#)?;
        let shells = r#""shells":{"Ana":"4","Bea":"5","Cleo":"web"}}"#;
        let known = ana.app.all(r#"{"ev":"state",…"#);
        if !known.last().is_some_and(|s| s.ends_with(shells)) {
            return Err(format!("Ana does not know everyone's Stremio: {known:?}"));
        }
        Ok(())
    }

    /// A torrent that comes in too slowly, then one that does not come at all: its owner and the others are told, once.
    async fn slow_downloads(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        let torrent = |speed, peers, received| Torrent { speed, size: 7_200_000_000, peers, received };
        room.mocks.torrent(&"a".repeat(40), torrent(100_000, 0, 5_000_000));
        room.mocks.torrent(&"b".repeat(40), torrent(0, 0, 0));
        watch(&room, &[&ana, &bea], FILM).await?;
        // Nobody waits for data: how fast it comes does not matter.
        room.wait(5500).await;
        room.mocks.asked().never(r#"{"method":"GET","path":"/streaming/*"}"#)?;

        room.step("Bea's video stops");
        bea.page.stall(true);
        bea.tap.posts().gets_within(Duration::from_secs(25), r#"{"type":"slow","speed":100000,"need":1000000,"peers":0}"#).await?;
        room.mocks.asked().gets(&format!(r#"{{"method":"GET","path":"/streaming/{}/0/stats.json"}}"#, "a".repeat(40))).await?;
        let end = "(98 Ko/s, il faut environ 977 Ko/s) · aucune source jointe. Choisissez une source avec plus de seeds 👤 (ou Real-Debrid).";
        let mine = format!("Ton téléchargement est trop lent pour ce film {end}");
        let theirs = format!("Bea télécharge trop lentement {end}");
        noticed(&bea, &mine).await?;
        noticed(&ana, &theirs).await?;
        bea.sees(&format!(r#"{{"type":"toast","text":{}}}"#, quoted(&mine))).await?;
        ana.sees(&format!(r#"{{"type":"toast","text":{}}}"#, quoted(&theirs))).await?;

        room.step("Bea still waits");
        room.wait(5500).await;
        bea.tap.posts().never(r#"{"type":"slow",…"#)?;

        room.step("Bea has enough again, and Ana opens another film");
        bea.page.stall(false);
        room.wait(1500).await;
        watch(&room, &[&ana, &bea], OTHER_FILM).await?;
        // Each program stops the torrent nobody watches any more.
        let removed = room.mocks.asked().ever(&format!(r#"{{"method":"GET","path":"/streaming/{}/remove"}}"#, "a".repeat(40)));
        if removed.len() != 2 {
            return Err(format!("the first torrent was stopped {} times", removed.len()));
        }

        room.step("Ana's video stops, and nothing comes");
        ana.page.stall(true);
        ana.tap.posts().gets_within(Duration::from_secs(25), r#"{"type":"slow","speed":0,"need":0,"peers":0}"#).await?;
        let end = "Choisissez une source avec plus de seeds 👤 (ou Real-Debrid).";
        noticed(&ana, &format!("Ta source ne trouve aucun peer : la vidéo ne peut pas démarrer. {end}")).await?;
        noticed(&bea, &format!("La source de Ana ne trouve aucun peer : sa vidéo ne peut pas démarrer. {end}")).await
    }

    /// Messages no StremioWT writes: some pass, some are made harmless, some are lost, and nothing breaks.
    async fn strange_messages(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        room.raw_poll("zed", "Zed").await?;
        room.wait(300).await;
        let send = async |body: &str| {
            let answer = room.raw_send("zed", body).await?;
            answer.starts_with("HTTP/1.1 204 ").then_some(()).ok_or(answer)
        };

        room.step("a type nobody knows, and a false name");
        send(r#"{"type":"dance","from":"Ana","a":[1,{"b":null}],"n":1.50,"big":12345678901234567890}"#).await?;
        for person in [&ana, &bea] {
            person.sees(r#"{"type":"dance","from":"Zed","a":[1,{"b":null}],"n":1.50,"big":12345678901234567890,"receivedAt":*}"#).await?;
        }
        room.step("a time that is not one, forced and not");
        send(&format!(r#"{{"type":"pause","time":"demain","hash":"{FILM}"}}"#)).await?;
        send(&format!(r#"{{"type":"sync","time":"demain","hash":"{FILM}"}}"#)).await?;
        for person in [&ana, &bea] {
            person.sees(&format!(r#"{{"type":"sync","time":"demain","hash":"{FILM}","from":"Zed","receivedAt":*}}"#)).await?;
            person.page.heard().never(r#"{"type":"pause",…"#)?;
        }
        room.step("a time in digits");
        send(&format!(r#"{{"type":"dance","time":"12","hash":"{FILM}"}}"#)).await?;
        ana.sees(&format!(r#"{{"type":"dance","time":"12","hash":"{FILM}","from":"Zed","receivedAt":*}}"#)).await?;

        room.step("chat with things that are not text, and a GIF from elsewhere");
        send(r#"{"type":"chat","text":5}"#).await?;
        send(r#"{"type":"chat","text":"vu","gif":"https://images.example/spy.gif"}"#).await?;
        send(&format!(r#"{{"type":"chat","text":"\n{}"}}"#, "x".repeat(400))).await?;
        for person in [&ana, &bea] {
            person.sees(r#"{"type":"chat","from":"Zed","mine":false,"text":"vu","gif":null}"#).await?;
            person.sees(&format!(r#"{{"type":"chat","from":"Zed","mine":false,"text":"{}","gif":null}}"#, "x".repeat(300))).await?;
        }
        if ana.page.heard().all(r#"{"type":"chat",…"#).len() != 2 {
            return Err("Ana's page shows a chat message without text".to_owned());
        }

        room.step("ratings that are none");
        send(r#"{"type":"rating","imdb":"tt1","title":"Un","rating":900}"#).await?;
        send(r#"{"type":"rating","imdb":"tt2","rating":-3}"#).await?;
        send(r#"{"type":"rating","imdb":"tt3","title":"Trois","rating":"bof"}"#).await?;
        send(r#"{"type":"rating","title":"Quatre","rating":4}"#).await?;
        for person in [&ana, &bea] {
            person.shows(r#"{"ev":"rating","who":"Zed","title":"Un","rating":5,"average":null}"#).await?;
            person.shows(r#"{"ev":"rating","who":"Zed","title":"tt2","rating":0.5,"average":null}"#).await?;
        }

        room.step("a download slower than slow, twice");
        send(r#"{"type":"slow","speed":1e20,"need":5,"peers":-4}"#).await?;
        send(r#"{"type":"slow","speed":1,"need":5,"peers":4}"#).await?;
        for person in [&ana, &bea] {
            noticed(person, "Zed télécharge trop lentement (953,7 Mo/s, il faut environ 0 Ko/s) · aucune source jointe. \
                             Choisissez une source avec plus de seeds 👤 (ou Real-Debrid).").await?;
        }
        room.step("a Stremio nobody has");
        send(r#"{"type":"info","shell":"6"}"#).await?;
        send(r#"{"type":"info"}"#).await?;
        room.wait(500).await;
        for person in [&ana, &bea] {
            person.app.never(r#"{"ev":"chat",…"#)?;
            person.app.never(r#"{"ev":"rating",…"#)?;
            person.page.is("playing on", |s| s.is_playing_something() && !s.paused()).await?;
        }
        Ok(())
    }
}
