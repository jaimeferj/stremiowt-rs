use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::pin::Pin;
use std::time::Duration;

use iroh::dns::{BoxIter, DnsError, DnsResolver, Resolver, TxtRecordData};
use iroh::endpoint::{Endpoint, NetReportConfig, PortmapperConfig, QuicTransportConfig, presets};
use iroh::tls::CaTlsConfig;
use iroh::{RelayConfig, RelayMode, SecretKey};
use iroh_relay::RelayQuicConfig;
use n0_error::AnyError;
use rustls_pki_types::CertificateDer;

use crate::{ALPN, DirectError, MeetingServer, ONE_STREAM, Settings};

/// A path without an answer for this long is given up. iroh waits 15 s, which is long in the middle of a film.
const LOST_AFTER: Duration = Duration::from_secs(4);

/// What the other side may send on a stream before the relay or the session has read it.
const WINDOW: u32 = 256 * 1024;

/// What a guest may have open on a connection: the room's stream and a call's, which may leave an old one behind when it
/// starts again.
const STREAMS: u8 = 4;

pub(crate) async fn open(
    settings: &Settings,
    meeting: &[MeetingServer],
    key: SecretKey,
    addresses: &[IpAddr],
) -> Result<Endpoint, DirectError> {
    if addresses.is_empty() {
        return Err(DirectError::NoNetwork);
    }
    let transport = QuicTransportConfig::builder()
        .default_path_max_idle_timeout(LOST_AFTER)
        .default_path_keep_alive_interval(LOST_AFTER / 3)
        .max_concurrent_bidi_streams(STREAMS.into())
        .max_concurrent_uni_streams(0u8.into())
        .datagram_receive_buffer_size(None)
        // Enough for all of them, or a stream that nobody reads would hold up the room's.
        .receive_window((WINDOW * u32::from(STREAMS)).into())
        .stream_receive_window(WINDOW.into());
    let servers = meeting.iter().map(|server| {
        let quic = RelayQuicConfig::new(server.udp_port);
        RelayConfig::new(server.url.clone(), Some(quic))
    });
    let certificates = meeting
        .iter()
        .filter_map(|server| server.certificate.clone());
    let mut net_report = NetReportConfig::minimal();
    // Asking the servers over HTTPS only helps where no UDP gets out, and nothing is direct there. But the tests also run
    // in a sandbox with nothing but 127.0.0.1. There iroh sees no network and asks no other way.
    net_report.https_probes = cfg!(test);
    // `Minimal` publishes nothing and asks nobody where someone is: the invite says it.
    let mut builder = Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .alpns(vec![ALPN.to_vec(), ONE_STREAM.to_vec()])
        .transport_config(transport.build())
        .dns_resolver(DnsResolver::custom(SystemNames))
        .ca_tls_config(
            CaTlsConfig::default().with_extra_roots(certificates.map(CertificateDer::from)),
        )
        .net_report_config(net_report)
        .portmapper_config(match settings.open_port {
            true => PortmapperConfig::default(),
            false => PortmapperConfig::Disabled,
        })
        .relay_mode(match meeting {
            [] => RelayMode::Disabled,
            _ => RelayMode::Custom(servers.collect()),
        })
        // iroh tells the other person every address it listens on. Those of VPNs and containers are not theirs to know.
        .clear_ip_transports();
    let failed = |e: &dyn std::fmt::Display| DirectError::Listen(e.to_string());
    for ip in addresses {
        builder = builder
            .bind_addr(SocketAddr::new(*ip, 0))
            .map_err(|e| failed(&e))?;
    }
    builder.bind().await.map_err(|e| failed(&e))
}

/// The computer's own way to look up names, as in the rest of the program. iroh's reads the list of name servers and asks
/// them itself, and when they don't answer it asks Cloudflare's, Google's and Quad9's.
#[derive(Debug)]
pub struct SystemNames;

type Found<T> = Pin<Box<dyn Future<Output = Result<BoxIter<T>, DnsError>> + Send>>;

/// Those of one kind.
fn look_up<T: Send + 'static>(name: String, kind: fn(IpAddr) -> Option<T>) -> Found<T> {
    Box::pin(async move {
        let all = tokio::net::lookup_host((name, 0)).await.map_err(no_name)?;
        let some: Vec<T> = all.filter_map(|address| kind(address.ip())).collect();
        Ok(Box::new(some.into_iter()) as BoxIter<T>)
    })
}

fn no_name(error: std::io::Error) -> DnsError {
    DnsError::from(AnyError::from(error))
}

impl Resolver for SystemNames {
    fn lookup_ipv4(&self, name: String) -> Found<Ipv4Addr> {
        look_up(name, |ip| match ip {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        })
    }

    fn lookup_ipv6(&self, name: String) -> Found<Ipv6Addr> {
        look_up(name, |ip| match ip {
            IpAddr::V6(ip) => Some(ip),
            IpAddr::V4(_) => None,
        })
    }

    /// Only for iroh's address lookup, which we don't use.
    fn lookup_txt(&self, _: String) -> Found<TxtRecordData> {
        Box::pin(async { Err(no_name(std::io::ErrorKind::Unsupported.into())) })
    }

    fn clear_cache(&self) {}

    fn reset(&self) -> Box<dyn Resolver> {
        Box::new(Self)
    }
}

/// The addresses this computer uses towards the Internet, at most one of each kind.
pub fn addresses(settings: &Settings) -> Vec<IpAddr> {
    if let Some(ip) = settings.listen_on {
        return vec![ip];
    }
    // Nobody has these: they are reserved for examples.
    let v4 = address_towards(
        Ipv4Addr::UNSPECIFIED.into(),
        Ipv4Addr::new(192, 0, 2, 1).into(),
    );
    let v6 = address_towards(
        Ipv6Addr::UNSPECIFIED.into(),
        Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1).into(),
    );
    let v4 =
        v4.filter(|ip| matches!(ip, IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_link_local()));
    // Of IPv6, only the kind that works everywhere.
    let v6 = v6.filter(|ip| matches!(ip, IpAddr::V6(ip) if ip.segments()[0] & 0xe000 == 0x2000));
    v4.into_iter().chain(v6).collect()
}

/// Sends nothing: it only makes the system choose the address it would send from.
fn address_towards(any: IpAddr, to: IpAddr) -> Option<IpAddr> {
    let socket = UdpSocket::bind((any, 0)).ok()?;
    socket.connect((to, 9)).ok()?;
    Some(socket.local_addr().ok()?.ip()).filter(|ip| !ip.is_unspecified())
}

/// Whether an endpoint that listens on `old` is no longer what we want.
pub(crate) fn have_moved(old: &[IpAddr], now: &[IpAddr]) -> bool {
    // Without a network there is nothing to change to, and it may be back in a moment.
    if now.is_empty() {
        return false;
    }
    let is_same = |a: &IpAddr, b: &IpAddr| match (a, b) {
        // The system takes a new IPv6 address every day and keeps the old one for a while.
        (IpAddr::V6(old), IpAddr::V6(new)) => {
            old == new || (old.segments()[..4] == new.segments()[..4] && is_ours(*a))
        }
        _ => a == b,
    };
    old.len() != now.len() || !old.iter().all(|a| now.iter().any(|b| is_same(a, b)))
}

/// Whether this computer has that address.
pub(crate) fn is_ours(ip: IpAddr) -> bool {
    UdpSocket::bind((ip, 0)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ips(list: &[&str]) -> Vec<IpAddr> {
        list.iter().map(|ip| ip.parse().unwrap()).collect()
    }

    #[test]
    fn notices_another_network() {
        let home = ips(&["192.168.1.36", "2001:db8:1:2::a"]);
        assert!(!have_moved(&home, &home));
        assert!(!have_moved(&home, &[]));
        assert!(have_moved(&home, &ips(&["192.168.1.36"])));
        assert!(have_moved(&home, &ips(&["10.0.0.5", "2001:db8:1:2::a"])));
        assert!(have_moved(
            &home,
            &ips(&["192.168.1.36", "2001:db8:9:9::a"])
        ));
        // The same network, but the old address is not on this machine.
        assert!(have_moved(
            &home,
            &ips(&["192.168.1.36", "2001:db8:1:2::b"])
        ));
    }

    #[test]
    fn finds_at_most_one_address_of_each_kind() {
        let found = addresses(&Settings::default());
        assert!(found.iter().filter(|ip| ip.is_ipv4()).count() <= 1);
        assert!(found.iter().filter(|ip| ip.is_ipv6()).count() <= 1);
        assert!(
            found
                .iter()
                .all(|ip| !ip.is_loopback() && !ip.is_unspecified() && is_ours(*ip)),
            "{found:?}"
        );
    }
}
