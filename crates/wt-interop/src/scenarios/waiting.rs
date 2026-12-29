//! Nobody is left behind: everyone pauses while someone's video loads.

use std::sync::Arc;
use std::time::Duration;

use wt_protocol::Msg;

use super::{FILM, FILM_KEY, FILM_V5, scenarios, together, watch};
use crate::person::{Person, Side, Who};
use crate::script::Shell;
use crate::text::js;

scenarios! {
    /// One person's video stops for lack of data: everyone waits, sees for whom, and all go on together.
    async fn someone_runs_out_of_data(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        watch(&room, &[&ana, &bea, &cleo], FILM).await?;
        room.step("Bea's video stops");
        bea.page.stall(true);
        bea.posts(&format!(r#"{{"type":"buffer","on":true,"progress":0,"hash":"{FILM}"}}"#)).await?;
        ana.shows(r#"{"ev":"state","connected":true,"admin":false,"down":false,"members":["Ana","Bea","Cleo"],"loading":["Bea"],"notWaited":[],…"#).await?;
        ana.posts(r#"{"type":"wait","names":["Bea"],"progress":{"Bea":0}}"#).await?;
        ana.sees(r#"{"type":"wait","names":["Bea"],"mine":false,"progress":{"Bea":0}}"#).await?;
        cleo.sees(r#"{"type":"wait","names":["Bea"],"mine":false,"progress":{"Bea":0}}"#).await?;
        bea.sees(r#"{"type":"wait","names":["toi"],"mine":true,"progress":{"toi":0}}"#).await?;
        for person in [&ana, &cleo] {
            person.page.is("paused", |s| s.paused()).await?;
            // Not an action of theirs.
            person.tap.posts().never(r#"{"type":"pause",…"#)?;
        }
        // Not even the host's unforced `sync` moves Bea meanwhile.
        room.wait(1500).await;

        room.step("Bea's video goes on");
        bea.page.stall(false);
        bea.posts(&format!(r#"{{"type":"buffer","on":false,"hash":"{FILM}"}}"#)).await?;
        let go = format!(r#""type":"go","paused":false,"time":*,"hash":"{FILM}""#);
        ana.posts(&format!("{{{go}}}")).await?;
        ana.sees(&format!(r#"{{{go},"receivedAt":*}}"#)).await?;
        bea.sees(&format!(r#"{{{go},"from":"Ana","receivedAt":*}}"#)).await?;
        cleo.sees(&format!(r#"{{{go},"from":"Ana","receivedAt":*}}"#)).await?;
        for person in [&ana, &bea, &cleo] {
            person.page.is("playing", |s| !s.paused()).await?;
        }
        together(&[&ana, &bea, &cleo])?;
        ana.shows(r#"{"ev":"state",…"#).await?;
        room.wait(300).await;
        for person in [&ana, &bea, &cleo] {
            for kind in ["play", "pause", "seek"] {
                person.tap.posts().never(&format!(r#"{{"type":"{kind}",…"#))?;
            }
        }
        Ok(())
    }

    /// Where everyone has a clock they agree on where first, and then start at one moment. Nobody else ever hears of it.
    async fn everyone_starts_at_one_moment(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        room.step("Bea's video stops");
        bea.page.stall(true);
        ana.page.is("paused", |s| s.paused()).await?;
        room.step("Bea's video goes on");
        bea.page.stall(false);
        if [&ana, &bea].iter().any(|person| person.side != Side::Rs) {
            all_go_on(&[&ana, &bea]).await?;
            for person in [&ana, &bea] {
                for text in [person.tap.posts().ever("…"), person.tap.told().ever("…")].concat() {
                    if text.contains("rsClock") || text.contains("rs-clock") {
                        return Err(format!("{} should not meet {text}", person.name));
                    }
                }
            }
            return Ok(());
        }
        let about = |msg: &Msg| msg.get("id").map(js).ok_or("no id");
        let prepare = format!(r#"{{"type":"rs-clock","what":"prepare","id":*,"time":*,"hash":"{FILM}"}}"#);
        let id = about(&ana.posts(&prepare).await?)?;
        ana.hears(&format!(r#"{{"type":"rs-clock","what":"ready","id":{id},"time":*,"trip":*,"best":*,"from":"Bea"}}"#)).await?;
        let go = ana.posts(&format!(
            r#"{{"type":"go","paused":false,"time":*,"hash":"{FILM}","exact":true,"rsClock":{{"id":*,"lead":*,"trip":*}}}}"#
        )).await?;
        let id = about(go.obj("rsClock").ok_or("no clock")?)?;
        ana.hears(&format!(r#"{{"type":"rs-clock","what":"ack","id":{id},"from":"Bea"}}"#)).await?;
        for person in [&ana, &bea] {
            person.page.is("playing", |s| !s.paused()).await?;
        }
        together(&[&ana, &bea])
    }

    /// Three connections, three speeds: nobody starts before the slowest, and the names go away one by one.
    async fn several_load_at_their_own_speed(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        bea.page.script(|s| s.load_ms += 1500);
        cleo.page.script(|s| s.load_ms += 3500);
        room.step("Ana opens a film");
        ana.page.go(FILM);
        ana.posts(r#"{"type":"wait","names":["Ana","Bea","Cleo"],"progress":{"Ana":0,"Bea":0,"Cleo":0}}"#).await?;
        ana.sees(r#"{"type":"wait","names":["toi","Bea","Cleo"],"mine":true,"progress":{"toi":0,"Bea":0,"Cleo":0}}"#).await?;
        bea.sees(r#"{"type":"wait","names":["Ana","toi","Cleo"],"mine":true,"progress":{"Ana":0,"toi":0,"Cleo":0}}"#).await?;

        ana.posts(r#"{"type":"wait","names":["Bea","Cleo"],"progress":{"Bea":0,"Cleo":0}}"#).await?;
        cleo.sees(r#"{"type":"wait","names":["Bea","toi"],"mine":true,"progress":{"Bea":0,"toi":0}}"#).await?;
        ana.page.is("waiting", |s| s.is_playing_something() && s.paused()).await?;

        ana.posts(r#"{"type":"wait","names":["Cleo"],"progress":{"Cleo":0}}"#).await?;
        bea.sees(r#"{"type":"wait","names":["Cleo"],"mine":false,"progress":{"Cleo":0}}"#).await?;
        for person in [&ana, &bea] {
            person.page.is("waiting", |s| s.is_playing_something() && s.paused()).await?;
        }
        ana.tap.posts().never(r#"{"type":"go",…"#)?;
        // What the host loads is its own affair: nobody hears it as `buffer`.
        ana.tap.posts().never(r#"{"type":"buffer",…"#)?;

        all_go_on(&[&ana, &bea, &cleo]).await
    }

    /// Whoever is already paused for someone else is not waited for, even if their own data stops too.
    async fn out_of_data_while_waiting(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        watch(&room, &[&ana, &bea, &cleo], FILM).await?;
        room.step("Cleo's video stops");
        cleo.page.stall(true);
        ana.posts(r#"{"type":"wait","names":["Cleo"],"progress":{"Cleo":0}}"#).await?;
        for person in [&ana, &bea] {
            person.page.is("waiting", |s| s.paused()).await?;
        }
        room.step("Ana's and Bea's too");
        ana.page.stall(true);
        bea.page.stall(true);
        room.wait(2000).await;
        bea.tap.posts().never(r#"{"type":"buffer",…"#)?;
        ana.tap.posts().never(r#"{"type":"wait",…"#)?;
        ana.page.stall(false);
        bea.page.stall(false);

        room.step("Cleo's goes on");
        cleo.page.stall(false);
        all_go_on(&[&ana, &bea, &cleo]).await
    }

    /// It is the host's own video that stops, and nothing pauses that one. What the host answers to somebody who arrives then
    /// starts nobody, also once the host's video goes on and it is a guest's that still loads.
    async fn the_host_runs_out_of_data(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        room.step("Ana's video stops");
        ana.page.stall(true);
        ana.posts(r#"{"type":"wait","names":["Ana"],"progress":{"Ana":0}}"#).await?;
        bea.sees(r#"{"type":"wait","names":["Ana"],"mine":false,"progress":{"Ana":0}}"#).await?;
        bea.page.is("paused", |s| s.paused()).await?;

        // The original says that its player plays, which is true. They play on without Ana, and are taken back again and again.
        let still_waits = |person: &Person| {
            if ana.side == Side::Cs || person.page.script(|s| s.paused()) { Ok(()) }
            else { Err(format!("{} plays while they wait for Ana", person.name)) }
        };
        let cleo = room.enter("Cleo").await?;
        still_waits(&bea)?;
        // While Cleo's video loads they are told to wait once more.
        cleo.page.is("at the film", |s| s.location() == FILM && s.is_playing_something()).await?;
        room.wait(500).await;
        still_waits(&bea)?;
        still_waits(&cleo)?;

        let dora = room.prepare("Dora").await?;
        dora.page.script(|s| s.load_ms += 2500);
        dora.join(&room.place);
        ana.posts(r#"{"type":"wait","names":["Ana","Dora"],…"#).await?;
        room.step("Ana's video goes on, and Dora's still loads");
        ana.page.stall(false);
        // From here on it is Ana's own player that is paused.
        ana.sees(r#"{"type":"wait","names":["Dora"],"mine":false,"progress":{"Dora":0}}"#).await?;
        for person in [&ana, &bea, &cleo] {
            person.page.is("waiting", |s| s.paused()).await?;
        }
        bea.page.send(Msg::typed("need-sync"));
        ana.posts(&format!(r#"{{"hash":"{FILM}","paused":true,"time":*,"length":*,"type":"sync","force":true}}"#)).await?;
        all_go_on(&[&ana, &bea, &cleo, &dora]).await
    }

    /// Stremio Web makes a reserve before it goes on: everyone sees how far it is, and all start from its place.
    async fn stremio_web_makes_a_reserve(room) {
        reserve(&room, Shell::Web).await
    }

    /// Our mpv makes the same reserve, even with an original host.
    async fn mpv_makes_a_reserve(room) {
        reserve(&room, Shell::Five).await
    }

    /// The host can stop waiting for someone, and start again.
    async fn host_stops_waiting_for_someone(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        watch(&room, &[&ana, &bea, &cleo], FILM).await?;
        room.step("Bea's video stops");
        bea.page.stall(true);
        cleo.sees(r#"{"type":"wait","names":["Bea"],…"#).await?;

        room.step("Ana does not want to wait for Bea");
        ana.toggle_dont_wait("Bea");
        ana.shows(r#"{"ev":"state","connected":true,"admin":false,"down":false,"members":*,"loading":["Bea"],"notWaited":["Bea"],…"#).await?;
        ana.posts(r#"{"type":"go","paused":false,…"#).await?;
        for person in [&ana, &cleo] {
            person.page.is("playing", |s| !s.paused()).await?;
        }

        room.step("Bea's video goes on, then stops again");
        bea.page.stall(false);
        bea.posts(r#"{"type":"buffer","on":false,…"#).await?;
        room.wait(300).await;
        bea.page.stall(true);
        bea.posts(r#"{"type":"buffer","on":true,…"#).await?;
        room.wait(1000).await;
        ana.tap.posts().never(r#"{"type":"wait",…"#)?;
        ana.page.is("playing", |s| !s.paused()).await?;

        room.step("Ana wants to wait for Bea again");
        ana.toggle_dont_wait("Bea");
        ana.shows(r#"{"ev":"state","connected":true,"admin":false,"down":false,"members":*,"loading":["Bea"],"notWaited":[],…"#).await?;
        ana.posts(r#"{"type":"wait","names":["Bea"],"progress":{"Bea":0}}"#).await?;
        cleo.page.is("paused", |s| s.paused()).await?;
        bea.page.stall(false);
        cleo.page.is("playing", |s| !s.paused()).await?;

        room.step("only the host can, and not for itself");
        bea.toggle_dont_wait("Cleo");
        ana.toggle_dont_wait("Ana");
        room.wait(500).await;
        for person in [&ana, &bea] {
            person.app.never(r#"{"ev":"state",…"#)?;
        }
        Ok(())
    }

    /// Someone's program ends while everyone waits for them. The relay notices within a minute or so, says so, and
    /// everyone goes on.
    async fn someone_vanishes_while_loading(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        watch(&room, &[&ana, &bea, &cleo], FILM).await?;
        bea.page.stall(true);
        cleo.sees(r#"{"type":"wait","names":["Bea"],…"#).await?;
        cleo.page.is("paused", |s| s.paused()).await?;
        room.step("Bea's program ends");
        bea.leave().await;
        let left = r#"{"type":"presence","event":"leave","who":"Bea","members":["Ana","Cleo"]}"#;
        ana.tap.told().gets_within(Duration::from_secs(90), left).await?;
        cleo.hears(left).await?;
        for (person, host) in [(&ana, true), (&cleo, false)] {
            person.sees(&format!(r#"{{"type":"status","room":"WTTEST","connected":true,"members":["Ana","Cleo"],"admin":false,"host":{host}}}"#)).await?;
            person.sees(r#"{"type":"toast","text":"Bea est parti"}"#).await?;
            person.shows(r#"{"ev":"state","connected":true,"admin":false,"down":false,"members":["Ana","Cleo"],"loading":[],"notWaited":[],"shells":{"Ana":"4","Cleo":"4"}}"#).await?;
        }
        ana.posts(r#"{"type":"go","paused":false,…"#).await?;
        cleo.page.is("playing", |s| !s.paused()).await
    }
}

/// The host, who comes first, says `go`, and everyone is level again. Whoever was waited for never paused, so that their
/// video plays says nothing: they are still behind until their page has heard the `go`.
async fn all_go_on(everyone: &[&Arc<Person>]) -> super::Outcome {
    let go = r#"{"type":"go",…"#;
    everyone[0].posts(go).await?;
    for person in everyone {
        person.sees(go).await?;
        person
            .page
            .is("playing", |s| s.is_playing_something() && !s.paused())
            .await
            .map_err(|e| format!("{}: {e}", person.name))?;
    }
    together(everyone)
}

async fn reserve(room: &super::Room, shell: Shell) -> super::Outcome {
    let [ana, bea] = room
        .gather([Who::new("Ana").on(Shell::Five), Who::new("Bea").on(shell)])
        .await?;
    watch(room, &[&ana, &bea], FILM_V5).await?;
    room.step("Bea's video stops");
    let ids = format!(r#""hash":"{FILM_KEY}","v5":"{FILM_V5}""#);
    bea.page.ahead(0.0);
    bea.page.stall(true);
    ana.sees(r#"{"type":"wait","names":["Bea"],"mine":false,"progress":{"Bea":0}}"#)
        .await?;
    bea.sees(r#"{"type":"wait","names":["toi"],"mine":true,"progress":{"toi":0}}"#)
        .await?;

    room.step("half of the reserve is there");
    bea.page.ahead(1500.0);
    bea.page.stall(false);
    if bea.side == Side::Cs && shell == Shell::Five {
        // The original goes on as soon as mpv does.
        bea.posts(&format!(r#"{{"type":"buffer","on":false,{ids}}}"#))
            .await?;
        ana.posts(r#"{"type":"go",…"#).await?;
        return Ok(());
    }
    bea.posts(&format!(
        r#"{{"type":"buffer","on":true,"progress":50,{ids}}}"#
    ))
    .await?;
    ana.posts(r#"{"type":"wait","names":["Bea"],"progress":{"Bea":50}}"#)
        .await?;
    ana.sees(r#"{"type":"wait","names":["Bea"],"mine":false,"progress":{"Bea":50}}"#)
        .await?;
    bea.sees(r#"{"type":"wait","names":["toi"],"mine":true,"progress":{"toi":50}}"#)
        .await?;

    room.step("the reserve is there");
    bea.page.ahead(3500.0);
    let done = bea
        .posts(&format!(r#"{{"type":"buffer","on":false,"time":*,{ids}}}"#))
        .await?;
    let time = done.get("time").map(crate::text::js).unwrap_or_default();
    let go =
        format!(r#""type":"go","paused":false,"time":{time},"hash":"{FILM_KEY}","exact":true"#);
    ana.posts(&format!("{{{go}}}")).await?;
    ana.sees(&format!(r#"{{{go},"receivedAt":*}}"#)).await?;
    bea.sees(&format!(r#"{{{go},"from":"Ana","receivedAt":*}}"#))
        .await?;
    for person in [&ana, &bea] {
        person.page.is("playing", |s| !s.paused()).await?;
    }
    let gap = ana.page.script(|s| s.time()) - bea.page.script(|s| s.time());
    if gap.abs() > 350.0 {
        return Err(format!(
            "`exact` should leave them within 300 ms, not {gap}"
        ));
    }
    Ok(())
}
