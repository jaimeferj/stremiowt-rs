//! The parts of the app that exist so far, hosting a room on the local network, with or without what a direct
//! connection adds: only to compare size, memory and idle CPU time. It is never the app.
//!
//!   wt-cost <data dir> [<meeting server url> <its UDP port> <its certificate>]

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
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data_dir: std::path::PathBuf = args.first().ok_or("which data directory?")?.into();
    let texts = Texts::for_user(None);
    // Read from the arguments, so the compiler can't leave the tunnel out.
    let room = wt_invite::host(HostOptions { lan: !args.iter().any(|a| a == "--tunnel"), port: 0, data_dir: data_dir.clone() }).await?;
    let (to_session, page_events) = mpsc::unbounded_channel();
    to_session.send(PageEvent::Attached)?;
    let (_session, mut events) = Session::start(
        SessionConfig {
            server: room.local_server.clone(),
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
    #[cfg(feature = "meeting")]
    let _meeting = meeting::start().await?;
    #[cfg(feature = "direct")]
    let _endpoint = direct::start(&args[1..]).await?;
    println!("ready");
    while events.recv().await.is_some() {}
    Ok(())
}

#[cfg(feature = "direct")]
mod direct {
    use iroh::endpoint::{Connection, presets};
    use iroh::tls::CaTlsConfig;
    use iroh::{Endpoint, EndpointAddr, PublicKey, RelayConfig, RelayMap, RelayMode, RelayUrl};
    use iroh_relay::RelayQuicConfig;

    const ALPN: &[u8] = b"wt-cost/1";

    pub async fn start(args: &[String]) -> Result<Endpoint, super::Error> {
        let mut builder = Endpoint::builder(presets::Minimal).alpns(vec![ALPN.to_vec()]);
        if let [url, udp, cert, ..] = args {
            let relay = RelayConfig::new(url.parse::<RelayUrl>()?, Some(RelayQuicConfig::new(udp.parse()?)));
            builder = builder
                .relay_mode(RelayMode::Custom(RelayMap::from(relay)))
                .ca_tls_config(CaTlsConfig::custom_roots([std::fs::read(cert)?.into()]));
        } else {
            builder = builder.relay_mode(RelayMode::Disabled);
        }
        let endpoint = builder.bind().await?;
        println!("{} {:?}", endpoint.id(), endpoint.bound_sockets());
        // The guest's side too, so that both are in the program.
        if let Ok(host) = std::env::var("WT_COST_HOST") {
            let (id, addr) = host.split_once('@').ok_or("id@address")?;
            let addr = EndpointAddr::new(id.parse::<PublicKey>()?).with_ip_addr(addr.parse()?);
            let connection = endpoint.connect(addr, ALPN).await?;
            println!("connected");
            tokio::spawn(hold(connection));
        }
        let accepting = endpoint.clone();
        tokio::spawn(async move {
            while let Some(incoming) = accepting.accept().await {
                if let Ok(connection) = incoming.await {
                    println!("a guest is in");
                    tokio::spawn(hold(connection));
                }
            }
        });
        Ok(endpoint)
    }

    /// A guest who says nothing, over the one stream they would have.
    async fn hold(connection: Connection) {
        let stream = connection.open_bi().await;
        connection.closed().await;
        drop(stream);
    }
}

#[cfg(feature = "meeting")]
mod meeting {
    use iroh_relay::server::{RelayConfig, Server, ServerConfig};

    /// Plain HTTP on this machine only, for a tunnel to lead to.
    pub async fn start() -> Result<Server, super::Error> {
        let mut config = ServerConfig::default();
        config.relay = Some(RelayConfig::new((std::net::Ipv4Addr::LOCALHOST, 0)));
        Ok(Server::spawn(config).await?)
    }
}
