//! The crate, driven by lines of text: `interop/native/film.mjs` and `interop/windows/stremio/link.mjs` tell it what to do and
//! read what happened. **Only for the sealed places those two run in**, where the Stremio it starts is not the user's.
//!
//! In: `start`, `streaming`, `reload`, `release`, `eval <number> <expression on one line>`; on Linux `presence` and `ours` too.
//! Once `host <name>` or `join <port of the relay> <name>`, for a room.
//! Out: `<command> <what came back>`, and `event <event>`.

#[tokio::main]
async fn main() {
    use std::sync::Arc;

    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::sync::mpsc;
    use wt_i18n::Texts;
    use wt_ports::{Page, PageEvent, RelayControl};
    use wt_protocol::json;
    use wt_relay::{Relay, RelayConfig};
    use wt_roulette::{Roulette, RouletteConfig};
    use wt_session::{Session, SessionConfig};
    #[cfg(target_os = "linux")]
    use wt_stremio::ours_is_open;
    use wt_stremio::{Link, Stremio};

    /// The real session, as the program starts it.
    fn enter(
        link: &Link,
        events: mpsc::UnboundedReceiver<PageEvent>,
        name: &str,
        port: u16,
        relay: Option<Arc<Relay>>,
    ) -> Session {
        let texts = Texts::new("en");
        let roulette = Roulette::factory(RouletteConfig {
            // Not there on Windows, where only one of these runs.
            data_dir: std::env::var_os("XDG_DATA_HOME").map_or_else(std::env::temp_dir, Into::into),
            catalog: "http://127.0.0.1:1".to_owned(),
            texts: texts.clone(),
            open_url: Arc::new(|_| {}),
        });
        let config = SessionConfig {
            server: Some(format!("http://127.0.0.1:{port}")),
            streams: None,
            room: "TEST12".to_owned(),
            name: name.to_owned(),
            relay: relay.map(|relay| relay as Arc<dyn RelayControl>),
            client_id: None,
            texts,
            gif_server: None,
            streaming_server: link.streaming_server(),
        };
        Session::start(config, Arc::new(link.clone()), events, roulette).0
    }

    // The image of interop/windows/stremio.sh has this folder, as Wine sees it.
    #[cfg(windows)]
    let sealed = std::path::Path::new(r"Z:\opt\webview2").is_dir();
    #[cfg(target_os = "linux")]
    let sealed = std::env::var("T").is_ok_and(|t| std::env::var("HOME") == Ok(format!("{t}/home")))
        && std::path::Path::new("/.flatpak-info").exists();
    if !sealed {
        eprintln!("only for interop/native/run.sh and interop/windows/stremio.sh");
        std::process::exit(2);
    }
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let (link, mut events) = Link::open(&Texts::new("en")).await.unwrap();
    let (for_session, page_events) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            match &event {
                PageEvent::Attached => println!("event attached"),
                PageEvent::Detached { closed } => println!("event detached {closed}"),
                PageEvent::Message(msg) => {
                    println!("event message {}", json::write_msg(msg).unwrap());
                }
            }
            let _ = for_session.send(event);
        }
    });
    let mut page_events = Some(page_events);
    let mut session = None;
    let stremio = Stremio::find().await.expect("the app is in the sandbox");
    println!("found");
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let (command, rest) = line.split_once(' ').unwrap_or((&line, ""));
        match command {
            #[cfg(target_os = "linux")]
            "presence" => println!("presence {:?}", stremio.presence().await),
            #[cfg(target_os = "linux")]
            "ours" => println!("ours {:?}", ours_is_open()),
            "start" => println!("start {:?}", stremio.start(&link).await),
            "streaming" => println!("streaming {}", link.streaming_server()),
            "reload" => link.reload(),
            "release" => {
                link.release().await;
                println!("release done");
            }
            "host" => {
                let config = RelayConfig {
                    port: 0,
                    ..RelayConfig::default()
                };
                let relay = Arc::new(Relay::start(config).await.unwrap());
                let port = relay.port();
                let events = page_events.take().expect("one room only");
                session = Some(enter(&link, events, rest, port, Some(relay)));
                println!("host {port}");
            }
            "join" => {
                let (port, name) = rest.split_once(' ').unwrap();
                let events = page_events.take().expect("one room only");
                session = Some(enter(&link, events, name, port.parse().unwrap(), None));
                println!("join {port}");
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
    drop(session);
}
