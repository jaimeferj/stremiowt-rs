//! The crate, driven by lines of text: `interop/native/film.mjs` tells it what to do and reads what happened.
//! **Only for the sealed sandbox in `interop/native`**, where the Stremio it starts is not the user's.
//!
//! In: `presence`, `ours`, `start`, `streaming`, `reload`, `release`, `eval <number> <expression on one line>`.
//! Out: `<command> <what came back>`, and `event <event>`.

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
#[tokio::main]
async fn main() {
    use tokio::io::{AsyncBufReadExt, BufReader};
    use wt_i18n::Texts;
    use wt_ports::{Page, PageEvent};
    use wt_protocol::json;
    use wt_stremio::{Link, Stremio, ours_is_open};

    let sealed = std::env::var("T").is_ok_and(|t| std::env::var("HOME") == Ok(format!("{t}/home")));
    if !sealed || std::path::Path::new("/.flatpak-info").metadata().is_err() {
        eprintln!("only for interop/native/run.sh");
        std::process::exit(2);
    }
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let (link, mut events) = Link::open(&Texts::new("en")).await.unwrap();
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            match event {
                PageEvent::Attached => println!("event attached"),
                PageEvent::Detached { closed } => println!("event detached {closed}"),
                PageEvent::Message(msg) => {
                    println!("event message {}", json::write_msg(&msg).unwrap());
                }
            }
        }
    });
    let stremio = Stremio::find().await.expect("the app is in the sandbox");
    println!("found");
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let (command, rest) = line.split_once(' ').unwrap_or((&line, ""));
        match command {
            "presence" => println!("presence {:?}", stremio.presence().await),
            "ours" => println!("ours {:?}", ours_is_open()),
            "start" => println!("start {:?}", stremio.start(&link).await),
            "streaming" => println!("streaming {}", link.streaming_server()),
            "reload" => link.reload(),
            "release" => {
                link.release().await;
                println!("release done");
            }
            "eval" => {
                let (number, js) = rest.split_once(' ').unwrap();
                let (number, js, link) = (number.to_owned(), js.to_owned(), link.clone());
                tokio::spawn(async move {
                    match link.eval(&js).await {
                        Ok(value) => println!("eval {number} {}", json::write(&value).unwrap()),
                        Err(e) => println!("eval {number} !{e:?}"),
                    }
                });
            }
            _ => panic!("unknown command {command}"),
        }
    }
}
