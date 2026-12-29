//! How the people in a call reach each other: directly if their routers allow it, else through the host's relay.
//!
//! To connect directly, a computer must know what it looks like from the Internet. iroh's free servers say that, but
//! they are relays too, and a call must never go through them. So we ask them once, before the call, and then forget
//! them: from then on iroh knows no relay but the host's.

use std::error::Error;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use iroh::address_lookup::{AddressLookup, EndpointInfo, Item};
use iroh::dns::DnsResolver;
use iroh::endpoint::{IdleTimeout, NetReportConfig, PortmapperConfig, QuicTransportConfig};
use iroh::tls::CaTlsConfig;
use iroh::{Endpoint, EndpointId, RelayConfig, RelayMap, RelayMode, RelayUrl, SecretKey, Watcher};
use iroh_live::MinimalPreset;
use iroh_relay::RelayQuicConfig;
use n0_future::boxed::BoxStream;
use noq_proto::congestion::Bbr3Config;
use wt_direct::SystemNames;

use crate::wire::{Finder, Join, Relay};

/// How long to wait for a server to say what we look like from outside. Where it can't, nothing is direct anyway.
const ASK_FOR: Duration = Duration::from_secs(5);

/// A direct path without an answer for this long is given up, and the relay takes over. Nobody should have to say
/// their sentence twice. iroh gives the relay's own path more time by itself.
const LOST_AFTER: Duration = Duration::from_millis(1500);

/// With no path at all. Then we call again.
const GONE_AFTER: Duration = Duration::from_secs(10);

pub struct Way {
    pub endpoint: Endpoint,
    /// Servers that can say what we look like from outside.
    finders: Vec<RelayConfig>,
    relay: AtHost,
}

impl Way {
    pub async fn open(join: &Join, key: SecretKey) -> Result<Way, Box<dyn Error + Send + Sync>> {
        let finders = match join.direct {
            true => &join.finders[..],
            false => &[],
        };
        let mut certificates = Vec::new();
        for text in finders.iter().filter_map(|f| f.certificate.as_deref()) {
            certificates.push(BASE64.decode(text)?.into());
        }
        let servers = finders.iter().map(finder).collect::<Result<Vec<_>, _>>()?;
        let idle = IdleTimeout::try_from(GONE_AFTER)?;
        let transport = QuicTransportConfig::builder()
            .congestion_controller_factory(Arc::new(Bbr3Config::default()))
            .default_path_max_idle_timeout(LOST_AFTER)
            .default_path_keep_alive_interval(LOST_AFTER / 3)
            .max_idle_timeout(Some(idle));
        let mut net_report = NetReportConfig::default();
        net_report.captive_portal_check = false;
        let relay = AtHost::default();
        let mut builder = Endpoint::builder(MinimalPreset)
            .secret_key(key)
            .transport_config(transport.build())
            .dns_resolver(DnsResolver::custom(SystemNames))
            .ca_tls_config(CaTlsConfig::default().with_extra_roots(certificates))
            .net_report_config(net_report)
            .portmapper_config(PortmapperConfig::Disabled)
            .relay_mode(RelayMode::Custom(RelayMap::from_iter(servers.clone())))
            .address_lookup(relay.clone())
            .clear_ip_transports();
        if join.direct {
            let settings = wt_direct::Settings {
                listen_on: join.listen_on,
                ..Default::default()
            };
            for ip in wt_direct::addresses(&settings) {
                builder = builder.bind_addr((ip, 0))?;
            }
        }
        Ok(Way {
            endpoint: builder.bind().await?,
            finders: servers,
            relay,
        })
    }

    /// Before the first relay is set. It can take seconds, and our own camera need not wait for it.
    pub async fn learn_address(&self) {
        if self.finders.is_empty() {
            return;
        }
        let _ = tokio::time::timeout(ASK_FOR, learn_address(&self.endpoint)).await;
        for finder in &self.finders {
            self.endpoint.remove_relay(&finder.url).await;
        }
    }

    /// From now on, whom we can't reach directly we reach through this relay, and so do they with us.
    pub async fn set_relay(&self, relay: &Relay) -> Result<(), Box<dyn Error + Send + Sync>> {
        let url: RelayUrl = relay.url.parse()?;
        let config = RelayConfig::new(url.clone(), None).with_auth_token(relay.token.clone());
        self.endpoint
            .insert_relay(url.clone(), Arc::new(config))
            .await;
        let old = self.relay.set(url.clone());
        if let Some(old) = old.filter(|old| *old != url) {
            self.endpoint.remove_relay(&old).await;
        }
        Ok(())
    }
}

fn finder(finder: &Finder) -> Result<RelayConfig, Box<dyn Error + Send + Sync>> {
    let quic = RelayQuicConfig::new(finder.udp_port);
    Ok(RelayConfig::new(
        finder.url.parse::<RelayUrl>()?,
        Some(quic),
    ))
}

/// Asks what we look like from outside, and keeps telling it to the others when nobody confirms it any more.
async fn learn_address(endpoint: &Endpoint) {
    let mut reports = endpoint.net_report();
    loop {
        if let Some(address) = reports.get().and_then(|report| report.global_v4) {
            endpoint.add_external_addr(address.into()).await;
            return;
        }
        if reports.updated().await.is_err() {
            return;
        }
    }
}

/// Where everybody in the call can be found: at the host's relay. iroh asks nobody else.
#[derive(Clone, Debug, Default)]
struct AtHost(Arc<Mutex<Option<RelayUrl>>>);

impl AtHost {
    /// Returns what it was before.
    fn set(&self, url: RelayUrl) -> Option<RelayUrl> {
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        now.replace(url)
    }
}

impl AddressLookup for AtHost {
    fn resolve(
        &self,
        id: EndpointId,
    ) -> Option<BoxStream<Result<Item, iroh::address_lookup::Error>>> {
        let url = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let info = EndpointInfo::new(id).with_relay_url(url.clone()?);
        let item = Item::new(info, "the host's relay", None);
        Some(Box::pin(n0_future::stream::once(Ok(item))))
    }
}
