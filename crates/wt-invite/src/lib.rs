//! How friends find the room: invites, short codes, the address on the local network, the Cloudflare tunnel.

use std::path::PathBuf;

use wt_relay::Relay;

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
        todo!()
    }

    /// Finds an invite anywhere in a text, such as a pasted message.
    pub fn parse(text: &str) -> Option<Invite> {
        let _ = text;
        todo!()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum InviteError {
    /// Nothing under this short code.
    #[error("unknown code")]
    Unknown,
    #[error("no access from the Internet: {0}")]
    Tunnel(String),
    #[error("no local network found")]
    NoNetwork,
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Http(#[from] reqwest::Error),
}

/// The server that turns 8 characters into an invite. It belongs to the original author, so the app only
/// has one when the user sets it.
pub struct ShortCodes {
    pub server: String,
}

impl ShortCodes {
    /// A short code in a text; `anywhere` also looks inside a longer one.
    pub fn find(text: &str, anywhere: bool) -> Option<String> {
        let _ = (text, anywhere);
        todo!()
    }

    pub async fn register(&self, invite: &Invite) -> Result<String, InviteError> {
        let _ = invite;
        todo!()
    }

    pub async fn resolve(&self, code: &str) -> Result<Invite, InviteError> {
        let _ = code;
        todo!()
    }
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
    pub relay: std::sync::Arc<Relay>,
    /// What friends use.
    pub invite: Invite,
    /// What the host's own session uses.
    pub local_server: String,
}

pub async fn host(options: HostOptions) -> Result<HostedRoom, InviteError> {
    let _ = options;
    todo!()
}
