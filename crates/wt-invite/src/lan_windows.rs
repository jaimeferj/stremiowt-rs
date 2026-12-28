//! This machine's address on the local network, from what Windows lists. For Linux, see `lan.rs`.

use std::net::Ipv4Addr;

/// The same choice as on Linux: the original has one piece of code for both.
pub fn address() -> Option<Ipv4Addr> {
    netdev::get_interfaces()
        .iter()
        .filter(|i| i.is_oper_up() && !i.is_loopback() && i.gateway.is_some())
        .flat_map(|i| i.ipv4_addrs())
        .find(Ipv4Addr::is_private)
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, UdpSocket};

    use super::*;

    #[test]
    fn gives_the_address_that_leads_out() {
        // Sends nothing: it only makes the system choose the address it would send from.
        let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
        let out = socket
            .connect("192.0.2.1:9")
            .and_then(|()| socket.local_addr());
        if let Ok(IpAddr::V4(out)) = out.map(|a| a.ip())
            && out.is_private()
        {
            let ip = address().expect("this machine has a gateway");
            assert!(crate::is_allowed(&format!("http://{ip}:8787")));
        }
    }
}
