//! This machine's address on the local network.

use std::net::Ipv4Addr;

use nix::ifaddrs::getifaddrs;
use nix::net::if_::{InterfaceFlags, if_nametoindex};

/// The original's choice: the first IPv4 address, in the system's order, of an interface that is up and has a
/// gateway, which leaves out Docker, most VPNs and the like. Only private ones here, because no StremioWT
/// accepts an invite to another; the original would hand out one that nobody can use.
pub fn address() -> Option<Ipv4Addr> {
    let up = InterfaceFlags::IFF_UP | InterfaceFlags::IFF_RUNNING;
    let mut addresses: Vec<_> = getifaddrs()
        .inspect_err(|e| tracing::warn!("cannot list the network interfaces: {e}"))
        .ok()?
        .filter(|i| i.flags.contains(up) && !i.flags.contains(InterfaceFlags::IFF_LOOPBACK))
        .filter_map(|i| {
            let ip = i.address?.as_sockaddr_in()?.ip();
            // A second address can be listed as `eth0:1`.
            let name = i.interface_name.split(':').next()?.to_owned();
            Some((if_nametoindex(name.as_str()).ok()?, name, ip))
        })
        .collect();
    addresses.sort_by_key(|(index, ..)| *index);
    let read = |path| std::fs::read_to_string(path).unwrap_or_default();
    pick(
        addresses.into_iter().map(|(_, name, ip)| (name, ip)),
        &read("/proc/net/route"),
        &read("/proc/net/ipv6_route"),
    )
}

fn pick(
    addresses: impl IntoIterator<Item = (String, Ipv4Addr)>,
    routes: &str,
    routes6: &str,
) -> Option<Ipv4Addr> {
    addresses
        .into_iter()
        .find(|(name, ip)| ip.is_private() && has_gateway(name, routes, routes6))
        .map(|(_, ip)| ip)
}

fn has_gateway(interface: &str, routes: &str, routes6: &str) -> bool {
    let is_set = |hex: &str| hex.bytes().any(|b| b != b'0');
    // Interface, destination, gateway, …
    let v4 = routes.lines().skip(1).any(|line| {
        let mut fields = line.split_whitespace();
        fields.next() == Some(interface) && fields.nth(1).is_some_and(is_set)
    });
    // Destination, its length, source, its length, next hop, metric, references, uses, flags, interface.
    let v6 = || {
        routes6.lines().any(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            matches!(fields[..], [to, length, _, _, hop, .., name]
                if name == interface && !is_set(to) && !is_set(length) && is_set(hop))
        })
    };
    v4 || v6()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTES: &str = "\
Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
wlan1\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
docker0\t000011AC\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0
wlan1\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0
";
    const NOWHERE: &str = "00000000000000000000000000000000";
    const ROUTER: &str = "fe800000000000000000000000000001";

    fn picked(addresses: &[(&str, [u8; 4])], routes: &str, routes6: &str) -> Option<Ipv4Addr> {
        let addresses = addresses.iter().map(|(n, ip)| ((*n).into(), (*ip).into()));
        pick(addresses, routes, routes6)
    }

    #[test]
    fn takes_the_first_address_with_a_gateway() {
        let addresses = [
            ("docker0", [172, 17, 0, 1]),
            ("wlan10", [10, 9, 9, 9]),
            ("wlan1", [192, 168, 1, 20]),
            ("wlan1", [192, 168, 1, 21]),
        ];
        let expected = Some(Ipv4Addr::new(192, 168, 1, 20));
        assert_eq!(picked(&addresses, ROUTES, ""), expected);
        assert_eq!(picked(&addresses[..2], ROUTES, ""), None);
        assert_eq!(picked(&addresses, "", ""), None);
        assert_eq!(picked(&[], ROUTES, ""), None);
    }

    #[test]
    fn passes_over_addresses_no_invite_can_name() {
        let addresses = [("wlan1", [100, 64, 0, 5]), ("wlan1", [10, 0, 0, 5])];
        let expected = Some(Ipv4Addr::new(10, 0, 0, 5));
        assert_eq!(picked(&addresses, ROUTES, ""), expected);
        assert_eq!(picked(&addresses[..1], ROUTES, ""), None);
    }

    #[test]
    fn an_ipv6_router_is_a_gateway_too() {
        let address = [("eth0", [10, 0, 0, 5])];
        let route = |to: &str, length: &str, hop: &str, name: &str| {
            format!(
                "{to} {length} {NOWHERE} 00 {hop} 00000400 00000001 00000000 00000003 {name:>8}\n"
            )
        };
        let yes = route(NOWHERE, "00", ROUTER, "eth0");
        assert!(picked(&address, "", &yes).is_some());
        for no in [
            route(NOWHERE, "00", NOWHERE, "eth0"),
            route(NOWHERE, "00", ROUTER, "eth1"),
            route(ROUTER, "80", ROUTER, "eth0"),
        ] {
            assert_eq!(picked(&address, "", &no), None, "{no}");
        }
    }

    #[test]
    fn what_this_machine_gives_can_be_an_invite() {
        if let Some(ip) = address() {
            assert!(crate::is_allowed(&format!("http://{ip}:8787")));
        }
    }
}
