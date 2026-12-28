//! Direct connections between a guest's app and the host's: streams of bytes that do not go through the tunnel.
//! `docs/DIRECT.md` says why everything is as it is.
//!
//! It knows nothing about rooms or messages. A host opens a [`Door`], gives what comes in to the relay and puts the
//! door's ticket in the invite. A guest gives that ticket to [`reach`] and what comes out to the session.
//!
//! Host and guest see each other's IP address. Who doesn't want that must call neither.

mod endpoint;
mod guest;
mod host;
mod stream;
#[cfg(test)]
mod tests;
mod ticket;

use std::net::IpAddr;
use std::time::Duration;

use iroh::RelayUrl;

pub use guest::reach;
pub use host::Door;

/// What both sides speak to agree that they are ours. A change that old apps don't understand gets a new number.
const ALPN: &[u8] = b"stremiowt-direct/1";

/// To connect, to become direct and to say the first thing, all together.
const PATIENCE: Duration = Duration::from_secs(10);

/// The default is nobody: no outside server, and the home router is left alone.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    /// Servers that tell two apps each other's address. A host uses the first one. A guest uses the one in the
    /// invite, and only if it is here: an invite must not be able to point the app at any other machine.
    pub meeting_servers: Vec<MeetingServer>,
    /// Ask the home router to open a port.
    pub open_port: bool,
    /// Listen on this address instead of the one that leads to the Internet. For tests on one machine.
    pub listen_on: Option<IpAddr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeetingServer {
    pub(crate) url: RelayUrl,
    /// Where it tells us our public address.
    pub udp_port: u16,
    /// The one certificate to accept from it, in DER. `None`: what every browser accepts.
    pub certificate: Option<Vec<u8>>,
}

impl MeetingServer {
    /// `https://…`, with the usual UDP port. `None` if it is no such address.
    pub fn new(url: &str) -> Option<Self> {
        let url: RelayUrl = url.trim().parse().ok()?;
        (url.scheme() == "https" && url.host_str().is_some()).then_some(Self {
            url,
            udp_port: iroh_relay::defaults::DEFAULT_RELAY_QUIC_PORT,
            certificate: None,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DirectError {
    #[error("this computer has no address that leads to the Internet")]
    NoNetwork,
    #[error("cannot listen for direct connections: {0}")]
    Listen(String),
}
