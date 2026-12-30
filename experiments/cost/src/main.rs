//! The parts of the app that exist so far, hosting a room on the local network, with or without what a direct
//! connection adds: only to compare size, memory and idle CPU time. It is never the app.
//!
//!   wt-cost <data dir>                                                      a room; with `direct`, also a door
//!   wt-cost <data dir> --free                                               with iroh's free meeting servers
//!   wt-cost <data dir> <meeting server url> <its UDP port> <its certificate>
//!
//! With `WT_COST_TICKET` it is somebody who goes to that door, and every 15 s they say something, as in a quiet room.

use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::mpsc;
use wt_i18n::Texts;
use wt_invite::HostOptions;
use wt_ports::{Page, PageError, PageEvent};
use wt_protocol::Value;
use wt_roulette::{Roulette, RouletteConfig};
use wt_session::{Session, SessionConfig};

type Error = Box<dyn std::error::Error + Send + Sync>;

struct NoPage;

#[async_trait]
impl Page for NoPage {
    async fn eval(&self, _: &str) -> Result<Value, PageError> {
        Err(PageError::Detached)
    }
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data_dir: std::path::PathBuf = args.first().ok_or("which data directory?")?.into();
    let texts = Texts::for_user(None);
    // Read from the arguments, so the compiler can't leave the tunnel out.
    let room = wt_invite::host(HostOptions {
        lan: !args.iter().any(|a| a == "--tunnel"),
        port: 0,
        data_dir: data_dir.clone(),
    })
    .await?;
    let (to_session, page_events) = mpsc::unbounded_channel();
    to_session.send(PageEvent::Attached)?;
    let (_session, mut events) = Session::start(
        SessionConfig {
            server: Some(room.local_server.clone()),
            streams: None,
            room: room.invite.room.clone(),
            name: "host".into(),
            relay: Some(room.relay.clone()),
            client_id: None,
            texts: texts.clone(),
            gif_server: None,
            streaming_server: "http://127.0.0.1:1".into(),
        },
        Arc::new(NoPage),
        page_events,
        Roulette::factory(RouletteConfig {
            data_dir,
            catalog: "http://127.0.0.1:1".into(),
            texts,
            open_url: Arc::new(|_| {}),
        }),
    );
    #[cfg(feature = "direct")]
    let _door = direct::start(&args[1..]).await?;
    println!("ready");
    while events.recv().await.is_some() {}
    Ok(())
}

/// What `wt-app` will do with `wt-direct`: a door for the others and a way to somebody else's.
#[cfg(feature = "direct")]
mod direct {
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::sync::Mutex;
    use wt_direct::{Door, MeetingServer, Settings, reach};
    use wt_ports::BoxStream;
    use wt_protocol::json;

    /// As often as the fast protocol says something when there is nothing to say.
    const BEAT: Duration = Duration::from_secs(15);

    pub async fn start(args: &[String]) -> Result<Option<Door>, super::Error> {
        let mut settings = Settings::default();
        if !args.iter().any(|a| a == "--free") {
            settings.meeting_servers.clear();
        }
        if let [url, udp, certificate, ..] = args {
            let mut server = MeetingServer::new(url).ok_or("no address of a meeting server")?;
            server.udp_port = udp.parse()?;
            server.certificate = Some(std::fs::read(certificate)?);
            settings.meeting_servers = vec![server];
        }
        if let Ok(ticket) = std::env::var("WT_COST_TICKET") {
            let ticket = json::parse_msg(&ticket)?.ok_or("what kind of ticket is that?")?;
            let reached = reach(&ticket, &settings, false).ok_or("a ticket that leads nowhere")?;
            let mut streams = reached.streams;
            tokio::spawn(async move {
                while let Some(mut stream) = streams.recv().await {
                    println!("connected");
                    while stream.write_all(b"b").await.is_ok() && stream.read_u8().await.is_ok() {
                        tokio::time::sleep(BEAT).await;
                    }
                    println!("lost");
                }
            });
            return Ok(None);
        }
        let inside = Arc::new(Mutex::new(0));
        let serve = move |stream| {
            tokio::spawn(answer(stream, inside.clone()));
        };
        let door = Door::open(&settings, serve, |_| ());
        let door = door.await?;
        println!("ticket {}", json::write_msg(&door.ticket())?);
        Ok(Some(door))
    }

    async fn answer(mut stream: BoxStream, inside: Arc<Mutex<usize>>) {
        *inside.lock().await += 1;
        println!("inside: {}", inside.lock().await);
        while let Ok(beat) = stream.read_u8().await {
            if stream.write_all(&[beat]).await.is_err() {
                break;
            }
        }
        *inside.lock().await -= 1;
        println!("inside: {}", inside.lock().await);
    }
}
