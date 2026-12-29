//! The relay that the host lends to a call. It listens on this computer only: the room's server passes on to it what
//! comes for it, so it needs no port and no address of its own.

use std::error::Error;
use std::net::Ipv4Addr;
use std::sync::Arc;

use iroh_relay::server::{Access, AccessControl, ClientRequest, RelayConfig, Server, ServerConfig};
use serde::Deserialize;

use crate::wire::{self, Is, say};

/// The first line of our input. Not an argument: other programs can read those.
#[derive(Deserialize)]
struct Start {
    token: String,
}

/// Only lets in who knows the word that the host's program told the room.
struct Known {
    token: String,
}

/// Without the word.
impl std::fmt::Debug for Known {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Known")
    }
}

impl AccessControl for Known {
    async fn on_connect(&self, request: &ClientRequest) -> Access {
        match request.auth_token() {
            Some(token) if token == self.token => Access::Allow,
            _ => Access::Deny { reason: None },
        }
    }
}

pub async fn run() -> Result<(), Box<dyn Error + Send + Sync>> {
    let mut lines = wire::lines();
    let first = lines.recv().await.ok_or("nobody said the word")?;
    let Start { token } = serde_json::from_str(&first)?;
    if token.is_empty() {
        return Err("an empty word would let everybody in".into());
    }
    let mut relay = RelayConfig::new((Ipv4Addr::LOCALHOST, 0));
    relay.access = Arc::new(Known { token });
    let mut config = ServerConfig::default();
    config.relay = Some(relay);
    let server = Server::spawn(config).await?;
    let port = server.http_addr().ok_or("the relay has no port")?.port();
    say(&Is::Relay { port });
    while lines.recv().await.is_some() {}
    server.shutdown().await?;
    Ok(())
}
