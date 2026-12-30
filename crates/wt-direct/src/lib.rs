//! Direct connections to the computer that runs the relay: streams of bytes that do not go through the tunnel.
//! `docs/DIRECT.md` says why everything is as it is.
//!
//! It knows nothing about rooms, messages or who is host. Where the relay runs, the program opens a [`Door`], gives
//! what comes in to the relay and puts the door's ticket in the invite. Everybody else gives that ticket to [`reach`]
//! and what comes out to the session. Either can begin at any moment.
//!
//! Beside the stream that a connection is for, the guest can open a few more on it, for as long as it lasts.
//!
//! Both sides see each other's IP address. Who doesn't want that must call neither.

mod door;
mod endpoint;
mod reach;
mod stream;
#[cfg(test)]
mod tests;
mod ticket;

use std::net::IpAddr;
use std::time::Duration;

use iroh::RelayUrl;

pub use door::Door;
pub use endpoint::{SystemNames, addresses};
pub use reach::{Beside, Reached, reach};

/// What both sides speak to agree that they are ours. A change that old apps don't understand gets a new number.
const ALPN: &[u8] = b"stremiowt-direct/2";
/// The first one had a single stream on each connection. Both sides still speak it with those who know no other.
const ONE_STREAM: &[u8] = b"stremiowt-direct/1";

/// To connect, to become direct and to say the first thing, all together.
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Clone, Debug)]
pub struct Settings {
    /// Servers that tell two programs each other's address. A door uses the nearest. Whoever wants to reach it uses the
    /// one in the ticket, and only if it is here: an invite must not be able to point the app at any other machine.
    pub meeting_servers: Vec<MeetingServer>,
    /// Ask the home router to open a port.
    pub open_port: bool,
    /// Listen on this address instead of the one that leads to the Internet. For tests on one machine.
    pub listen_on: Option<IpAddr>,
}

/// iroh's servers, which are free for everybody: America (east and west), Europe, and Asia with the Pacific.
const FREE_SERVERS: [&str; 4] = [
    "https://use1-1.relay.n0.iroh.link",
    "https://usw1-1.relay.n0.iroh.link",
    "https://euc1-1.relay.n0.iroh.link",
    "https://aps1-1.relay.n0.iroh.link",
];

/// iroh's free servers, and the home router is left alone.
impl Default for Settings {
    fn default() -> Self {
        let servers = FREE_SERVERS
            .iter()
            .filter_map(|url| MeetingServer::new(url));
        Self {
            meeting_servers: servers.collect(),
            open_port: false,
            listen_on: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeetingServer {
    pub(crate) url: RelayUrl,
    /// Where it tells us our public address.
    pub udp_port: u16,
    /// A certificate to accept besides those that every browser accepts, in DER.
    pub certificate: Option<Vec<u8>>,
}

impl MeetingServer {
    /// `https://…`, with the usual UDP port. `None` if it is no such address.
    pub fn new(url: &str) -> Option<Self> {
        Some(Self {
            url: server_url(url)?,
            udp_port: iroh_relay::defaults::DEFAULT_RELAY_QUIC_PORT,
            certificate: None,
        })
    }

    pub fn url(&self) -> &str {
        self.url.as_str()
    }
}

/// The same server always gives the same address: iroh writes names with a dot at the end, and people without.
fn server_url(text: &str) -> Option<RelayUrl> {
    let url: RelayUrl = text.trim().parse().ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let name = url.host_str()?.trim_end_matches('.').to_owned();
    let mut url = (*url).clone();
    url.set_host(Some(&name)).ok()?;
    Some(url.into())
}

#[derive(Debug, thiserror::Error)]
pub enum DirectError {
    #[error("this computer has no address that leads to the Internet")]
    NoNetwork,
    #[error("cannot listen for direct connections: {0}")]
    Listen(String),
}
