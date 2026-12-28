//! How friends find the room: invites, short codes, the address on the local network, the Cloudflare tunnel.

#[cfg_attr(windows, path = "lan_windows.rs")]
mod lan;
mod short;
#[cfg(test)]
mod testing;
mod tunnel;

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use base64::Engine;
use base64::alphabet;
use base64::engine::general_purpose::{GeneralPurpose, NO_PAD};
use regex::Regex;
use tokio::sync::watch;
use wt_protocol::{Msg, json};
use wt_relay::{Relay, RelayConfig};

pub use short::ShortCodes;
use tunnel::Tunnel;

/// .NET ignores the bits left over in the last character, so an invite that has some must be read here too.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::URL_SAFE,
    NO_PAD.with_decode_allow_trailing_bits(true),
);

/// A room on a server. [`Invite::parse`] only accepts `*.trycloudflare.com` and private network addresses:
/// an invite must not be able to point the app at any other machine.
#[derive(Clone, Debug, PartialEq)]
pub struct Invite {
    pub server: String,
    pub room: String,
}

impl Invite {
    /// `WT-…`
    pub fn code(&self) -> String {
        let invite = Msg::new()
            .with("s", self.server.as_str())
            .with("r", self.room.as_str());
        let json = json::write_msg(&invite).expect("two strings can always be written");
        format!("WT-{}", BASE64.encode(json))
    }

    /// Finds an invite anywhere in a text, such as a pasted message.
    pub fn parse(text: &str) -> Option<Invite> {
        static CODE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new("WT-([A-Za-z0-9_-]{8,})").unwrap());
        // Only the first one counts, as in the original, even if it turns out to be unreadable.
        let json = BASE64.decode(&CODE.captures(text)?[1]).ok()?;
        let invite = json::parse_msg(&String::from_utf8_lossy(&json)).ok()??;
        Invite::checked(invite.str("s")?.trim_end_matches('/'), invite.str("r")?)
    }

    /// Every invite from outside comes through here.
    fn checked(server: &str, room: &str) -> Option<Invite> {
        let is_room = room.len() == 6 && room.bytes().all(|b| b.is_ascii_hexdigit());
        (is_room && is_allowed(server)).then(|| Invite {
            server: server.to_owned(),
            room: room.to_ascii_uppercase(),
        })
    }
}

/// `https://<name>.trycloudflare.com` or `http://<private IPv4 address>:<port>`, with nothing around it.
///
/// The original's expression also lets through a final newline, digits of other scripts, and numbers that make
/// no real address or port. No StremioWT makes those, and other programs may read them differently: refused.
fn is_allowed(server: &str) -> bool {
    if let Some(name) = server
        .strip_prefix("https://")
        .and_then(|rest| rest.strip_suffix(".trycloudflare.com"))
    {
        return (3..=80).contains(&name.len())
            && name
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'));
    }
    let Some((ip, port)) = server
        .strip_prefix("http://")
        .and_then(|rest| rest.split_once(':'))
    else {
        return false;
    };
    ip.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_private())
        && port.bytes().all(|b| b.is_ascii_digit())
        && !port.starts_with('0')
        && port.parse::<u16>().is_ok()
}

#[derive(Debug, thiserror::Error)]
pub enum InviteError {
    /// Nothing under this short code.
    #[error("unknown code")]
    Unknown,
    /// Anything that kept the tunnel from opening. The text is a key of `wt-i18n` when it is ours, and a
    /// technical message otherwise: the original shows it in « Accès Internet impossible ({0}). … ».
    #[error("no access from the Internet: {0}")]
    Tunnel(String),
    #[error("no local network found")]
    NoNetwork,
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Http(#[from] reqwest::Error),
}

pub struct HostOptions {
    /// Local network only, without a tunnel.
    pub lan: bool,
    pub port: u16,
    /// Where `cloudflared` is kept.
    pub data_dir: PathBuf,
}

/// A room open to friends. Dropping it closes the tunnel and the relay.
pub struct HostedRoom {
    // First, so that it is dropped before the relay it leads to.
    _tunnel: Option<Tunnel>,
    pub relay: Arc<Relay>,
    /// What friends use.
    pub invite: Invite,
    /// Whether friends can get in: false until the invite's address has answered. With a tunnel that can take
    /// minutes on a bad day, and the host should be told. If the tunnel ends by itself it is false again and closes.
    pub reachable: watch::Receiver<bool>,
    /// What the host's own session uses.
    pub local_server: String,
}

/// What opening a room is busy with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// `cloudflared` is being downloaded, which happens once. In percent, when its size is known.
    Downloading(Option<u8>),
    /// Waiting for Cloudflare to give the room an address.
    OpeningTunnel,
}

pub async fn host(options: HostOptions) -> Result<HostedRoom, InviteError> {
    host_with(options, &tunnel::Settings::default()).await
}

/// [`host`] for an app that shows what is happening. It tells `on_step`, and returns as soon as there is an
/// invite: with a tunnel, [`HostedRoom::reachable`] is usually still false then, and the host can already use
/// the room. Dropping the future gives up, and stops `cloudflared`.
pub async fn host_early(
    options: HostOptions,
    on_step: impl Fn(Step) + Send + Sync + 'static,
) -> Result<HostedRoom, InviteError> {
    let settings = tunnel::Settings {
        works_within: Duration::ZERO,
        on_step: Box::new(on_step),
        ..tunnel::Settings::default()
    };
    host_with(options, &settings).await
}

/// On the local network, at this address of this computer: for one with several, and for tests without a network.
pub async fn host_at(ip: Ipv4Addr, port: u16) -> Result<HostedRoom, InviteError> {
    let relay = open_relay(port, true).await?;
    let server = format!("http://{ip}:{}", relay.port());
    Ok(room_on(relay, server, watch::channel(true).1, None))
}

async fn host_with(
    options: HostOptions,
    settings: &tunnel::Settings,
) -> Result<HostedRoom, InviteError> {
    if options.lan {
        let ip = lan::address().ok_or(InviteError::NoNetwork)?;
        return host_at(ip, options.port).await;
    }
    let relay = open_relay(options.port, false).await?;
    let tunnel = Tunnel::open(relay.port(), &options.data_dir, settings).await?;
    let (server, reachable) = (tunnel.address.clone(), tunnel.reachable.clone());
    Ok(room_on(relay, server, reachable, Some(tunnel)))
}

fn room_on(
    relay: Relay,
    server: String,
    reachable: watch::Receiver<bool>,
    tunnel: Option<Tunnel>,
) -> HostedRoom {
    HostedRoom {
        _tunnel: tunnel,
        invite: Invite {
            server,
            room: new_room(),
        },
        reachable,
        local_server: format!("http://127.0.0.1:{}", relay.port()),
        relay: Arc::new(relay),
    }
}

/// Something else, such as what is left of an earlier session, can hold the port and still let us listen.
async fn open_relay(port: u16, lan: bool) -> std::io::Result<Relay> {
    let config = |port| RelayConfig {
        port,
        lan,
        ..RelayConfig::default()
    };
    let silent = {
        let relay = Relay::start(config(port)).await?;
        if wt_relay::answers(relay.port()).await {
            return Ok(relay);
        }
        relay.port()
    };
    tracing::warn!("the relay does not answer on port {silent}, using another port");
    Relay::start(config(0)).await
}

fn new_room() -> String {
    format!("{:06X}", rand::random::<u32>() & 0xFF_FFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_tunnels_and_private_addresses() {
        for server in [
            "https://abc.trycloudflare.com",
            "https://some-random-words-1.trycloudflare.com",
            "http://10.0.0.1:1",
            "http://172.16.0.1:8787",
            "http://172.31.255.254:8787",
            "http://192.168.1.10:65535",
        ] {
            assert!(is_allowed(server), "{server}");
        }
        assert!(is_allowed(&format!(
            "https://{}.trycloudflare.com",
            "a".repeat(80)
        )));
    }

    #[test]
    fn refuses_every_other_server() {
        for server in [
            "",
            "https://",
            "http://",
            // Another host made to look right.
            "https://evil.com",
            "https://trycloudflare.com",
            "https://.trycloudflare.com",
            "https://ab.trycloudflare.com",
            "https://evil.com/abc.trycloudflare.com",
            "https://evil.com?.trycloudflare.com",
            "https://evil.com#.trycloudflare.com",
            "https://evil.com\\.trycloudflare.com",
            "https://evil.com:1.trycloudflare.com",
            "https://abc.trycloudflare.com.evil.com",
            "https://abcxtrycloudflare.com",
            "https://a.b.trycloudflare.com",
            "https://abc.trycloudflare.com.",
            "https://ab%2e.trycloudflare.com",
            "https://abc_d.trycloudflare.com",
            "https://abcé.trycloudflare.com",
            // User information.
            "https://user@abc.trycloudflare.com",
            "https://user:pw@abc.trycloudflare.com",
            "https://abc.trycloudflare.com@evil.com",
            "http://192.168.1.10:8787@evil.com",
            "http://192.168.1.10@evil.com:80",
            "http://a@192.168.1.10:8787",
            // Schemes, ports, paths.
            "http://abc.trycloudflare.com",
            "https://abc.trycloudflare.com:443",
            "https://abc.trycloudflare.com/x",
            "https://abc.trycloudflare.com/",
            "https://192.168.1.10:8787",
            "ftp://192.168.1.10:8787",
            "//192.168.1.10:8787",
            "http://192.168.1.10",
            "http://192.168.1.10:",
            "http://192.168.1.10:0",
            "http://192.168.1.10:080",
            "http://192.168.1.10:+80",
            "http://192.168.1.10:65536",
            "http://192.168.1.10:80:80",
            "http://192.168.1.10:8787/x",
            "http://192.168.1.10:8787?x",
            // Upper case.
            "https://ABC.trycloudflare.com",
            "https://abc.TryCloudflare.com",
            "HTTPS://abc.trycloudflare.com",
            "HTTP://192.168.1.10:8787",
            // Blanks and newlines.
            " https://abc.trycloudflare.com",
            "https://abc.trycloudflare.com ",
            "https://abc.trycloudflare.com\n",
            "https://abc.trycloudflare.com\r\n",
            "https://abc.trycloudflare.com\nevil",
            "https://evil.com\nhttps://abc.trycloudflare.com",
            "http://192.168.1.10:8787\n",
            "http://192.168.1.10\n:8787",
            // Addresses that are not private, or not addresses.
            "http://8.8.8.8:80",
            "http://127.0.0.1:8787",
            "http://localhost:8787",
            "http://0.0.0.0:8787",
            "http://169.254.169.254:80",
            "http://100.64.0.1:80",
            "http://172.15.0.1:80",
            "http://172.32.0.1:80",
            "http://192.169.0.1:80",
            "http://10.256.0.1:80",
            "http://192.168.300.1:80",
            "http://10.0.0.999:80",
            "http://010.0.0.1:80",
            "http://10.0.0.01:80",
            "http://10.0.1:80",
            "http://10.0.0.0.1:80",
            "http://0x0a.0.0.1:80",
            "http://167772161:80",
            "http://10.0.0.\u{661}:80",
            "http://10.0.0.1:\u{668}\u{660}",
            "http://[::1]:80",
            "http://[fd00::1]:80",
            "http://[::ffff:10.0.0.1]:80",
        ] {
            assert!(!is_allowed(server), "{server:?}");
            let invite = Invite {
                server: server.into(),
                room: "A1B2C3".into(),
            };
            // A final `/` is the one thing an invite may add.
            if !server.ends_with(".com/") {
                assert_eq!(Invite::parse(&invite.code()), None, "{server:?}");
            }
        }
        assert!(!is_allowed(&format!(
            "https://{}.trycloudflare.com",
            "a".repeat(81)
        )));
    }

    #[test]
    fn rooms_are_six_digits() {
        for _ in 0..200 {
            let room = new_room();
            let invite = Invite::checked("http://10.0.0.1:8787", &room).unwrap();
            assert_eq!(invite.room, room);
        }
    }

    #[test]
    fn our_reasons_have_translations() {
        let english = wt_i18n::Texts::new("en");
        for reason in [tunnel::STOPPED, tunnel::SILENT] {
            assert_ne!(english.t(reason), reason);
        }
    }

    #[tokio::test]
    async fn hosts_a_room_at_an_address_of_the_local_network() {
        let room = host_at(Ipv4Addr::new(10, 1, 2, 3), 0).await.unwrap();
        let port = room.relay.port();
        assert_eq!(room.invite.server, format!("http://10.1.2.3:{port}"));
        assert_eq!(room.local_server, format!("http://127.0.0.1:{port}"));
        assert!(*room.reachable.borrow());
        assert!(wt_relay::answers(port).await);
    }

    #[tokio::test]
    async fn hosts_a_room_behind_the_tunnel() {
        let data = testing::data_dir("good");
        let site = testing::Server::start(|_| testing::reply(200, "")).await;
        // Taken, so the relay has to move.
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        let options = HostOptions {
            lan: false,
            port,
            data_dir: data.path().into(),
        };
        let room = host_with(options, &testing::settings(&site.url))
            .await
            .unwrap();
        assert_ne!(room.relay.port(), port);
        assert_eq!(
            room.local_server,
            format!("http://127.0.0.1:{}", room.relay.port())
        );
        assert_eq!(room.invite.server, testing::ADDRESS);
        assert!(*room.reachable.borrow());
        assert_eq!(
            Invite::parse(&room.invite.code()).as_ref(),
            Some(&room.invite)
        );
        assert!(wt_relay::answers(room.relay.port()).await);

        let port = room.relay.port();
        assert!(testing::is_running(&data));
        drop(room);
        assert!(!testing::is_running(&data));
        assert!(!wt_relay::answers(port).await);
    }
}
