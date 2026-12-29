//! Host controls: off, everyone's actions reach everyone; on, only the host's do.

use std::sync::Arc;
use std::time::Duration;

use super::{FILM, OTHER_FILM, scenarios, watch};
use crate::log::Outcome;
use crate::person::{Person, Side};
use crate::room::Room;
use crate::script::Script;

const ACTIONS: [&str; 4] = ["pause", "seek", "play", "open"];

/// Nobody but `who` sent the room an action.
fn no_echo(others: &[&Arc<Person>]) -> Outcome {
    for other in others {
        for kind in ACTIONS {
            other
                .tap
                .posts()
                .never(&format!(r#"{{"type":"{kind}",…"#))?;
        }
    }
    Ok(())
}

/// With host controls off, what a guest does in their Stremio reaches the host's page, and the host's player follows
/// without sending it back. They were watching `from`; the guest ends by opening `to`.
pub async fn guest_is_followed(
    room: &Room,
    host: &Arc<Person>,
    guest: &Arc<Person>,
    from: &str,
    to: &str,
) -> Outcome {
    let name = &guest.name;
    for (kind, msg) in [
        (
            "pause",
            format!(r#""type":"pause","time":*,"hash":"{from}""#),
        ),
        (
            "seek",
            format!(r#""type":"seek","time":1200000,"paused":true,"hash":"{from}""#),
        ),
        (
            "play",
            format!(r#""type":"play","time":1200000,"hash":"{from}""#),
        ),
        (
            "open",
            format!(r#""type":"open","private":false,"hash":"{to}""#),
        ),
    ] {
        room.step(&format!("host controls are off, {name}: {kind}"));
        match kind {
            "pause" => guest.page.pause(),
            "seek" => guest.page.seek(1_200_000.0),
            "play" => guest.page.play(),
            _ => guest.page.go(to),
        }
        host.sees(&format!(r#"{{{msg},"from":"{name}","receivedAt":*}}"#))
            .await?;
        let (what, there) = (format!("following {name}'s {kind}"), to.to_owned());
        host.page
            .is(&what, move |s| match kind {
                "pause" => s.paused(),
                "seek" => s.paused() && s.time() == 1_200_000.0,
                "play" => !s.paused(),
                _ => s.location() == there,
            })
            .await?;
        if kind == "open" {
            host.posts(&format!(
                r#"{{"type":"go","paused":false,"time":*,"hash":"{to}"}}"#,
                to = msg_hash(&msg)
            ))
            .await?;
            for person in [host, guest] {
                person
                    .page
                    .is("playing the new film", |s| {
                        s.is_playing_something() && !s.paused()
                    })
                    .await?;
            }
        }
        room.wait(1000).await;
        no_echo(&[host])?;
        stays(guest, kind, |s| match kind {
            "pause" => s.paused(),
            "seek" => s.paused() && s.time() == 1_200_000.0,
            "play" => !s.paused() && s.time() >= 1_200_000.0,
            _ => !s.paused() && s.location() == to,
        })
        .await?;
    }
    Ok(())
}

/// What they did holds in their own player. The host's `sync` of every 5 s may have crossed it: then the original's guest goes
/// back to where the host was, but only until the next one. Ours does not. A new film is different: the `sync` can also be from
/// while the host waited for it.
async fn stays(guest: &Person, kind: &str, right: impl Fn(&Script) -> bool) -> Outcome {
    let syncs = r#"{"hash":*,"paused":*,"time":*,"length":*,"type":"sync",…"#;
    let undone = usize::from(guest.side == Side::Cs || kind == "open");
    for _ in 0..400 {
        let heard = guest.page.heard().all(syncs).len();
        tokio::time::sleep(Duration::from_millis(20)).await;
        if guest.page.script(|s| right(s)) {
            return Ok(());
        }
        if heard > undone {
            break;
        }
    }
    Err(format!(
        "{}'s own {kind} did not hold, not even after the host's next sync",
        guest.name
    ))
}

fn msg_hash(msg: &str) -> &str {
    msg.rsplit('"').nth(1).unwrap_or_default()
}

/// With host controls on, a guest's page keeps its actions to itself and goes back to where the host is. A client that sends
/// them all the same is not listened to.
pub async fn guest_is_ignored(
    room: &Room,
    host: &Arc<Person>,
    guest: &Arc<Person>,
    film: &str,
    other: &str,
) -> Outcome {
    let name = &guest.name;
    room.step(&format!("host controls are on, {name} pauses"));
    guest.page.pause();
    guest.posts(r#"{"type":"need-sync"}"#).await?;
    guest.sees(&format!(
        r#"{{"hash":"{film}","paused":false,"time":*,"length":7200000,"type":"sync","force":true,"from":"{}","receivedAt":*}}"#,
        host.name
    )).await?;
    guest.page.is("playing again", |s| !s.paused()).await?;

    room.step(&format!(
        "host controls are on, {name} opens something else"
    ));
    guest.page.go(other);
    guest
        .page
        .is("back on the host's film", |s| {
            s.location() == film && s.is_playing_something() && !s.paused()
        })
        .await?;
    room.wait(1000).await;
    no_echo(&[host, guest])?;

    room.step(&format!(
        "host controls are on, {name}'s page sends its actions all the same"
    ));
    for msg in [
        format!(r#"{{"type":"pause","time":5000,"hash":"{film}"}}"#),
        format!(r#"{{"type":"seek","time":5000,"paused":true,"hash":"{film}"}}"#),
        format!(r#"{{"type":"play","time":5000,"hash":"{film}"}}"#),
        format!(r#"{{"type":"open","private":false,"hash":"{other}"}}"#),
    ] {
        let sent = wt_protocol::json::parse_msg(&msg)
            .ok()
            .flatten()
            .unwrap_or_default();
        guest.page.send(sent);
        guest.posts(&msg).await?;
    }
    // Something the relay does let through, after them.
    guest.page.chat("ça ne marche pas");
    guest.posts(r#"{"type":"chat",…"#).await?;
    host.hears(r#"{"type":"chat",…"#).await?;
    room.wait(300).await;
    for kind in ACTIONS {
        host.tap.told().never(&format!(r#"{{"type":"{kind}",…"#))?;
        host.page
            .heard()
            .never(&format!(r#"{{"type":"{kind}",…"#))?;
    }
    host.page
        .is("still playing its film", |s| {
            s.location() == film && s.is_playing_something() && !s.paused() && s.time() > 5_500.0
        })
        .await
}

pub async fn switch(room: &Room, host: &Arc<Person>, guests: &[&Arc<Person>], on: bool) -> Outcome {
    room.step(&format!(
        "{} switches host controls {}",
        host.name,
        if on { "on" } else { "off" }
    ));
    host.host_controls(on);
    host.sees(&format!(r#"{{"type":"admin","on":{on},"isHost":true}}"#))
        .await?;
    host.posts(&format!(r#"{{"type":"admin","on":{on}}}"#))
        .await?;
    host.shows(&format!(
        r#"{{"ev":"state","connected":true,"admin":{on},…"#
    ))
    .await?;
    for guest in guests {
        guest
            .hears(&format!(
                r#"{{"type":"admin","on":{on},"from":"{}"}}"#,
                host.name
            ))
            .await?;
        guest
            .sees(&format!(r#"{{"type":"admin","on":{on},"isHost":false}}"#))
            .await?;
        guest.sees(&format!(r#"{{"type":"status","room":*,"connected":true,"members":*,"admin":{on},"host":false}}"#)).await?;
        guest
            .shows(&format!(
                r#"{{"ev":"state","connected":true,"admin":{on},…"#
            ))
            .await?;
    }
    Ok(())
}

scenarios! {
    /// Off at first, then on, off, on and off again: a guest's open, play, pause and seek count only while it is off.
    async fn host_controls_on_and_off(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        guest_is_followed(&room, &ana, &bea, FILM, OTHER_FILM).await?;
        for (film, other) in [(OTHER_FILM, FILM), (FILM, OTHER_FILM)] {
            switch(&room, &ana, &[&bea], true).await?;
            guest_is_ignored(&room, &ana, &bea, film, other).await?;
            switch(&room, &ana, &[&bea], false).await?;
            guest_is_followed(&room, &ana, &bea, film, other).await?;
        }
        Ok(())
    }

    /// While they are on, everyone still follows the host.
    async fn host_still_leads_with_host_controls(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        switch(&room, &ana, &[&bea], true).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        room.step("Ana pauses and moves");
        ana.page.pause();
        bea.page.is("paused", |s| s.paused()).await?;
        ana.page.seek(1_200_000.0);
        bea.page.is("at 20 min", |s| s.time() == 1_200_000.0).await?;
        ana.page.play();
        bea.page.is("playing", |s| !s.paused()).await?;
        room.wait(700).await;
        no_echo(&[&bea])?;
        watch(&room, &[&ana, &bea], OTHER_FILM).await?;

        room.step("Ana asks for what is already so");
        ana.host_controls(true);
        room.wait(500).await;
        ana.tap.posts().never(r#"{"type":"admin",…"#)
    }

    /// Someone who joins while they are on is told, and is held to them. Someone who joins after is not.
    async fn arriving_while_host_controls_are_on(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        switch(&room, &ana, &[&bea], true).await?;
        watch(&room, &[&ana, &bea], FILM).await?;
        let cleo = room.prepare("Cleo").await?;
        cleo.join(&room.place);
        ana.posts(r#"{"type":"admin","on":true}"#).await?;
        cleo.hears(r#"{"type":"admin","on":true,"from":"Ana"}"#).await?;
        cleo.sees(r#"{"type":"admin","on":true,"isHost":false}"#).await?;
        cleo.sees(r#"{"type":"status","room":"WTTEST","connected":true,"members":["Ana","Bea","Cleo"],"admin":true,"host":false}"#).await?;
        cleo.page.is("watching with them", |s| s.location() == FILM && s.is_playing_something() && !s.paused()).await?;
        room.wait(1500).await;
        // Bea hears it again; it changes nothing there.
        bea.hears(r#"{"type":"admin","on":true,"from":"Ana"}"#).await?;
        bea.page.heard().never(r#"{"type":"admin",…"#)?;
        guest_is_ignored(&room, &ana, &cleo, FILM, OTHER_FILM).await?;

        switch(&room, &ana, &[&bea, &cleo], false).await?;
        let dan = room.enter("Dan").await?;
        dan.tap.told().ever("…").iter().try_for_each(|text| {
            if text.contains(r#""type":"admin""#) { Err(format!("Dan was told {text}")) } else { Ok(()) }
        })?;
        dan.page.is("watching with them", |s| s.location() == FILM && s.is_playing_something() && !s.paused()).await?;
        room.wait(1500).await;
        guest_is_followed(&room, &ana, &dan, FILM, OTHER_FILM).await
    }
}
