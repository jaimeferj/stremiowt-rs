use std::net::{IpAddr, SocketAddr};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use iroh::{EndpointAddr, EndpointId, RelayUrl, TransportAddr};
use wt_protocol::{Msg, Value};

use crate::endpoint::is_ours;
use crate::{MeetingServer, Settings, server_url};

/// More than any computer needs. An invite can't make us knock on more doors than this.
const MAX_ADDRESSES: usize = 8;

/// What it takes to find a door: the field `d` of the invite.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ticket {
    /// Drawn for each room, so that nobody can follow a person by it.
    pub door: EndpointId,
    pub meeting: Option<RelayUrl>,
    /// Only without a meeting server: they are the IP addresses of the computer with the door, and they go out of date.
    pub addresses: Vec<SocketAddr>,
}

/// A ticket that has been checked.
pub(crate) struct Target {
    pub door: EndpointAddr,
    pub meeting: Option<MeetingServer>,
}

impl Ticket {
    pub fn write(&self) -> Msg {
        let mut ticket = Msg::new().with("i", URL_SAFE_NO_PAD.encode(self.door.as_bytes()));
        if let Some(url) = &self.meeting {
            ticket.set("m", url.as_str());
        }
        if !self.addresses.is_empty() {
            let addresses = self.addresses.iter().map(|a| Value::Str(a.to_string()));
            ticket.set("a", Value::Arr(addresses.collect()));
        }
        ticket
    }

    /// `None` when there is nothing in it that these settings allow us to use.
    pub fn read(ticket: &Msg, settings: &Settings) -> Option<Target> {
        let key: [u8; 32] = URL_SAFE_NO_PAD
            .decode(ticket.str("i")?)
            .ok()?
            .try_into()
            .ok()?;
        let mut door = EndpointAddr::new(EndpointId::from_bytes(&key).ok()?);

        let url = ticket.str("m").and_then(server_url);
        let meeting = settings
            .meeting_servers
            .iter()
            .find(|known| Some(&known.url) == url.as_ref())
            .cloned();
        if let Some(server) = &meeting {
            door = door.with_relay_url(server.url.clone());
        }

        let on_one_machine = settings.listen_on.is_some_and(|ip| ip.is_loopback());
        let addresses = ticket
            .arr("a")
            .unwrap_or_default()
            .iter()
            .take(MAX_ADDRESSES);
        door = door.with_addrs(
            addresses
                .filter_map(|address| address.as_str()?.parse::<SocketAddr>().ok())
                .filter(|address| is_allowed(address, on_one_machine))
                .map(TransportAddr::Ip),
        );
        (!door.addrs.is_empty()).then_some(Target { door, meeting })
    }
}

/// Anyone can write an invite. It may send a few packets to someone else's computer, as any link can, but not to the
/// programs of this one, not to everybody at once, and not where the system's own services listen.
fn is_allowed(address: &SocketAddr, on_one_machine: bool) -> bool {
    let ip = address.ip().to_canonical();
    let is_one_computer = match ip {
        IpAddr::V4(ip) => {
            !ip.is_link_local()
                && !ip.is_multicast()
                && !ip.is_broadcast()
                && !matches!(ip.octets()[0], 0 | 240..)
        }
        IpAddr::V6(ip) => !ip.is_unspecified() && !ip.is_multicast() && !ip.is_unicast_link_local(),
    };
    is_one_computer
        && address.port() >= 1024
        && (on_one_machine || !(ip.is_loopback() || is_ours(ip)))
}

#[cfg(test)]
mod tests {
    use iroh::SecretKey;

    use super::*;
    use crate::endpoint::addresses;

    const SERVER: &str = "https://meet.example.com";

    fn ticket() -> Ticket {
        Ticket {
            door: SecretKey::generate().public(),
            meeting: None,
            addresses: Vec::new(),
        }
    }

    fn knowing(server: &str) -> Settings {
        Settings {
            meeting_servers: vec![MeetingServer::new(server).unwrap()],
            ..Settings::default()
        }
    }

    #[test]
    fn comes_back_as_it_was() {
        let ticket = Ticket {
            meeting: Some(SERVER.parse().unwrap()),
            ..ticket()
        };
        let target = Ticket::read(&ticket.write(), &knowing(SERVER)).unwrap();
        assert_eq!(
            target.door,
            EndpointAddr::new(ticket.door).with_relay_url(SERVER.parse().unwrap())
        );
        assert_eq!(target.meeting, MeetingServer::new(SERVER));

        let addresses = vec![
            "203.0.113.7:50000".parse().unwrap(),
            "[2001:db8::7]:50000".parse().unwrap(),
        ];
        let ticket = Ticket {
            addresses: addresses.clone(),
            ..self::ticket()
        };
        let target = Ticket::read(&ticket.write(), &Settings::default()).unwrap();
        assert_eq!(
            target.door.ip_addrs().copied().collect::<Vec<_>>(),
            addresses
        );
        assert_eq!(target.meeting, None);
    }

    #[test]
    fn only_a_meeting_server_we_know_counts() {
        let ticket = Ticket {
            meeting: Some(SERVER.parse().unwrap()),
            ..ticket()
        }
        .write();
        assert!(Ticket::read(&ticket, &Settings::default()).is_none());
        for other in [
            "https://meet.example.org",
            "https://meet.example.com:8443",
            "https://meet.example.com/x",
        ] {
            assert!(Ticket::read(&ticket, &knowing(other)).is_none(), "{other}");
        }
        for same in ["https://MEET.example.com/", "https://meet.example.com."] {
            assert!(Ticket::read(&ticket, &knowing(same)).is_some(), "{same}");
        }
    }

    #[test]
    fn a_meeting_server_is_a_safe_address() {
        for url in [
            "",
            "meet.example.com",
            "http://meet.example.com",
            "file:///x",
            "wss://meet.example.com",
            "https://",
            "https://.",
        ] {
            assert_eq!(MeetingServer::new(url), None, "{url}");
        }
    }

    #[test]
    fn leads_to_no_program_of_this_computer_and_not_to_everybody() {
        let ours = addresses(&Settings::default());
        let ours = ours
            .into_iter()
            .map(|ip| SocketAddr::new(ip, 50_000).to_string());
        let others = [
            "127.0.0.1:50000",
            "127.8.8.8:50000",
            "0.0.0.0:50000",
            "0.1.2.3:50000",
            "169.254.169.254:50000",
            "224.0.0.251:5353",
            "255.255.255.255:50000",
            "250.0.0.1:50000",
            "[::1]:50000",
            "[::]:50000",
            "[fe80::1]:50000",
            "[ff02::fb]:5353",
            "[::ffff:127.0.0.1]:50000",
            "[::ffff:169.254.1.1]:50000",
            "203.0.113.7:0",
            "203.0.113.7:53",
            "203.0.113.7:1023",
            "meet.example.com:50000",
            "203.0.113.7",
            "",
        ];
        for address in others.map(str::to_owned).into_iter().chain(ours) {
            let ticket = ticket()
                .write()
                .with("a", Value::Arr(vec![address.as_str().into()]));
            assert!(
                Ticket::read(&ticket, &Settings::default()).is_none(),
                "{address}"
            );
        }
    }

    #[test]
    fn says_no_to_nonsense() {
        let good = ticket()
            .write()
            .with("a", Value::Arr(vec!["203.0.113.7:50000".into()]));
        assert!(Ticket::read(&good, &Settings::default()).is_some());
        for key in ["", "AAAA", "not base64!", &"A".repeat(44)] {
            assert!(
                Ticket::read(&good.clone().with("i", key), &Settings::default()).is_none(),
                "{key}"
            );
        }
        assert!(Ticket::read(&Msg::new(), &Settings::default()).is_none());
        for list in [
            Value::Null,
            Value::Int(1),
            "203.0.113.7:50000".into(),
            Value::Arr(vec![Value::Null]),
        ] {
            assert!(Ticket::read(&good.clone().with("a", list), &Settings::default()).is_none());
        }
    }

    #[test]
    fn a_long_list_is_cut() {
        let addresses = (0..50)
            .map(|i| format!("203.0.113.{i}:50000").into())
            .collect();
        let ticket = ticket().write().with("a", Value::Arr(addresses));
        let target = Ticket::read(&ticket, &Settings::default()).unwrap();
        assert_eq!(target.door.ip_addrs().count(), MAX_ADDRESSES);
    }
}
