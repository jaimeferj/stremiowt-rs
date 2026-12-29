//! Opening, playing, pausing and seeking together.

use super::{FILM, FILM_KEY, FILM_V5, OTHER_FILM, scenarios, together, watch};
use crate::person::{Side, Who};
use crate::script::Shell;

scenarios! {
    /// The host opens a film: everyone's Stremio opens it, waits for the last one, and all play on together.
    async fn host_opens_a_film(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        room.step("Ana opens a film");
        // A host whose own player is not ready does not answer Bea's question below.
        bea.page.script(|s| s.load_ms += 600);
        ana.page.go(FILM);
        let open = format!(r#""type":"open","private":false,"hash":"{FILM}""#);
        ana.posts(&format!("{{{open}}}")).await?;
        bea.hears(&format!(r#"{{{open},"from":"Ana"}}"#)).await?;
        bea.sees(&format!(r#"{{{open},"from":"Ana","receivedAt":*}}"#)).await?;

        ana.posts(r#"{"type":"wait","names":["Bea"],"progress":{}}"#).await?;
        ana.sees(r#"{"type":"wait","names":["Bea"],"mine":false,"progress":{}}"#).await?;
        bea.hears(r#"{"type":"wait","names":["Bea"],"progress":{},"from":"Ana"}"#).await?;
        bea.sees(r#"{"type":"wait","names":["toi"],"mine":true,"progress":{}}"#).await?;

        let loading = format!(r#""type":"buffer","on":true,"progress":0,"hash":"{FILM}""#);
        bea.posts(&format!("{{{loading}}}")).await?;
        ana.hears(&format!(r#"{{{loading},"from":"Bea"}}"#)).await?;
        ana.posts(r#"{"type":"wait","names":["Ana","Bea"],"progress":{"Ana":0,"Bea":0}}"#).await?;
        // Their player is ready: whoever follows asks where the host is.
        bea.posts(r#"{"type":"need-sync"}"#).await?;
        let sync = format!(r#""hash":"{FILM}","paused":*,"time":*,"length":7200000,"type":"sync","force":true"#);
        ana.posts(&format!("{{{sync}}}")).await?;
        bea.sees(&format!(r#"{{{sync},"from":"Ana","receivedAt":*}}"#)).await?;
        bea.posts(&format!(r#"{{"type":"buffer","on":false,"hash":"{FILM}"}}"#)).await?;

        let go = format!(r#""type":"go","paused":false,"time":*,"hash":"{FILM}""#);
        ana.posts(&format!("{{{go}}}")).await?;
        ana.sees(&format!(r#"{{{go},"receivedAt":*}}"#)).await?;
        bea.sees(&format!(r#"{{{go},"from":"Ana","receivedAt":*}}"#)).await?;
        for person in [&ana, &bea] {
            person.page.is("playing", |s| s.is_playing_something() && !s.paused()).await?;
        }
        together(&[&ana, &bea])?;
        // Bea followed, so it was not Bea who opened it.
        bea.tap.posts().never(r#"{"type":"open",…"#)?;
        ana.tap.told().never(r#"{"type":"open",…"#)
    }

    /// A guest far away pauses, and later plays, while the host's regular `sync` is on its way to them. With our program that
    /// holds. The original's goes back to what the host said, until the next one.
    async fn a_guests_action_crosses_the_sync(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        bea.tap.far(300);
        let sync = |paused: bool| format!(r#""hash":"{FILM}","paused":{paused},"time":*,"length":7200000,"type":"sync","force":false"#);
        for paused in [true, false] {
            room.step(&format!("Bea's paused: {paused}, a moment after Ana's sync"));
            ana.posts(&format!("{{{}}}", sync(!paused))).await?;
            if paused { bea.page.pause() } else { bea.page.play() }
            bea.sees(&format!(r#"{{{},"from":"Ana","receivedAt":*}}"#, sync(!paused))).await?;
            // Long before the next one, which sets everyone right.
            room.wait(100).await;
            let expected = if bea.side == Side::Cs { !paused } else { paused };
            if bea.page.script(|s| s.paused()) != expected {
                return Err(format!("Bea is not at paused: {expected} after the sync"));
            }
            bea.sees(&format!(r#"{{{},"from":"Ana","receivedAt":*}}"#, sync(paused))).await?;
            for person in [&ana, &bea] {
                person.page.is(&format!("at paused: {paused}"), |s| s.paused() == paused).await?;
            }
        }
        together(&[&ana, &bea])
    }

    /// A guest opens a film: the host and the others follow, and the host waits for all but that guest.
    async fn guest_opens_a_film(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        room.step("Bea opens a film");
        bea.page.go(FILM);
        let open = format!(r#""type":"open","private":false,"hash":"{FILM}""#);
        bea.posts(&format!("{{{open}}}")).await?;
        ana.sees(&format!(r#"{{{open},"from":"Bea","receivedAt":*}}"#)).await?;
        cleo.sees(&format!(r#"{{{open},"from":"Bea","receivedAt":*}}"#)).await?;
        ana.posts(r#"{"type":"wait","names":["Ana","Cleo"],"progress":{}}"#).await?;
        ana.sees(r#"{"type":"wait","names":["toi","Cleo"],"mine":true,"progress":{}}"#).await?;
        cleo.sees(r#"{"type":"wait","names":["Ana","toi"],"mine":true,"progress":{}}"#).await?;
        bea.sees(r#"{"type":"wait","names":["Ana","Cleo"],"mine":false,"progress":{}}"#).await?;
        ana.posts(&format!(r#"{{"type":"go","paused":false,"time":*,"hash":"{FILM}"}}"#)).await?;
        for person in [&ana, &bea, &cleo] {
            person.page.is("playing", |s| s.is_playing_something() && !s.paused()).await?;
        }
        room.wait(1000).await;
        together(&[&ana, &bea, &cleo])?;
        for person in [&ana, &cleo] {
            person.tap.posts().never(r#"{"type":"open",…"#)?;
        }

        // The host then opens another: everyone leaves the first one.
        watch(&room, &[&ana, &bea, &cleo], OTHER_FILM).await
    }

    /// Whoever pauses, moves or plays, the others' players do the same and do not send it back.
    async fn everyone_plays_pauses_and_seeks(room) {
        let [ana, bea, cleo] = room.gather(["Ana", "Bea", "Cleo"]).await?;
        watch(&room, &[&ana, &bea, &cleo], FILM).await?;
        for (n, (who, others)) in
            [(&ana, [&bea, &cleo]), (&bea, [&ana, &cleo]), (&cleo, [&ana, &bea])].into_iter().enumerate()
        {
            let name = &who.name;
            // Whoever pauses while this is on its way plays on until the next one, 5 s later, also with the original.
            room.step("the host says where it is");
            let sync = format!(r#""hash":"{FILM}","paused":false,"time":*,"length":7200000,"type":"sync","force":false"#);
            ana.posts(&format!("{{{sync}}}")).await?;
            for guest in [&bea, &cleo] {
                guest.sees(&format!(r#"{{{sync},"from":"Ana","receivedAt":*}}"#)).await?;
            }
            let to = 600_000 * (n + 1);
            let steps = [
                ("pause", format!(r#""type":"pause","time":*,"hash":"{FILM}""#)),
                ("seek", format!(r#""type":"seek","time":{to},"paused":true,"hash":"{FILM}""#)),
                ("play", format!(r#""type":"play","time":{to},"hash":"{FILM}""#)),
            ];
            for (kind, msg) in steps {
                room.step(&format!("{name}: {kind}"));
                match kind {
                    "pause" => who.page.pause(),
                    "seek" => who.page.seek(to as f64),
                    _ => who.page.play(),
                }
                who.posts(&format!("{{{msg}}}")).await?;
                for other in others {
                    other.hears(&format!(r#"{{{msg},"from":"{name}"}}"#)).await?;
                    other.sees(&format!(r#"{{{msg},"from":"{name}","receivedAt":*}}"#)).await?;
                    let there = |s: &crate::script::Script| {
                        s.paused() == (kind != "play")
                            && (kind != "seek" || s.time() == to as f64)
                    };
                    other.page.is(&format!("doing {name}'s {kind}"), there).await?;
                }
                room.wait(700).await;
                together(&[&ana, &bea, &cleo])?;
                for other in others {
                    for kind in ["play", "pause", "seek", "open"] {
                        other.tap.posts().never(&format!(r#"{{"type":"{kind}",…"#))?;
                    }
                }
                // Nor does it come back to whoever did it.
                who.tap.told().never(&format!(r#"{{"type":"{kind}",…"#))?;
            }
        }
        Ok(())
    }

    /// Someone who arrives in the middle of a film asks for it and lands at the same place.
    async fn arriving_in_the_middle(room) {
        let [ana] = room.gather(["Ana"]).await?;
        watch(&room, &[&ana], FILM).await?;
        ana.page.seek(1_800_000.0);
        let bea = room.prepare("Bea").await?;
        bea.join(&room.place);
        bea.posts(r#"{"type":"need-sync"}"#).await?;
        ana.hears(r#"{"type":"need-sync","from":"Bea"}"#).await?;
        let sync = format!(r#""hash":"{FILM}","paused":false,"time":*,"length":7200000,"type":"sync","force":true"#);
        ana.posts(&format!("{{{sync}}}")).await?;
        bea.sees(&format!(r#"{{{sync},"from":"Ana","receivedAt":*}}"#)).await?;
        bea.page.is("on the film", |s| s.location() == FILM).await?;
        // A video that takes a while: Ana waits for Bea.
        ana.sees(r#"{"type":"wait","names":["Bea"],"mine":false,"progress":{"Bea":0}}"#).await?;
        ana.page.is("paused", |s| s.paused()).await?;
        ana.posts(&format!(r#"{{"type":"go","paused":false,"time":*,"hash":"{FILM}"}}"#)).await?;
        bea.page.is("playing", |s| s.is_playing_something() && !s.paused() && s.time() > 1_800_000.0).await?;
        room.wait(500).await;
        together(&[&ana, &bea])?;
        bea.tap.posts().never(r#"{"type":"open",…"#)
    }

    /// Someone who arrives while the film is paused finds it paused, and it stays so after waiting for them.
    async fn arriving_during_a_pause(room) {
        let [ana] = room.gather(["Ana"]).await?;
        watch(&room, &[&ana], FILM).await?;
        ana.page.pause();
        ana.page.seek(900_000.0);
        let bea = room.prepare("Bea").await?;
        bea.join(&room.place);
        bea.sees(&format!(
            r#"{{"hash":"{FILM}","paused":true,"time":900000,"length":7200000,"type":"sync","force":true,"from":"Ana","receivedAt":*}}"#
        )).await?;
        ana.sees(r#"{"type":"wait","names":["Bea"],…"#).await?;
        ana.posts(&format!(r#"{{"type":"go","paused":true,"time":900000,"hash":"{FILM}"}}"#)).await?;
        bea.page.is("paused at 15 min", |s| s.paused() && s.time() == 900_000.0).await?;
        room.wait(1000).await;
        ana.page.is("paused", |s| s.paused()).await?;
        bea.page.is("still paused", |s| s.paused()).await
    }

    /// Every 5 s the host says where it is. It corrects a player that is far off, and nobody is dragged back to a film
    /// they left.
    async fn host_keeps_everyone_in_step(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        let sync = format!(r#""hash":"{FILM}","paused":false,"time":*,"length":7200000,"type":"sync","force":false"#);

        room.step("Bea's player falls behind");
        bea.page.drift(-6000.0);
        ana.posts(&format!("{{{sync}}}")).await?;
        bea.sees(&format!(r#"{{{sync},"from":"Ana","receivedAt":*}}"#)).await?;
        room.wait(100).await;
        together(&[&ana, &bea])?;

        room.step("Bea's player falls a little behind");
        bea.page.drift(-1800.0);
        bea.sees(&format!(r#"{{{sync},"from":"Ana","receivedAt":*}}"#)).await?;
        room.wait(100).await;
        let behind = ana.page.script(|s| s.time()) - bea.page.script(|s| s.time());
        if !(1000.0..2500.0).contains(&behind) {
            return Err(format!("a small gap should be left alone, it is now {behind} ms"));
        }

        room.step("Bea looks at something else");
        bea.page.go("#/discover");
        ana.posts(&format!("{{{sync}}}")).await?;
        bea.sees(&format!(r#"{{{sync},"from":"Ana","receivedAt":*}}"#)).await?;
        room.wait(300).await;
        bea.page.is("where Bea went", |s| s.location() == "#/discover").await?;
        // Leaving the player is not an action of the room's either.
        ana.page.is("still playing", |s| s.is_playing_something() && !s.paused()).await?;

        room.step("Ana stops watching");
        ana.page.go("#/");
        room.wait(5500).await;
        ana.tap.posts().never(r#"{"hash":*,…"#)
    }

    /// A private link stays with whoever has it: the others get to the film's page and choose their own source.
    async fn a_private_link_is_not_shared(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        room.step("Ana opens a private link");
        ana.page.go("#/player/movie/tt0111161/tt0111161/my-secret-link");
        let open = format!(r#""type":"open","private":true,"hash":"{FILM_KEY}""#);
        ana.posts(&format!("{{{open}}}")).await?;
        bea.sees(&format!(r#"{{{open},"from":"Ana","receivedAt":*}}"#)).await?;
        bea.page.is("on the film's page", |s| s.location() == "#/detail/movie/tt0111161/tt0111161").await?;
        ana.sees(r#"{"type":"wait","names":["Bea"],…"#).await?;

        room.step("Bea chooses a source");
        bea.page.go("#/player/movie/tt0111161/tt0111161/another-secret");
        bea.posts(r#"{"type":"need-sync"}"#).await?;
        ana.posts(&format!(r#"{{"type":"go","paused":false,"time":*,"hash":"{FILM_KEY}"}}"#)).await?;
        for person in [&ana, &bea] {
            person.page.is("playing", |s| s.is_playing_something() && !s.paused()).await?;
        }
        bea.tap.posts().never(r#"{"type":"open",…"#)?;

        room.step("Bea pauses");
        bea.page.pause();
        ana.sees(&format!(r#"{{"type":"pause","time":*,"hash":"{FILM_KEY}","from":"Bea","receivedAt":*}}"#)).await?;
        ana.page.is("paused", |s| s.paused()).await?;
        for person in [&ana, &bea] {
            for text in person.tap.posts().ever("…") {
                if text.contains("secret") {
                    return Err(format!("{} told the room their link: {text}", person.name));
                }
            }
        }
        Ok(())
    }

    /// Stremio 5 and Stremio Web share a second address of the same video; Stremio 4 gets to the film's page.
    async fn one_film_in_three_stremios(room) {
        let [ana, bea, cleo] = room.gather([
            Who::new("Ana").on(Shell::Five),
            Who::new("Bea").on(Shell::Web),
            Who::new("Cleo"),
        ]).await?;
        room.step("Bea opens a film in Stremio Web");
        bea.page.go(FILM_V5);
        let ids = format!(r#""hash":"{FILM_KEY}","v5":"{FILM_V5}""#);
        bea.posts(&format!(r#"{{"type":"open","private":false,{ids}}}"#)).await?;
        for other in [&ana, &cleo] {
            other.sees(&format!(r#"{{"type":"open","private":false,{ids},"from":"Bea","receivedAt":*}}"#)).await?;
        }
        ana.page.is("on the same video", |s| s.location() == FILM_V5).await?;
        cleo.page.is("on the film's page", |s| s.location() == "#/detail/movie/tt0111161/tt0111161").await?;
        cleo.page.go(FILM);
        // The host's page says `v5` too, and `sync` takes it from there. `go` does not.
        ana.posts(&format!(r#"{{{ids},"paused":*,"time":*,"length":7200000,"type":"sync","force":*}}"#)).await?;
        ana.posts(&format!(r#"{{"type":"go","paused":false,"time":*,"hash":"{FILM_KEY}"}}"#)).await?;
        for person in [&ana, &bea, &cleo] {
            person.page.is("playing", |s| s.is_playing_something() && !s.paused()).await?;
        }

        room.wait(2000).await;
        room.step("Cleo pauses in Stremio 4");
        cleo.page.pause();
        for other in [&ana, &bea] {
            other.sees(&format!(r#"{{"type":"pause","time":*,"hash":"{FILM}","from":"Cleo","receivedAt":*}}"#)).await?;
            other.page.is("paused", |s| s.paused()).await?;
        }
        room.wait(1500).await;
        room.step("Ana moves in Stremio 5");
        ana.page.seek(300_000.0);
        for other in [&bea, &cleo] {
            other.sees(&format!(r#"{{"type":"seek","time":300000,"paused":true,{ids},"from":"Ana","receivedAt":*}}"#)).await?;
            other.page.is("at 5 min", |s| s.time() == 300_000.0).await?;
        }
        Ok(())
    }
}
