//! Nobody is left behind: everyone pauses while someone's video loads.

use std::time::Duration;

use super::{FILM, FILM_KEY, FILM_V5, scenarios, together, watch};
use crate::person::Who;
use crate::script::Shell;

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

    /// Several people at once, the host among them: everyone sees all the names, and it takes the last one to go on.
    async fn several_run_out_of_data(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        watch(&room, &[&ana, &bea, &cleo], FILM).await?;
        room.step("Cleo's and Ana's videos stop");
        cleo.page.stall(true);
        ana.page.stall(true);
        ana.posts(r#"{"type":"wait","names":["Ana","Cleo"],"progress":{"Ana":0,"Cleo":0}}"#).await?;
        ana.sees(r#"{"type":"wait","names":["toi","Cleo"],"mine":true,"progress":{"toi":0,"Cleo":0}}"#).await?;
        bea.sees(r#"{"type":"wait","names":["Ana","Cleo"],"mine":false,"progress":{"Ana":0,"Cleo":0}}"#).await?;
        // What the host loads is its own affair: nobody hears it as `buffer`.
        ana.tap.posts().never(r#"{"type":"buffer",…"#)?;

        room.step("Ana's goes on");
        ana.page.stall(false);
        ana.posts(r#"{"type":"wait","names":["Cleo"],"progress":{"Cleo":0}}"#).await?;
        ana.page.is("waiting for Cleo", |s| s.paused()).await?;
        room.wait(500).await;
        ana.tap.posts().never(r#"{"type":"go",…"#)?;

        room.step("Cleo's goes on");
        cleo.page.stall(false);
        ana.posts(r#"{"type":"go",…"#).await?;
        for person in [&ana, &bea, &cleo] {
            person.page.is("playing", |s| !s.paused()).await?;
        }
        together(&[&ana, &bea, &cleo])
    }

    /// Stremio Web makes a reserve before it goes on: everyone sees how far it is, and all start from its place.
    async fn stremio_web_makes_a_reserve(room) {
        let [ana, bea] = room.gather([Who::new("Ana").on(Shell::Five), Who::new("Bea").on(Shell::Web)]).await?;
        watch(&room, &[&ana, &bea], FILM_V5).await?;
        room.step("Bea's video stops");
        let ids = format!(r#""hash":"{FILM_KEY}","v5":"{FILM_V5}""#);
        bea.page.ahead(0.0);
        bea.page.stall(true);
        ana.sees(r#"{"type":"wait","names":["Bea"],"mine":false,"progress":{"Bea":0}}"#).await?;
        bea.sees(r#"{"type":"wait","names":["toi"],"mine":true,"progress":{"toi":0}}"#).await?;

        room.step("half of the reserve is there");
        bea.page.ahead(1500.0);
        bea.page.stall(false);
        bea.posts(&format!(r#"{{"type":"buffer","on":true,"progress":50,{ids}}}"#)).await?;
        ana.posts(r#"{"type":"wait","names":["Bea"],"progress":{"Bea":50}}"#).await?;
        ana.sees(r#"{"type":"wait","names":["Bea"],"mine":false,"progress":{"Bea":50}}"#).await?;
        bea.sees(r#"{"type":"wait","names":["toi"],"mine":true,"progress":{"toi":50}}"#).await?;

        room.step("the reserve is there");
        bea.page.ahead(3500.0);
        let done = bea.posts(&format!(r#"{{"type":"buffer","on":false,"time":*,{ids}}}"#)).await?;
        let time = done.get("time").map(crate::text::js).unwrap_or_default();
        let go = format!(r#""type":"go","paused":false,"time":{time},"hash":"{FILM_KEY}","exact":true"#);
        ana.posts(&format!("{{{go}}}")).await?;
        ana.sees(&format!(r#"{{{go},"receivedAt":*}}"#)).await?;
        bea.sees(&format!(r#"{{{go},"from":"Ana","receivedAt":*}}"#)).await?;
        for person in [&ana, &bea] {
            person.page.is("playing", |s| !s.paused()).await?;
        }
        let gap = ana.page.script(|s| s.time()) - bea.page.script(|s| s.time());
        if gap.abs() > 350.0 {
            return Err(format!("`exact` should leave them within 300 ms, not {gap}"));
        }
        Ok(())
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
