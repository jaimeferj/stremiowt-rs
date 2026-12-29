//! The relay that the host lends to a call. It listens on this computer only: the room's server passes on to it what
//! comes for it, so it needs no port and no address of its own.

use std::collections::BTreeSet;
use std::error::Error;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, PoisonError};

use iroh::EndpointId;
use iroh_relay::server::{Access, AccessControl, ClientRequest, RelayConfig, Server, ServerConfig};
use serde::Deserialize;

use crate::wire::{self, Do, Is, say};

/// The first line of our input. Not an argument: other programs can read those.
#[derive(Deserialize)]
struct Start {
    token: String,
}

/// Only lets in who is in the call and knows the word that the host's program told the room.
struct Known {
    token: String,
    people: Mutex<BTreeSet<EndpointId>>,
}

/// Without the word.
impl std::fmt::Debug for Known {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Known")
    }
}

impl AccessControl for Known {
    async fn on_connect(&self, request: &ClientRequest) -> Access {
        // They have proved that this is their name.
        let who = request.endpoint_id();
        let people = self.people.lock().unwrap_or_else(PoisonError::into_inner);
        match request.auth_token() {
            Some(token) if token == self.token && people.contains(&who) => Access::Allow,
            _ => Access::Deny { reason: None },
        }
    }
}

struct Lent {
    server: Server,
    known: Arc<Known>,
}

impl Lent {
    async fn open(token: String) -> Result<Self, Box<dyn Error + Send + Sync>> {
        if token.is_empty() {
            return Err("an empty word would let everybody in".into());
        }
        let known = Arc::new(Known {
            token,
            people: Mutex::default(),
        });
        let mut relay = RelayConfig::new((Ipv4Addr::LOCALHOST, 0));
        relay.access = known.clone();
        let mut config = ServerConfig::default();
        config.relay = Some(relay);
        let server = Server::spawn(config).await?;
        Ok(Self { server, known })
    }

    /// These are in the call now. Whoever is not any more is cut off.
    fn is_for(&self, people: BTreeSet<EndpointId>) {
        let mut known = self
            .known
            .people
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let before = std::mem::replace(&mut *known, people);
        if let Some(relay) = self.server.relay_service() {
            for left in before.difference(&known) {
                relay.clients().disconnect(*left, None);
            }
        }
    }
}

pub async fn run() -> Result<(), Box<dyn Error + Send + Sync>> {
    let mut lines = wire::lines();
    let first = lines.recv().await.ok_or("nobody said the word")?;
    let Start { token } = serde_json::from_str(&first)?;
    let lent = Lent::open(token).await?;
    let port = lent
        .server
        .http_addr()
        .ok_or("the relay has no port")?
        .port();
    say(&Is::Relay { port });
    while let Some(what) = wire::next(&mut lines).await {
        if let Do::People { list } = what {
            lent.is_for(
                list.iter()
                    .filter_map(|person| person.id.parse().ok())
                    .collect(),
            );
        }
    }
    lent.server.shutdown().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use iroh::dns::DnsResolver;
    use iroh::{RelayUrl, SecretKey};
    use iroh_relay::client::{Client, ClientBuilder};
    use iroh_relay::tls::{CaTlsConfig, default_provider};
    use n0_future::StreamExt;
    use tokio::time::timeout;

    use super::*;

    async fn joins(lent: &Lent, who: &SecretKey, token: &str) -> Option<Client> {
        let address = lent.server.http_addr().unwrap();
        let url: RelayUrl = format!("http://{address}").parse().unwrap();
        let tls = CaTlsConfig::default().client_config(default_provider());
        ClientBuilder::new(url, who.clone(), DnsResolver::new())
            .tls_client_config(tls.unwrap())
            .auth_token(token)
            .connect()
            .await
            .ok()
    }

    #[tokio::test]
    async fn only_for_the_people_in_the_call() {
        let lent = Lent::open("word".into()).await.unwrap();
        let (ana, eve) = (SecretKey::generate(), SecretKey::generate());
        assert!(joins(&lent, &ana, "word").await.is_none());
        lent.is_for([ana.public()].into());
        assert!(joins(&lent, &ana, "another").await.is_none());
        // Whoever has the word because they were given the invite, but is not in the call.
        assert!(joins(&lent, &eve, "word").await.is_none());
        let mut in_the_call = joins(&lent, &ana, "word").await.unwrap();

        lent.is_for(BTreeSet::new());
        let end = async { while let Some(Ok(_)) = in_the_call.next().await {} };
        timeout(Duration::from_secs(5), end).await.unwrap();
        assert!(joins(&lent, &ana, "word").await.is_none());
    }
}
