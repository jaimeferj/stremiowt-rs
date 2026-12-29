//! Measures what iroh does for issue #6: how long a direct connection takes, whether it really is direct, and what
//! happens when it can't be. Two sides: `host` prints a ticket and echoes, `guest` connects with it and measures.
//!
//! The ticket is short-lived and holds the host's addresses: only give it to the person who helps with the test.

use std::error::Error;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use iroh::endpoint::{Connection, PathEvent, PortmapperConfig, QuicTransportConfig, presets};
use iroh::{Endpoint, EndpointAddr, PublicKey, RelayMap, RelayMode, RelayUrl, TransportAddr, Watcher};
use iroh_relay::tls::CaTlsConfig;
use iroh_relay::{RelayConfig, RelayQuicConfig};
use serde::{Deserialize, Serialize};

type Result<T, E = Box<dyn Error + Send + Sync>> = std::result::Result<T, E>;

const ALPN: &[u8] = b"wt-direct-probe/1";
const PING_EVERY: Duration = Duration::from_millis(100);
const PING_SIZE: usize = 64;

const USAGE: &str = "\
wt-direct-probe host  [options]           print a ticket, wait for guests, echo what they send
wt-direct-probe guest <ticket> [options]  connect and measure
wt-direct-probe relay <ip> <folder>       run a meeting server for tests; writes its certificate to <folder>/relay.der

options
  --relay <which>   host only. public: iroh's own servers. none: no server. Or a URL, https://host:port,udpport
                    (udpport 0: it can't tell us our public address, like one behind a Cloudflare tunnel)
  --ca <file>       trust this certificate for the meeting server (the one `relay` writes)
  --portmap         ask the home router to open a port (UPnP, NAT-PMP, PCP)
  --external <ip:port>  use this as our public address, as if we had found it out some other way
  --no-addresses    host only. leave the host's addresses out of the ticket, only the meeting server
  --port <n>        host only. listen on this UDP port
  --lost-after <s>  give up a path after this long without an answer, asking every third of it (iroh: 15 s, every 5 s)
  --seconds <n>     guest only. how long to measure (30)
  --quiet           guest only. only print the summary";

/// What the guest needs to know. It has the shape an extra invite field could have.
#[derive(Serialize, Deserialize)]
struct Ticket {
    /// The host's public key.
    i: String,
    /// The meeting server, and its UDP port when it isn't the usual one.
    #[serde(skip_serializing_if = "Option::is_none")]
    m: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    q: Option<u16>,
    /// The host's addresses.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    a: Vec<SocketAddr>,
}

impl Ticket {
    fn encode(&self) -> Result<String> {
        Ok(URL_SAFE_NO_PAD.encode(serde_json::to_vec(self)?))
    }

    fn decode(text: &str) -> Result<Self> {
        Ok(serde_json::from_slice(&URL_SAFE_NO_PAD.decode(text.trim())?)?)
    }

    fn addr(&self) -> Result<EndpointAddr> {
        let key: [u8; 32] = URL_SAFE_NO_PAD.decode(&self.i)?.try_into().map_err(|_| "bad key in the ticket")?;
        let mut addr = EndpointAddr::new(PublicKey::from_bytes(&key)?);
        if let Some(url) = &self.m {
            addr = addr.with_relay_url(url.parse()?);
        }
        Ok(addr.with_addrs(self.a.iter().copied().map(TransportAddr::Ip)))
    }
}

struct Options {
    relay: String,
    ca: Option<PathBuf>,
    portmap: bool,
    external: Vec<SocketAddr>,
    addresses: bool,
    port: u16,
    lost_after: Option<Duration>,
    seconds: u64,
    quiet: bool,
}

impl Options {
    fn parse(args: &mut impl Iterator<Item = String>) -> Result<Self> {
        let mut options = Self {
            relay: "none".into(),
            ca: None,
            portmap: false,
            external: Vec::new(),
            addresses: true,
            port: 0,
            lost_after: None,
            seconds: 30,
            quiet: false,
        };
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(format!("{arg} needs a value"));
            match arg.as_str() {
                "--relay" => options.relay = value()?,
                "--ca" => options.ca = Some(value()?.into()),
                "--portmap" => options.portmap = true,
                "--external" => options.external.push(value()?.parse()?),
                "--no-addresses" => options.addresses = false,
                "--port" => options.port = value()?.parse()?,
                "--lost-after" => options.lost_after = Some(Duration::from_secs_f64(value()?.parse()?)),
                "--seconds" => options.seconds = value()?.parse()?,
                "--quiet" => options.quiet = true,
                _ => return Err(format!("unknown option {arg}\n\n{USAGE}").into()),
            }
        }
        Ok(options)
    }

    async fn endpoint(&self, relay: RelayMode) -> Result<Endpoint> {
        // `Minimal` has no address lookup: nothing is published to or asked from `dns.iroh.link`.
        let mut builder = Endpoint::builder(presets::Minimal)
            .alpns(vec![ALPN.to_vec()])
            .relay_mode(relay)
            .portmapper_config(if self.portmap { PortmapperConfig::default() } else { PortmapperConfig::Disabled });
        for addr in &self.external {
            builder = builder.external_addr(*addr);
        }
        if self.port != 0 {
            builder = builder.bind_addr((std::net::Ipv4Addr::UNSPECIFIED, self.port))?;
        }
        if let Some(lost_after) = self.lost_after {
            let config = QuicTransportConfig::builder()
                .default_path_max_idle_timeout(lost_after)
                .default_path_keep_alive_interval(lost_after / 3);
            builder = builder.transport_config(config.build());
        }
        if let Some(path) = &self.ca {
            let cert = rustls::pki_types::CertificateDer::from(std::fs::read(path)?);
            builder = builder.ca_tls_config(CaTlsConfig::custom_roots([cert]));
        }
        Ok(builder.bind().await?)
    }
}

fn relay_mode(url: &str, quic: Option<u16>) -> Result<RelayMode> {
    let quic = match quic {
        Some(0) => None,
        Some(port) => Some(RelayQuicConfig::new(port)),
        None => Some(RelayQuicConfig::default()),
    };
    Ok(RelayMode::Custom(RelayMap::from(RelayConfig::new(url.parse::<RelayUrl>()?, quic))))
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    runtime.block_on(async {
        match command.as_str() {
            "host" => host(Options::parse(&mut args)?).await,
            "guest" => {
                let ticket = args.next().ok_or(USAGE)?;
                guest(Ticket::decode(&ticket)?, Options::parse(&mut args)?).await
            }
            "relay" => relay(args.next().ok_or(USAGE)?.parse()?, args.next().ok_or(USAGE)?.into()).await,
            _ => Err(USAGE.into()),
        }
    })
}

async fn host(options: Options) -> Result<()> {
    let started = Instant::now();
    let (mode, port) = match options.relay.split_once(',') {
        _ if options.relay == "none" => (RelayMode::Disabled, None),
        _ if options.relay == "public" => (RelayMode::Default, None),
        Some((url, port)) => (relay_mode(url, Some(port.parse()?))?, Some(port.parse()?)),
        None => (relay_mode(&options.relay, None)?, None),
    };
    let has_relay = !matches!(mode, RelayMode::Disabled);
    let endpoint = options.endpoint(mode).await?;
    println!("[{}] listening on {:?}", since(started), endpoint.bound_sockets());
    if has_relay {
        match tokio::time::timeout(Duration::from_secs(10), endpoint.online()).await {
            Ok(()) => println!("[{}] connected to a meeting server", since(started)),
            Err(_) => println!("[{}] no meeting server answered in 10 s", since(started)),
        }
    }
    // The router's answer and the public address come a moment later than the meeting server.
    if has_relay || options.portmap {
        tokio::time::sleep(Duration::from_secs(3)).await;
        if let Some(report) = endpoint.net_report().get() {
            println!(
                "[{}] public address {:?} {:?}, port changes with the destination: {:?}, UDP v4 {} v6 {}",
                since(started),
                report.global_v4,
                report.global_v6,
                report.mapping_varies_by_dest(),
                report.udp_v4,
                report.udp_v6
            );
        }
    }
    let addr = endpoint.addr();
    println!("[{}] my addresses: {:?}", since(started), addr.addrs);
    let ticket = Ticket {
        i: URL_SAFE_NO_PAD.encode(addr.id.as_bytes()),
        m: addr.relay_urls().next().map(ToString::to_string),
        q: port,
        a: if options.addresses { addr.ip_addrs().copied().collect() } else { Vec::new() },
    };
    println!("ticket: {}", ticket.encode()?);
    while let Some(incoming) = endpoint.accept().await {
        tokio::spawn(async move {
            let result: Result<()> = async {
                let connection = incoming.await?;
                println!("[{}] a guest is in, {}", since(started), describe(&connection));
                let events = tokio::spawn(log_paths(connection.clone(), started));
                let (mut send, mut recv) = connection.accept_bi().await?;
                let mut message = [0; PING_SIZE];
                while recv.read_exact(&mut message).await.is_ok() {
                    send.write_all(&message).await?;
                }
                let _ = send.finish();
                println!("[{}] the guest is gone: {}", since(started), connection.closed().await);
                events.abort();
                Ok(())
            }
            .await;
            if let Err(error) = result {
                println!("[{}] {error}", since(started));
            }
        });
    }
    Ok(())
}

async fn guest(ticket: Ticket, options: Options) -> Result<()> {
    let started = Instant::now();
    let mode = match &ticket.m {
        Some(url) => relay_mode(url, ticket.q)?,
        None => RelayMode::Disabled,
    };
    let endpoint = options.endpoint(mode).await?;
    println!("[{}] ready", since(started));
    let connecting = Instant::now();
    let connection =
        match tokio::time::timeout(Duration::from_secs(30), endpoint.connect(ticket.addr()?, ALPN)).await {
            Ok(Ok(connection)) => connection,
            Ok(Err(error)) => return summary_failed(connecting, &error.to_string()),
            Err(_) => return summary_failed(connecting, "nothing in 30 s"),
        };
    let connected = connecting.elapsed();
    println!("[{}] connected in {} ms, {}", since(started), connected.as_millis(), describe(&connection));

    let first_direct = tokio::spawn(first_direct(connection.clone(), connecting));
    let events = (!options.quiet).then(|| tokio::spawn(log_paths(connection.clone(), started)));

    let (mut send, mut recv) = connection.open_bi().await?;
    // Numbered messages, each with the time it left: what comes back late or never shows how a lost path feels.
    let reader = tokio::spawn({
        let connection = connection.clone();
        async move {
            let mut pings = Vec::new();
            let mut message = [0; PING_SIZE];
            while recv.read_exact(&mut message).await.is_ok() {
                let sent = u64::from_be_bytes(message[..8].try_into().expect("eight bytes"));
                let took = started.elapsed().as_micros() as u64 - sent;
                pings.push(Ping { sent, took, direct: is_direct(&connection) });
            }
            pings
        }
    });
    let mut every = tokio::time::interval(PING_EVERY);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut sent = 0u32;
    let end = Instant::now() + Duration::from_secs(options.seconds);
    while Instant::now() < end {
        every.tick().await;
        let mut message = [0; PING_SIZE];
        message[..8].copy_from_slice(&(started.elapsed().as_micros() as u64).to_be_bytes());
        if let Err(error) = send.write_all(&message).await {
            println!("[{}] sending failed: {error}", since(started));
            break;
        }
        sent += 1;
    }
    let ended = connection.close_reason();
    let last = describe(&connection);
    let _ = send.finish();
    let pings = tokio::time::timeout(Duration::from_secs(5), reader).await;
    let stats = connection.stats();
    let pings = match pings {
        Ok(pings) => pings?,
        Err(_) => {
            println!("the last messages never came back");
            Vec::new()
        }
    };
    println!("\nsummary");
    println!("  connected in          {} ms", connected.as_millis());
    match first_direct.is_finished().then_some(first_direct) {
        Some(task) => println!("  direct after          {} ms", task.await?.map_or(-1, |t| t.as_millis() as i64)),
        None => println!("  direct after          never"),
    }
    println!("  at the end            {last}");
    if let Some(reason) = ended {
        println!("  lost                  {reason}");
    }
    println!("  messages              {sent} sent, {} came back", pings.len());
    for (name, direct) in [("direct", true), ("relayed", false)] {
        let mut took: Vec<u64> = pings.iter().filter(|p| p.direct == direct).map(|p| p.took).collect();
        took.sort_unstable();
        if let Some(last) = took.last() {
            let at = |part: usize| took[(took.len() - 1) * part / 100] as f64 / 1000.0;
            println!(
                "  round trip, {name:<8}  middle {:.1} ms, 95 % under {:.1} ms, worst {:.1} ms ({} messages)",
                at(50),
                at(95),
                *last as f64 / 1000.0,
                took.len()
            );
        }
    }
    let silence = pings.windows(2).map(|w| (w[1].sent + w[1].took).saturating_sub(w[0].sent + w[0].took)).max();
    println!("  longest silence       {} ms", silence.unwrap_or(0) / 1000);
    println!("  bytes                 {} out, {} in", stats.udp_tx.bytes, stats.udp_rx.bytes);
    connection.close(0u32.into(), b"done");
    if let Some(events) = events {
        events.abort();
    }
    endpoint.close().await;
    Ok(())
}

struct Ping {
    sent: u64,
    took: u64,
    direct: bool,
}

fn summary_failed(connecting: Instant, why: &str) -> Result<()> {
    println!("\nsummary\n  not connected after   {} ms: {why}", connecting.elapsed().as_millis());
    Ok(())
}

fn since(started: Instant) -> String {
    format!("{:7.3} s", started.elapsed().as_secs_f64())
}

fn is_direct(connection: &Connection) -> bool {
    connection.paths().iter().any(|path| path.is_selected() && path.is_ip())
}

fn describe(connection: &Connection) -> String {
    let paths = connection.paths();
    match paths.iter().find(|path| path.is_selected()) {
        Some(path) if path.is_ip() => format!("direct to {:?}, {:?}", path.remote_addr(), path.rtt()),
        Some(path) => format!("through {:?}, {:?}", path.remote_addr(), path.rtt()),
        None => "no path".into(),
    }
}

async fn first_direct(connection: Connection, connecting: Instant) -> Option<Duration> {
    use n0_future::StreamExt;
    let mut paths = connection.paths_stream();
    while let Some(now) = paths.next().await {
        if now.iter().any(|path| path.is_selected() && path.is_ip()) {
            return Some(connecting.elapsed());
        }
    }
    None
}

async fn log_paths(connection: Connection, started: Instant) {
    use n0_future::StreamExt;
    let mut events = connection.path_events();
    while let Some(event) = events.next().await {
        let what = match event {
            PathEvent::Opened { remote_addr, .. } => format!("path opened   {remote_addr:?}"),
            PathEvent::Closed { remote_addr, .. } => format!("path closed   {remote_addr:?}"),
            PathEvent::Selected { remote_addr, .. } => format!("now using     {remote_addr:?}"),
            other => format!("{other:?}"),
        };
        println!("[{}] {what}", since(started));
    }
}

/// A meeting server for the tests, with a certificate it makes itself. The client's options point to that certificate.
async fn relay(ip: IpAddr, folder: PathBuf) -> Result<()> {
    use iroh_relay::server::{CertConfig, QuicConfig, RelayConfig, RelayUrls, Server, ServerConfig, TlsConfig};

    let made = rcgen::generate_simple_self_signed(vec![ip.to_string()])?;
    let key = rustls::pki_types::PrivatePkcs8KeyDer::from(made.signing_key.serialize_der());
    let tls = rustls::ServerConfig::builder_with_provider(iroh_relay::tls::default_provider())
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![made.cert.der().clone()], key.into())?;
    std::fs::write(folder.join("relay.der"), made.cert.der())?;

    let listener = std::net::TcpListener::bind((ip, 0))?;
    let url = format!("https://{}", listener.local_addr()?);
    let mut config = RelayConfig::new((ip, 0));
    config.tls = Some(TlsConfig::from_https_listener(listener, CertConfig::Manual { server_config: tls })?);
    config.relay_urls = Some(RelayUrls::new([url.parse()?])?);
    let mut server = ServerConfig::default();
    server.relay = Some(config);
    server.quic = Some(QuicConfig::new((ip, 0)));
    let server = Server::spawn(server).await?;
    println!("relay: {url},{}", server.quic_addr().ok_or("no UDP port")?.port());
    tokio::signal::ctrl_c().await?;
    Ok(server.shutdown().await?)
}
