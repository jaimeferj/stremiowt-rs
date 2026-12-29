//! One person with the original's program, for a room with our whole program and the real Stremio. `interop/native/proof.sh`
//! starts it, without a network.
//!
//!   original host|guest NAME ROOM RELAY LENGTH DIR
//!
//! RELAY is where a guest reaches the relay on this computer; a host starts its own and says where it is (`0` here). LENGTH is
//! the film's, in milliseconds. Orders come on stdin and what happens goes to stdout, one JSON object per line each way:
//!
//!   {"do":"join"} go{hash} pause play seek{time} chat{text} page-chat{text} controls{on}
//!   {"at":ms,"log":"NAME relay ->","text":"…"}               a line of one of the logs
//!   {"at":ms,"paused":…,"time":ms,"hash":"…"}                the player, ten times a second (`time` is null without a film)

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use wt_interop::log::{Book, Outcome};
use wt_interop::mocks::Mocks;
use wt_interop::page::unix_ms;
use wt_interop::person::{Person, Place, Side, Tools, Who};
use wt_interop::script::Shell;
use wt_interop::text::js;
use wt_protocol::{Msg, Value, json};

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::from(2)
        }
    }
}

fn tell(msg: Msg) {
    println!("{}", js(&msg.into()));
}

async fn run() -> Outcome {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [kind, name, room, relay, length, dir] = &args[..] else {
        return Err("usage: original host|guest NAME ROOM RELAY LENGTH DIR".to_owned());
    };
    let number = |text: &str| text.parse::<u32>().map_err(|e| format!("{text}: {e}"));
    let (relay, length) = (number(relay)? as u16, number(length)?);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../interop/out");
    let out = out
        .canonicalize()
        .map_err(|e| format!("interop/out: {e}"))?;
    Tools::xdg_open(&out.join("bin")).map_err(|e| e.to_string())?;
    let book = Arc::new(Book::live(Box::new(|log, text| {
        tell(
            Msg::new()
                .with("at", unix_ms())
                .with("log", log)
                .with("text", text),
        );
    })));
    let mocks = Mocks::start(&book).await?;
    let place = Place {
        room: room.clone(),
        dir: dir.into(),
        mocks: mocks.port,
        tools: Tools {
            dotnet: std::env::var_os("DOTNET")
                .ok_or("DOTNET is not set")?
                .into(),
            program: out.join("session/session.dll"),
            bin: out.join("bin"),
            dir: dir.into(),
        },
        book,
    };
    // A guest is in a room of our program.
    let relay = (kind == "guest").then_some((Side::Rs, relay));
    let who = Who::new(name).on(Shell::Five);
    let person = Person::start(&place, who, Side::Cs, relay).await?;
    person.page.script(|s| {
        s.length = length.into();
        // As long as the real one needs, about.
        s.load_ms = 500;
        s.local_files = true;
    });
    tell(Msg::new().with("relay", i64::from(person.relay)));

    let page = person.page.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let (hash, time, paused) = page.script(|s| {
                let time = s.is_playing_something().then(|| s.time());
                (s.location().to_owned(), time, s.paused())
            });
            tell(
                Msg::new()
                    .with("at", unix_ms())
                    .with("paused", paused)
                    .with("time", time)
                    .with("hash", hash),
            );
        }
    });

    let mut orders = BufReader::new(tokio::io::stdin()).lines();
    while let Ok(Some(line)) = orders.next_line().await {
        let order = json::parse_msg(&line).ok().flatten();
        let order = order.ok_or(format!("not an order: {line}"))?;
        let text = |key| order.str(key).unwrap_or_default();
        match text("do") {
            "join" => person.join(&place),
            "go" => person.page.go(text("hash")),
            "pause" => person.page.pause(),
            "play" => person.page.play(),
            "seek" => match order.get("time") {
                Some(Value::Int(to)) => person.page.seek(*to as f64),
                _ => return Err(format!("no whole time: {line}")),
            },
            "chat" => person.chat(text("text"), None),
            "page-chat" => person.page.chat(text("text")),
            "controls" => person.host_controls(order.get("on") == Some(&Value::Bool(true))),
            _ => return Err(format!("not an order: {line}")),
        }
    }
    let faults = person.faults();
    person.leave().await;
    for fault in &faults {
        tell(Msg::new().with("fault", fault));
    }
    Ok(())
}
