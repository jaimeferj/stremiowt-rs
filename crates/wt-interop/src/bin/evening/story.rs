//! What two people do in one evening, and what both of their pages have to show after each act.

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::{Instant, sleep};
use wt_interop::log::{Book, Outcome};
use wt_interop::script::{SEEK_EPS_SYNC, Script};
use wt_interop::whole::{Bus, FILM, PATIENCE, Person, Running, only_made_up_network};
use wt_protocol::Msg;

const HOUR: f64 = 3_600_000.0;

pub fn main() -> ExitCode {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let book = Arc::new(Book::new());
    let result = runtime.block_on(async {
        tokio::select! {
            result = evening(&book) => result,
            // The first process of a sandbox is not ended by this on its own.
            _ = tokio::signal::ctrl_c() => Err("stopped".to_owned()),
        }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            println!(
                "{}\nFAIL  {why}\n      again: interop/evening.sh",
                book.text()
            );
            ExitCode::FAILURE
        }
    }
}

async fn evening(book: &Arc<Book>) -> Outcome {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [program, dir] = &args[..] else {
        return Err("needs the program and a folder".to_owned());
    };
    only_made_up_network()?;
    let dir = Path::new(dir);
    let bus = Bus::start(dir)?;
    let person = |name| Person::new(name, dir, Path::new(program), &bus.address, book);
    let (ana, bea) = (person("Ana")?, person("Bea")?);
    let result = story(&ana, &bea, book).await;
    if result.is_err() {
        for person in [&ana, &bea] {
            book.write(&person.wrote());
        }
    }
    result
}

async fn story(ana: &Person, bea: &Person, book: &Book) -> Outcome {
    let anas = act(book, "Ana starts the program", async {
        let mut anas = ana.starts("").await?;
        anas.panel().await?;
        Ok(anas)
    });
    let anas = anas.await?;

    let beas = act(book, "Bea joins Ana's room with the invite", async {
        let said = ana.tells("host --lan").await?;
        let invite = said.split_whitespace().find(|word| word.starts_with("WT-"));
        let invite = invite.ok_or(format!("no invite in: {said}"))?;
        let beas = bea.starts(&format!("join {invite}")).await?;
        for (page, host) in [(&anas.page, true), (&beas.page, false)] {
            let both = format!(
                r#"{{"type":"status","room":*,"connected":true,"members":["Ana","Bea"],"admin":*,"host":{host}}}"#
            );
            page.heard().gets_within(PATIENCE, &both).await?;
        }
        Ok(beas)
    });
    let beas = beas.await?;

    let film = act(book, "Ana opens a film, and Bea sees it too", async {
        anas.page.go(FILM);
        let watches = |s: &Script| s.location() == FILM && plays_after(s, 0.0);
        both(&anas, &beas, "watching it", watches).await
    });
    film.await?;

    // Bea does the next three. If one of the host's got lost, their next sync would repair it, and nobody would notice.
    let pause = act(book, "Bea pauses", async {
        beas.page.pause();
        let paused = |s: &Script| s.is_playing_something() && s.paused();
        both(&anas, &beas, "paused", paused).await?;
        Ok(beas.page.script(|s| s.time()))
    });
    let paused_at = pause.await?;

    let play = act(book, "Bea goes on", async {
        beas.page.play();
        let goes_on = |s: &Script| plays_after(s, paused_at);
        both(&anas, &beas, "playing again", goes_on).await
    });
    play.await?;

    let jump = act(book, "Bea jumps", async {
        beas.page.seek(HOUR);
        both(&anas, &beas, "past the hour", |s| plays_after(s, HOUR)).await
    });
    jump.await?;

    let leave = act(book, "Bea leaves, and closes Stremio", async {
        let button = Msg::typed("panel").with("action", "leave");
        beas.page.send(button);
        // In a room, the program would wait for Stremio to come back.
        let left = |status: &Msg| status.str("place") == Some("start");
        bea.says("that there is no room", left).await?;
        beas.closes_stremio().await
    });
    leave.await?;

    let end = act(book, "Ana still watches, and ends the program", async {
        let now = anas.page.script(|s| s.time());
        let still = |s: &Script| plays_after(s, now);
        anas.page.is("still playing", still).await?;
        anas.ends().await
    });
    end.await
}

async fn act<T>(book: &Book, what: &str, act: impl Future<Output = Outcome<T>>) -> Outcome<T> {
    book.step(what);
    let began = Instant::now();
    let result = act.await.map_err(|why| format!("{what}: {why}"))?;
    println!("ok    {what}, {:.1} s", began.elapsed().as_secs_f64());
    Ok(result)
}

/// For half a second, so that it is not only about to.
fn plays_after(script: &Script, time: f64) -> bool {
    script.is_playing_something() && !script.paused() && script.time() > time + 500.0
}

/// Waits until both pages are like this at the same moment, and as near in the film as the room keeps them. Not while one of
/// them still loads: then the room pauses the other one by itself, which looks like the pause of a person.
async fn both(
    ana: &Running,
    bea: &Running,
    what: &str,
    is_it: impl Fn(&Script) -> bool,
) -> Outcome {
    let until = Instant::now() + PATIENCE;
    loop {
        let look = |a: &mut Script, b: &mut Script| {
            let near = (a.time() - b.time()).abs() < SEEK_EPS_SYNC + 100.0;
            let calm = a.waits_for_nobody() && b.waits_for_nobody();
            let shows = format!("Ana's {}, Bea's {}", shows(a), shows(b));
            (is_it(a) && is_it(b) && near && calm, shows)
        };
        let (good, shows) = ana.page.script(|a| bea.page.script(|b| look(a, b)));
        if good {
            return Ok(());
        }
        if Instant::now() > until {
            return Err(format!("never both {what}. The pages: {shows}"));
        }
        sleep(Duration::from_millis(20)).await;
    }
}

fn shows(script: &Script) -> String {
    let paused = if script.paused() { "paused" } else { "playing" };
    let calm = if script.waits_for_nobody() {
        ""
    } else {
        ", in a wait"
    };
    format!(
        "{paused} at {:.0} ms on {}{calm}",
        script.time(),
        script.location()
    )
}
