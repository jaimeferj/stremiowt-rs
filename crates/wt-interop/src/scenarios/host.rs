//! Someone else in the room becomes the host (`docs/FAST.md`, section 8). The original cannot do it: with an original host,
//! and with guests who use it, the role stays where it is and nothing of this is said to anyone.

use std::sync::Arc;
use std::time::Duration;

use wt_protocol::Msg;

use super::controls::{guest_is_followed, guest_is_ignored, switch};
use super::list::{FILE as LIST, kept, on_the_list};
use super::roulette::{drawn, launch, opens, vote, vote_opens, votes};
use super::{FILM, OTHER_FILM, scenarios, together, watch};
use crate::log::Outcome;
use crate::mocks::Film;
use crate::person::{Person, Side, Who};
use crate::room::Room;

const SYNC: &str = r#"{"hash":*,"paused":*,"time":*,"length":*,"type":"sync","force":*}"#;
/// A person who vanishes is missed after 45 s, if they were in a poll 25 s later.
const MISSED: Duration = Duration::from_secs(90);

/// Who can take the role from Ana, and the other guest. `None`: nobody can, and Ana's program knows.
async fn who_can(room: &Room, all: &[Arc<Person>; 3]) -> Outcome<Option<[Arc<Person>; 2]>> {
    let [ana, bea, cleo] = all;
    let mut can = Vec::new();
    for guest in [bea, cleo] {
        if guest.fast {
            can.push(guest.name.clone());
        }
        let role = guest.role();
        if role.as_ref().map(|role| &*role.host) != guest.fast.then_some("Ana") {
            return Err(format!("{} knows {role:?}", guest.name));
        }
    }
    let known = ana.role().map(|role| role.can);
    if known != (ana.side != Side::Cs).then_some(can) {
        return Err(format!("Ana's program knows that she can ask {known:?}"));
    }
    room.step("Ana asks whoever cannot be asked");
    for guest in [bea, cleo] {
        if !guest.fast {
            ana.pass_host(Some(&guest.name));
        }
    }
    room.wait(500).await;
    ana.tap.posts().never(r#"{"type":"host-*",…"#)?;
    Ok(match (bea.fast, cleo.fast) {
        (true, _) => Some([bea.clone(), cleo.clone()]),
        (_, true) => Some([cleo.clone(), bea.clone()]),
        _ => None,
    })
}

/// One asks, the other says yes, and the relay tells everyone who can know.
async fn pass(room: &Room, from: &Person, to: &Person, other: &Person) -> Outcome {
    room.step(&format!("{} asks {} to be the host", from.name, to.name));
    from.pass_host(Some(&to.name));
    let (old, new) = (&from.name, &to.name);
    from.posts(&format!(r#"{{"type":"host-ask","to":"{new}"}}"#))
        .await?;
    to.hears(&format!(
        r#"{{"type":"host-is","who":"{old}","you":false,"admin":*,"asks":true,"yes":false}}"#
    ))
    .await?;
    from.tap.posts().never(r#"{"type":"host-pass",…"#)?;
    to.answer_host(true).await?;
    from.posts(&format!(r#"{{"type":"host-pass","to":"{new}","kept":*}}"#))
        .await?;
    for person in [from, to, other] {
        if person.fast {
            let you = person.name == to.name;
            person
                .hears(&format!(
                    r#"{{"type":"host-is","who":"{new}","you":{you},…"#
                ))
                .await?;
            person.knows_the_host(new).await?;
        }
    }
    room.step(&format!("{new} is the host"));
    Ok(())
}

/// The host says every 5 s where the film is, everyone else listens, and nobody notices anything else.
async fn leads(room: &Room, host: &Arc<Person>, guests: &[&Arc<Person>]) -> Outcome {
    room.step(&format!("{} leads the film", host.name));
    let name = &host.name;
    for _ in 0..2 {
        host.tap
            .posts()
            .gets_within(Duration::from_secs(8), SYNC)
            .await?;
        for guest in guests {
            guest
                .hears(&format!(
                    r#"{{"hash":*,"paused":false,"time":*,"length":*,"type":"sync","force":*,"from":"{name}"}}"#
                ))
                .await?;
        }
    }
    let everyone: Vec<_> = std::iter::once(&host).chain(guests).copied().collect();
    for person in &everyone {
        for kind in ["open", "play", "pause", "seek", "wait", "go"] {
            person
                .tap
                .posts()
                .never(&format!(r#"{{"type":"{kind}",…"#))?;
        }
        if person.name != host.name {
            person.tap.posts().never(SYNC)?;
        }
        person
            .page
            .is("playing on", |s| s.is_playing_something() && !s.paused())
            .await?;
    }
    together(&everyone)
}

/// Someone's video stops, the host makes everyone wait, and all go on. The host is the first of `everyone`.
async fn waits_for(late: &Person, everyone: &[&Arc<Person>]) -> Outcome {
    let (host, name) = (everyone[0], &late.name);
    late.page.stall(true);
    host.posts(&format!(r#"{{"type":"wait","names":["{name}"],…"#))
        .await?;
    for person in everyone.iter().filter(|p| p.name != *name) {
        person.page.is("waiting", |s| s.paused()).await?;
    }
    late.page.stall(false);
    host.posts(r#"{"type":"go","paused":false,…"#).await?;
    for person in everyone {
        person.page.is("playing", |s| !s.paused()).await?;
    }
    together(everyone)
}

scenarios! {
    /// Ana passes the host on in the middle of a film and gets it back: nobody's film stops or jumps, and the rules of the
    /// room, host controls included, go by who the host is.
    async fn the_host_goes_there_and_back(room) {
        let all = room.gather(["Ana", "Bea", "Cleo"]).await?;
        let ana = &all[0];
        watch(&room, &[ana, &all[1], &all[2]], FILM).await?;
        let Some([next, other]) = who_can(&room, &all).await? else {
            return Ok(());
        };
        pass(&room, ana, &next, &other).await?;
        leads(&room, &next, &[ana, &other]).await?;
        room.step("they wait for each other");
        // The host first: each of the others may be up to a second away from them, and so two from each other.
        let everyone = [&next, ana, &other];
        for late in everyone {
            waits_for(late, &everyone).await?;
        }
        guest_is_followed(&room, &next, ana, FILM, OTHER_FILM).await?;
        guest_is_followed(&room, &next, &other, OTHER_FILM, FILM).await?;
        switch(&room, &next, &[ana, &other], true).await?;
        guest_is_ignored(&room, &next, ana, FILM, OTHER_FILM).await?;
        guest_is_ignored(&room, &next, &other, FILM, OTHER_FILM).await?;

        pass(&room, &next, ana, &other).await?;
        leads(&room, ana, &[&next, &other]).await?;
        guest_is_ignored(&room, ana, &next, FILM, OTHER_FILM).await?;
        switch(&room, ana, &[&next, &other], false).await?;
        guest_is_followed(&room, ana, &next, FILM, OTHER_FILM).await
    }

    /// Everyone waits for a host who is not at home, and they vanish: Ana is the host again and ends the wait.
    async fn a_host_elsewhere_vanishes(room) {
        let all = room.gather(["Ana", "Bea", "Cleo"]).await?;
        let ana = &all[0];
        watch(&room, &[ana, &all[1], &all[2]], FILM).await?;
        let Some([next, other]) = who_can(&room, &all).await? else {
            return Ok(());
        };
        pass(&room, ana, &next, &other).await?;
        room.step("the host's video stops");
        next.page.stall(true);
        next.posts(&format!(r#"{{"type":"wait","names":["{}"],…"#, next.name)).await?;
        for person in [ana, &other] {
            person.page.is("waiting", |s| s.paused()).await?;
        }
        room.step("the host vanishes");
        next.leave().await;
        ana.tap.told().gets_within(MISSED, r#"{"type":"host-is","who":"Ana","you":true,…"#).await?;
        ana.posts(r#"{"type":"go","paused":false,…"#).await?;
        for person in [ana, &other] {
            person.page.is("playing", |s| !s.paused()).await?;
        }
        leads(&room, ana, &[&other]).await
    }

    /// A host who is not at home closes the program: Ana is the host again at once, and the film goes on.
    async fn a_host_elsewhere_leaves(room) {
        let all = room.gather(["Ana", "Bea", "Cleo"]).await?;
        let ana = &all[0];
        watch(&room, &[ana, &all[1], &all[2]], FILM).await?;
        let Some([next, other]) = who_can(&room, &all).await? else {
            return Ok(());
        };
        pass(&room, ana, &next, &other).await?;
        next.toggle_dont_wait(&other.name);
        room.step("the host closes the program");
        next.say_goodbye().await;
        ana.hears(r#"{"type":"host-is","who":"Ana","you":true,…"#).await?;
        leads(&room, ana, &[&other]).await?;
        room.step("Ana goes on not waiting for whom the last host did not wait for");
        other.page.stall(true);
        other.posts(r#"{"type":"buffer","on":true,…"#).await?;
        room.wait(1500).await;
        ana.tap.posts().never(r#"{"type":"wait",…"#)?;
        ana.page.is("playing on", |s| !s.paused()).await
    }

    /// A host who is not at home draws from the list of whoever opened the room. It stays there, and nobody else's is touched.
    async fn a_host_elsewhere_draws(room) {
        let film = Film::new("tt0111161", "Les Évadés", 1994, &["Drama", "Crime"]);
        room.mocks.films([film.clone()]);
        let list = kept(std::slice::from_ref(&film), "Ana");
        let all = room.gather([Who::new("Ana").file(LIST, list), Who::new("Bea"), Who::new("Cleo")]).await?;
        let ana = &all[0];
        let Some([next, other]) = who_can(&room, &all).await? else {
            return Ok(());
        };
        pass(&room, ana, &next, &other).await?;
        let list = format!(r#"{{"type":"roulette-list","films":[{}],"max":50"#, on_the_list(&film, "Ana"));
        for person in [&next, &other, ana] {
            room.step(&format!("{} looks at the list", person.name));
            person.page.send(Msg::typed("roulette-list-get"));
            // Their page offers the wheel to whoever is the host.
            ana.sees(&format!(r#"{list},"host":false}}"#)).await?;
            // It shows who opened the room their own list, without a word to the others.
            if person.name == ana.name {
                break;
            }
            ana.posts(&format!("{list}}}")).await?;
            next.sees(&format!(r#"{list},"from":"Ana","host":true}}"#)).await?;
            other.sees(&format!(r#"{list},"from":"Ana","host":false}}"#)).await?;
        }

        room.step("Ana asks for the wheel, and the host's program turns it");
        ana.page.send(launch("list", "classic"));
        ana.posts(r#"{"type":"rs-roulette-start",…"#).await?;
        next.posts(r#"{"type":"roulette-ask","round":1,"by":"Ana"}"#).await?;
        let guests: [&Person; 2] = [ana, &other];
        drawn(&next, &guests, 1).await?;
        ana.tap.posts().never(r#"{"type":"roulette-ask",…"#)?;
        vote_opens(&next, &guests, 1).await?;
        for (n, person) in [&next, ana, &other].into_iter().enumerate() {
            person.page.send(vote(true));
            votes(&next, &guests, 1, (n as u32 + 1, 0), "null").await?;
        }
        votes(&next, &guests, 1, (3, 0), r#""yes""#).await?;
        opens(&next, &guests, &film.id, r#""Les Évadés""#, 1).await?;
        ana.posts(r#"{"type":"roulette-list","films":[],"max":50}"#).await?;
        match (ana.file(LIST).as_str(), next.file(LIST).as_str()) {
            ("[]", "") => Ok(()),
            other => Err(format!("the lists of Ana and of the host are kept as {other:?}")),
        }
    }

    /// Messages made by hand, by someone who is not the host, over a stream and with 3.6: none of them moves the role.
    async fn nobody_takes_the_host_by_hand(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        if ana.side == Side::Cs {
            return Ok(());
        }
        watch(&room, &[&ana, &bea], FILM).await?;
        let mut rita = room.raw_stream("rita", "Rita").await?;
        room.raw_poll("sam", "Sam").await?;
        let by_hand = |name: &str| [
            format!(r#"{{"type":"host-ask","to":"{name}"}}"#),
            r#"{"type":"host-answer","yes":true}"#.to_owned(),
            format!(r#"{{"type":"host-pass","to":"{name}","kept":{{"notWaited":[],"refused":[]}}}}"#),
            r#"{"type":"host-pass","to":null}"#.to_owned(),
            format!(r#"{{"type":"host-is","who":"{name}","you":true,"admin":true,"can":["{name}"],"asked":"{name}","yes":true}}"#),
        ];
        let holds = |who: &'static str| {
            let everyone = [&ana, &bea];
            let known: Vec<_> = everyone.iter().filter(|p| p.fast).map(|p| p.role().unwrap_or_default().host).collect();
            if known.iter().all(|host| host == who) { Ok(()) } else { Err(format!("the host is {known:?} and not {who}")) }
        };
        room.step("Rita and Sam say all there is about it");
        for body in by_hand("Rita") {
            rita.say(&body).await.map_err(|e| e.to_string())?;
        }
        for body in by_hand("Sam") {
            room.raw_send("sam", &body).await?;
        }
        leads(&room, &ana, &[&bea]).await?;
        holds("Ana")?;
        ana.tap.posts().never(r#"{"type":"host-*",…"#)?;
        if !bea.fast {
            return Ok(());
        }

        room.step("Bea is asked, and they answer");
        ana.pass_host(Some("Bea"));
        bea.hears(r#"{"type":"host-is","who":"Ana","you":false,"admin":false,"asks":true,"yes":false}"#).await?;
        for body in by_hand("Rita") {
            rita.say(&body).await.map_err(|e| e.to_string())?;
        }
        for body in by_hand("Sam") {
            room.raw_send("sam", &body).await?;
        }
        room.wait(1000).await;
        ana.tap.posts().never(r#"{"type":"host-pass",…"#)?;
        holds("Ana")?;
        room.step("Bea answers");
        bea.answer_host(true).await?;
        bea.hears(r#"{"type":"host-is","who":"Bea","you":true,…"#).await?;

        room.step("they say what is now Bea's to say");
        for body in by_hand("Rita") {
            rita.say(&body).await.map_err(|e| e.to_string())?;
        }
        let film = format!(r#"{{"hash":"{FILM}","paused":true,"time":5000,"length":7200000,"type":"sync"}}"#);
        let bodies = [&*film, r#"{"type":"wait","names":["Rita"]}"#, r#"{"type":"admin","on":true}"#, r#"{"type":"roulette-list","films":[],"max":50}"#];
        for body in bodies {
            rita.say(body).await.map_err(|e| e.to_string())?;
            room.raw_send("sam", body).await?;
        }
        room.wait(500).await;
        for person in [&ana, &bea] {
            for (who, body) in ["Rita", "Sam"].into_iter().flat_map(|who| bodies.map(|body| (who, body))) {
                let start = body.strip_suffix('}').unwrap_or_default();
                person.tap.told().never(&format!(r#"{start},"from":"{who}"}}"#))?;
            }
        }
        holds("Bea")?;
        leads(&room, &bea, &[&ana]).await
    }
}
