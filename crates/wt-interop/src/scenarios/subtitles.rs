//! A subtitle that people with our program share, while others in the room have the original: `docs/SUBTITLES.md`.

use std::sync::Arc;

use wt_protocol::Msg;

use super::{FILM, FILM_KEY, scenarios, together, watch};
use crate::log::Outcome;
use crate::person::{Person, Side};

/// Hardly gets smaller: about sixty pieces, so that much can happen on the way.
fn long_text() -> String {
    let mut x: u32 = 7;
    let next = |_| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        char::from(b' ' + (x % 95) as u8)
    };
    (0..400_000).map(next).collect()
}

/// What our page says when somebody shares `text`. Only pages look at the hash.
fn share(text: &str) -> Msg {
    Msg::typed("subtitle-share")
        .with("video", FILM_KEY)
        .with("length", 7_200_000)
        .with("name", "Un film")
        .with("lang", "fre")
        .with("kind", "text")
        .with("itemHash", "1f2e")
        .with("textHash", "ab".repeat(32))
        .with("text", text)
}

/// The page hears of the subtitle; gives its id.
async fn told(person: &Person, by: &str) -> Outcome<String> {
    let msg = format!(r#"{{"type":"subtitle","id":*,"seq":*,"by":"{by}","to":null,…"#);
    let msg = person.sees(&msg).await?;
    Ok(msg.str("id").unwrap_or_default().to_owned())
}

fn done(id: &str, how: &str) -> Msg {
    Msg::typed("subtitle-done").with("id", id).with("how", how)
}

/// The sharer's page hears how it went for someone.
fn went(who: &str, how: &str) -> String {
    format!(r#"{{"type":"subtitle-got","id":*,"from":"{who}","how":"{how}","why":null}}"#)
}

/// The original hands what it does not know to its page, whose script passes over it (`onNode` in its `inject.js`).
/// Beyond that, nothing: in its window, in the chat, or in what it tells the room.
fn unaware(person: &Person) -> Outcome {
    let shown = person.page.heard().ever("…");
    let odd = |t: &&String| t.contains("subtitle") && !t.starts_with(r#"{"type":"rs-subtitle"#);
    let mut noticed: Vec<_> = shown.iter().filter(odd).cloned().collect();
    let mut toasts = person.page.heard().ever(r#"{"type":"toast",…"#);
    toasts.retain(|t| !t.ends_with(r#" a rejoint le salon"}"#));
    noticed.append(&mut toasts);
    noticed.extend(person.app.ever(r#"{"ev":"chat","from":"StremioWT",…"#));
    let said = person.tap.posts().ever("…");
    noticed.extend(said.into_iter().filter(|t| t.contains("subtitle")));
    if noticed.is_empty() {
        return Ok(());
    }
    Err(format!("{} noticed {noticed:?}", person.name))
}

scenarios! {
    /// Two with our program share a subtitle, its text in many pieces, while everyone watches, pauses and chats. Those with the original notice nothing.
    async fn a_shared_subtitle(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        let everyone = [&ana, &bea, &cleo];
        let with = |original| everyone.into_iter().filter(move |p| (p.side == Side::Cs) == original).collect::<Vec<&Arc<Person>>>();
        let (ours, originals) = (with(false), with(true));
        let Some((sharer, others)) = ours.split_first() else {
            // A page of ours next to the original's program: not even that does anything.
            ana.page.send(share("texte"));
            room.wait(500).await;
            return ana.tap.posts().never(r#"{"type":"rs-*",…"#);
        };
        watch(&room, &everyone, FILM).await?;

        room.step(&format!("{} shares a subtitle", sharer.name));
        let text = long_text();
        sharer.page.send(share(&text));
        let id = told(sharer, &sharer.name).await?;
        for other in others {
            if told(other, &sharer.name).await? != id {
                return Err(format!("{} heard of another subtitle", other.name));
            }
        }
        for original in &originals {
            original.sees(r#"{"type":"rs-subtitle",…"#).await?;
        }

        // As on a real line, so many pieces take a while.
        for person in everyone {
            person.tap.far(20);
        }
        room.step("the others do not have it");
        for other in others {
            other.page.send(Msg::typed("subtitle-need").with("id", id.as_str()));
        }
        if !others.is_empty() {
            // In the middle of it, Ana pauses, Bea goes on and Cleo writes.
            let part = r#"{"type":"rs-subtitle-part","id":*,"n":*,"of":*,"data":*,"from":*…"#;
            for person in others.iter().chain(&originals) {
                person.hears(part).await?;
            }
            ana.page.pause();
            for person in [&bea, &cleo] {
                person.sees(r#"{"type":"pause",…"#).await?;
                person.page.is("paused", |s| s.paused()).await?;
            }
            bea.page.play();
            for person in [&ana, &cleo] {
                person.sees(r#"{"type":"play",…"#).await?;
            }
            cleo.chat("ça va ?", None);
            for person in [&ana, &bea] {
                person.shows(r#"{"ev":"chat","from":"Cleo","text":"ça va ?",…"#).await?;
            }
        }
        for other in others {
            let got = other.sees(r#"{"type":"subtitle-text",…"#).await?;
            if got.str("text") != Some(&text) {
                return Err(format!("{} got another text", other.name));
            }
            other.page.send(done(&id, "file"));
            sharer.sees(&went(&other.name, "file")).await?;
            // The pause and the message did not wait for the last piece.
            let heard = other.tap.told().all("…");
            let last = heard.iter().rposition(|t| t.starts_with(r#"{"type":"rs-subtitle-part""#));
            let chat = heard.iter().position(|t| t.starts_with(r#"{"type":"chat""#));
            if other.name != "Cleo" && chat > last {
                return Err(format!("{} heard the chat after all the pieces", other.name));
            }
        }
        room.wait(1500).await;
        for person in everyone {
            person.page.is("playing on", |s| s.is_playing_something() && !s.paused()).await?;
        }
        together(&everyone)?;

        room.step("Dan comes later");
        let dan = room.enter("Dan").await?;
        if dan.side != Side::Cs {
            let msg = dan.page.heard().ever(r#"{"type":"subtitle",…"#);
            if msg.len() != 1 || !msg[0].contains(&id) {
                return Err(format!("Dan heard {msg:?}"));
            }
            dan.page.send(done(&id, "list"));
            sharer.sees(&went("Dan", "list")).await?;
        }

        room.step("who did not say a word");
        room.wait(16_000).await;
        let silent = sharer.page.heard().ever(&went("*", "silent"));
        let expected = originals.len() + usize::from(dan.side == Side::Cs);
        if silent.len() != expected {
            return Err(format!("{} without our program, and {silent:?}", expected));
        }
        for original in originals.into_iter().chain([&dan]).filter(|p| p.side == Side::Cs) {
            unaware(original)?;
        }
        Ok(())
    }
}
