//! Lines that break: to the relay, and to Stremio.

use super::{FILM, scenarios, together, watch};
use crate::log::Outcome;
use crate::person::{Person, Side};

/// Their page and window say whether they are in the room.
async fn connected(person: &Person, yes: bool, members: &str, admin: bool, host: bool) -> Outcome {
    person
        .sees(&format!(
            r#"{{"type":"status","room":"WTTEST","connected":{yes},"members":{members},"admin":{admin},"host":{host}}}"#
        ))
        .await?;
    person
        .shows(&format!(
            r#"{{"ev":"state","connected":{yes},"admin":{admin},"down":false,"members":{members},…"#
        ))
        .await?;
    Ok(())
}

fn polls_so_far(person: &Person) -> usize {
    let heads = person.tap.heads();
    heads.iter().filter(|h| h.starts_with("GET /r/")).count()
}

scenarios! {
    /// What a session asks of the relay, to the letter where the relay or a tunnel could care.
    async fn requests(room) {
        let [ana, zoe] = room.gather(["Ana", "Zoé & Cie+?"]).await?;
        room.step("a message each way");
        zoe.chat("Salut", None);
        ana.hears(r#"{"type":"chat","text":"Salut","gif":null,"from":"Zoé & Cie+?"}"#).await?;
        for (person, name) in [(&ana, "Ana"), (&zoe, "Zo%C3%A9%20%26%20Cie%2B%3F")] {
            let (mut ids, mut gets, mut posts, mut streams) = (Vec::new(), 0, 0, 0);
            for (n, head) in person.tap.heads().into_iter().enumerate() {
                let bad = || format!("{} asked {head:?}", person.name);
                let line = head.lines().next().unwrap_or_default();
                let note = head.lines().filter_map(|l| l.split_once(':')).find(|(key, _)| key.eq_ignore_ascii_case("X-WT-Fast"));
                let note = note.map(|(_, value)| value.trim());
                let stream = line == "GET /fast HTTP/1.1" && person.fast;
                // The original never says so. We ask once, and go on in the address if the relay is ours, too.
                let (wanted, numbers) = match n {
                    0 => ((person.side != Side::Cs).then_some("2; turn=1"), false),
                    _ if stream => (Some("2"), false),
                    _ => (None, person.fast),
                };
                let (line, numbered) = match line.split_once("&fast=2;") {
                    Some((start, _)) => (format!("{start} HTTP/1.1"), true),
                    None => (line.to_owned(), false),
                };
                if note != wanted || numbered != numbers {
                    return Err(bad());
                }
                if stream {
                    streams += 1;
                    continue;
                }
                let id = line.split("id=").nth(1).and_then(|l| l.get(..16)).ok_or_else(bad)?.to_owned();
                if !id.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
                    return Err(bad());
                }
                let header = |name: &str| {
                    let mut lines = head.lines().skip(1).filter_map(|l| l.split_once(':'));
                    lines.find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.trim().to_owned())
                };
                let right = if line.starts_with("GET ") {
                    gets += 1;
                    line == format!("GET /r/WTTEST/poll?id={id}&name={name}&v=3.6 HTTP/1.1")
                } else {
                    posts += 1;
                    line == format!("POST /r/WTTEST/send?id={id} HTTP/1.1")
                        && header("Content-Type").as_deref() == Some("application/json; charset=utf-8")
                        && header("Content-Length").is_some_and(|n| n.parse::<u16>().is_ok())
                };
                if !right || header("Transfer-Encoding").is_some() || header("Expect").is_some() || header("Host") != Some(format!("127.0.0.1:{}", person.tap.port)) {
                    return Err(bad());
                }
                ids.push(id);
            }
            ids.dedup();
            // On a stream there are no more polls, and little is left to post.
            let streaming = person.fast && person.side != Side::Rp;
            if ids.len() != 1 || (gets < 2 || posts < 1) && !streaming || (streams == 1) != streaming && person.side != Side::Rp {
                return Err(format!("{}: ids {ids:?}, {gets} polls, {posts} posts, {streams} streams", person.name));
            }
        }
        Ok(())
    }

    /// A guest's line breaks for a few seconds: the first message is lost with the poll that was open, the rest waits for
    /// them. Between our own programs that one is not lost either, nor what the guest says in the meantime.
    async fn guest_loses_the_relay(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        let all = r#"["Ana","Bea","Cleo"]"#;
        room.step("Bea's line breaks");
        bea.tap.cut();
        connected(&bea, false, all, false, false).await?;
        ana.chat("un", None);
        cleo.hears(r#"{"type":"chat","text":"un",…"#).await?;
        cleo.chat("deux", None);
        ana.hears(r#"{"type":"chat","text":"deux",…"#).await?;
        // What Bea says is shown to Bea and to nobody else.
        bea.chat("trois", None);
        bea.shows(r#"{"ev":"chat","from":"Bea","text":"trois","gif":null,"mine":true,"system":false}"#).await?;
        room.wait(2500).await;

        room.step("it works again");
        bea.tap.mend();
        connected(&bea, true, all, false, false).await?;
        bea.posts(r#"{"type":"info","shell":"4"}"#).await?;
        if bea.fast {
            bea.hears(r#"{"type":"chat","text":"un","gif":null,"from":"Ana"}"#).await?;
            bea.sees(r#"{"type":"chat","from":"Ana","mine":false,"text":"un","gif":null}"#).await?;
        }
        bea.hears(r#"{"type":"chat","text":"deux","gif":null,"from":"Cleo"}"#).await?;
        bea.sees(r#"{"type":"chat","from":"Cleo","mine":false,"text":"deux","gif":null}"#).await?;
        bea.posts(r#"{"type":"need-sync"}"#).await?;
        ana.hears(r#"{"type":"need-sync","from":"Bea"}"#).await?;
        room.wait(2000).await;
        let once = usize::from(bea.fast);
        let on_page = |person: &Person, text: &str| person.page.heard().all(&format!(r#"{{"type":"chat","from":*,"mine":false,"text":"{text}","gif":null}}"#)).len();
        if on_page(&bea, "un") != once {
            return Err(format!("Bea read \"un\" {} times", on_page(&bea, "un")));
        }
        for person in [&ana, &cleo] {
            if on_page(person, "trois") != once {
                return Err(format!("{} read \"trois\" {} times", person.name, on_page(person, "trois")));
            }
            // Nobody else noticed.
            person.tap.told().never(r#"{"type":"presence",…"#)?;
        }
        bea.posts(r#"{"type":"info","shell":"4"}"#).await.err().ok_or("Bea said twice which Stremio they use")?;
        Ok(())
    }

    /// The same during a film: the room stops and moves on without them, and they catch up.
    async fn guest_loses_the_relay_during_a_film(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        room.step("Bea's line breaks");
        bea.tap.cut();
        connected(&bea, false, r#"["Ana","Bea"]"#, false, false).await?;
        ana.page.seek(1_800_000.0);
        room.wait(1500).await;
        ana.page.pause();
        room.wait(1500).await;
        bea.page.is("playing where they were", |s| !s.paused() && s.time() < 60_000.0).await?;
        room.step("it works again");
        bea.tap.mend();
        bea.hears(r#"{"hash":*,"paused":true,"time":*,"length":7200000,"type":"sync","force":true,"from":"Ana"}"#).await?;
        bea.page.is("paused half an hour in", |s| s.paused() && s.time() > 1_700_000.0).await?;
        together(&[&ana, &bea])
    }

    /// The host's own line breaks. The relay stays, and so do the guests.
    async fn host_loses_the_relay(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        watch(&room, &[&ana, &bea, &cleo], FILM).await?;
        let all = r#"["Ana","Bea","Cleo"]"#;
        room.step("Ana's line breaks");
        ana.tap.cut();
        connected(&ana, false, all, false, true).await?;
        bea.chat("un", None);
        cleo.hears(r#"{"type":"chat","text":"un",…"#).await?;
        room.step("Bea pauses");
        bea.page.pause();
        cleo.page.is("paused", |s| s.paused()).await?;
        room.wait(2000).await;
        ana.page.is("playing", |s| !s.paused()).await?;

        room.step("it works again");
        ana.tap.mend();
        connected(&ana, true, all, false, true).await?;
        ana.posts(r#"{"type":"info","shell":"4"}"#).await?;
        ana.hears(r#"{"type":"pause","time":*,"hash":*,"from":"Bea"}"#).await?;
        ana.page.is("paused", |s| s.paused()).await?;
        // The pause may cross a `sync` that still says "playing". The next one sets everyone right.
        let sync = format!(r#"{{"hash":"{FILM}","paused":true,"time":*,"length":7200000,"type":"sync","force":false,"from":"Ana","receivedAt":*}}"#);
        for guest in [&bea, &cleo] {
            guest.sees(&sync).await?;
        }
        room.wait(1500).await;
        // The host leads: they do not ask.
        ana.tap.posts().never(r#"{"type":"need-sync"}"#)?;
        together(&[&ana, &bea, &cleo])
    }

    /// The host closes the program, and the relay with it. Guests stay where they are and keep trying.
    async fn host_leaves(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        room.step("Ana leaves");
        ana.leave().await;
        connected(&bea, false, r#"["Ana","Bea"]"#, false, false).await?;
        let before = polls_so_far(&bea);
        room.wait(5000).await;
        let polls = polls_so_far(&bea) - before;
        // Every 1.5 s, but .NET itself asks four times before it gives up on a server that hangs up.
        if !(2..=16).contains(&polls) {
            return Err(format!("Bea asked {polls} times in 5 s"));
        }
        bea.page.is("still playing", |s| !s.paused() && s.location() == FILM).await?;
        room.step(&format!("Bea asked {polls} times in 5 s, and can still use their player"));
        bea.page.pause();
        bea.posts(r#"{"type":"pause",…"#).await?;
        bea.app.never(r#"{"ev":"fatal",…"#)
    }

    /// Answers that are not the relay's, as a tunnel may give, and then those that end it all.
    async fn other_answers(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        for (status, body) in [("502 Bad Gateway", "<html>"), ("403 Forbidden", "not in room"), ("404 Not Found", "Stremio Watch Together relay\n")] {
            room.step(status);
            bea.tap.answer_instead(status, body);
            // The poll that is open is still the relay's.
            ana.chat("Allô ?", None);
            connected(&bea, false, r#"["Ana","Bea"]"#, false, false).await?;
            let before = polls_so_far(&bea);
            room.wait(3500).await;
            // A busy machine is slower to ask again.
            for _ in 0..50 {
                if polls_so_far(&bea) - before >= 2 {
                    break;
                }
                room.wait(100).await;
            }
            if polls_so_far(&bea) - before < 2 {
                return Err(format!("Bea gave up after {status}"));
            }
            bea.app.never(r#"{"ev":"fatal",…"#)?;
            room.step("the relay again");
            bea.tap.mend();
            room.wait(2000).await;
            // A poll that is held does not count as connected yet, so silence hides that the relay is back. Between our
            // own programs a stream may open, or "Allô ?" comes at last.
            if !bea.fast {
                bea.page.heard().never(r#"{"type":"status","room":*,"connected":true,…"#)?;
            }
            ana.chat("Et là ?", None);
            connected(&bea, true, r#"["Ana","Bea"]"#, false, false).await?;
            // Out of the ten seconds in which five messages may be sent.
            room.wait(2500).await;
        }

        room.step("a host with another version");
        bea.tap.answer_instead("409 Conflict", " 9.9\n");
        ana.chat("Allô ?", None);
        bea.shows(r#"{"ev":"fatal","kind":"version","host":"9.9","text":…"#).await?;
        let before = polls_so_far(&bea);
        room.wait(3500).await;
        if polls_so_far(&bea) != before {
            return Err("Bea goes on asking".to_owned());
        }
        Ok(())
    }

    /// Someone comes with another version than the host's.
    async fn wrong_version(room) {
        let _ana = room.enter("Ana").await?;
        let bea = room.prepare("Bea").await?;
        bea.tap.answer_instead("409 Conflict", "3.7");
        bea.join(&room.place);
        bea.shows(r#"{"ev":"fatal","kind":"version","host":"3.7","text":…"#).await?;
        room.wait(3500).await;
        if polls_so_far(&bea) != 1 {
            return Err("Bea goes on asking".to_owned());
        }
        // They never were in the room.
        bea.tap.posts().never("…")
    }

    /// A guest's Stremio is closed during a film, then started again: the room knows, and they catch up.
    async fn guest_closes_stremio(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        room.step("Bea's Stremio closes");
        bea.page.close();
        bea.shows(r#"{"ev":"state","connected":true,"admin":false,"down":true,"members":["Ana","Bea"],…"#).await?;
        let gone = r#""text":"⚠ Mon Stremio s'est fermé, je le relance…","gif":null"#;
        bea.posts(&format!(r#"{{"type":"chat",{gone}}}"#)).await?;
        bea.shows(&format!(r#"{{"ev":"chat","from":"Bea",{gone},"mine":true,"system":false}}"#)).await?;
        ana.sees(&format!(r#"{{"type":"chat","from":"Bea","mine":false,{gone}}}"#)).await?;
        ana.page.seek(1_800_000.0);
        bea.hears(r#"{"type":"seek",…"#).await?;
        // The window works without a Stremio.
        room.wait(1000).await;
        bea.chat("Une minute", None);
        ana.hears(r#"{"type":"chat","text":"Une minute",…"#).await?;
        ana.page.is("playing on", |s| !s.paused()).await?;
        // Two chat messages within 700 ms: the second is lost, the program's own included.
        room.wait(1000).await;

        room.step("Bea starts it again");
        bea.page.reopen();
        bea.sees(r#"{"type":"status","room":"WTTEST","connected":true,"members":["Ana","Bea"],"admin":false,"host":false}"#).await?;
        bea.shows(r#"{"ev":"state","connected":true,"admin":false,"down":false,"members":["Ana","Bea"],…"#).await?;
        bea.posts(r#"{"type":"chat","text":"✓ Mon Stremio est relancé, je reprends.","gif":null}"#).await?;
        bea.posts(r#"{"type":"need-sync"}"#).await?;
        bea.sees(r#"{"hash":*,"paused":false,"time":*,"length":7200000,"type":"sync","force":true,"from":"Ana","receivedAt":*}"#).await?;
        bea.page.is("back in the film", |s| s.location() == FILM && s.is_playing_something() && s.time() > 1_700_000.0).await?;
        room.wait(3000).await;
        for person in [&ana, &bea] {
            person.page.is("playing", |s| !s.paused()).await.map_err(|e| format!("{}: {e}", person.name))?;
        }
        together(&[&ana, &bea])
    }

    /// The host's Stremio is closed during a film. Guests watch on, and nobody is told to go back to the start.
    async fn host_closes_stremio(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        room.step("Ana's Stremio closes");
        ana.page.close();
        ana.shows(r#"{"ev":"state","connected":true,"admin":false,"down":true,"members":["Ana","Bea"],…"#).await?;
        bea.hears(r#"{"type":"chat","text":"⚠ Mon Stremio s'est fermé, je le relance…","gif":null,"from":"Ana"}"#).await?;
        room.step("without a page there is nothing to tell");
        room.wait(5500).await;
        ana.tap.posts().never("…")?;
        bea.page.is("playing on", |s| s.location() == FILM && !s.paused()).await?;

        room.step("Ana starts it again");
        ana.page.reopen();
        ana.shows(r#"{"ev":"state","connected":true,"admin":false,"down":false,"members":["Ana","Bea"],…"#).await?;
        bea.hears(r#"{"type":"chat","text":"✓ Mon Stremio est relancé, je reprends.","gif":null,"from":"Ana"}"#).await?;
        room.wait(6000).await;
        bea.page.is("still in the film", |s| s.location() == FILM && !s.paused()).await?;
        ana.page.is("at home", |s| s.location() == "#/").await?;

        room.step("Ana opens the film again");
        ana.page.go(FILM);
        for person in [&ana, &bea] {
            person.page.is("in the film", |s| s.location() == FILM && s.is_playing_something() && !s.paused()).await?;
        }
        room.wait(6000).await;
        together(&[&ana, &bea])
    }

    /// Only the link to a Stremio breaks: it is made again, and nobody hears of it.
    async fn link_to_stremio_breaks(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        for (person, other, host) in [(&ana, &bea, true), (&bea, &ana, false)] {
            room.step(&format!("{}'s link breaks", person.name));
            person.page.cut_link();
            person.sees(&format!(r#"{{"type":"status","room":"WTTEST","connected":true,"members":["Ana","Bea"],"admin":false,"host":{host}}}"#)).await?;
            person.page.pause();
            other.page.is("paused", |s| s.paused()).await?;
            person.page.play();
            other.page.is("playing", |s| !s.paused()).await?;
            person.app.never(r#"{"ev":"state","connected":true,"admin":false,"down":true,…"#)?;
            other.tap.told().never(r#"{"type":"chat",…"#)?;
            other.tap.told().never(r#"{"type":"presence",…"#)?;
        }
        together(&[&ana, &bea])
    }
}
