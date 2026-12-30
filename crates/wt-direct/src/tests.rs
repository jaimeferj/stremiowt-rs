//! Both sides on this machine, over the loopback interface. What real routers do to them is in `experiments/iroh`.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iroh::SecretKey;
use iroh_relay::server::{CertConfig, QuicConfig, RelayConfig, Server, ServerConfig, TlsConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::{sleep, timeout};
use wt_ports::BoxStream;

use crate::door::{Serve, nearest};
use crate::endpoint::open;
use crate::ticket::Ticket;
use crate::{ALPN, Door, MeetingServer, ONE_STREAM, Reached, Settings, reach};

const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const HERE_V6: IpAddr = IpAddr::V6(Ipv6Addr::LOCALHOST);

fn on(ip: IpAddr) -> Settings {
    Settings {
        meeting_servers: Vec::new(),
        listen_on: Some(ip),
        ..Settings::default()
    }
}

/// Long, because the machine may be busy. Only a failing test waits for it.
async fn soon<T>(what: &str, future: impl Future<Output = T>) -> T {
    timeout(Duration::from_secs(40), future)
        .await
        .unwrap_or_else(|_| panic!("not yet: {what}"))
}

/// A door that hands out the streams of its guests.
async fn door(settings: &Settings) -> (Door, UnboundedReceiver<BoxStream>) {
    let (serve, guests) = unbounded_channel();
    let serve = move |stream| drop(serve.send(stream));
    let door = Door::open(settings, serve, |_| ()).await.unwrap();
    (door, guests)
}

async fn say(stream: &mut BoxStream, text: &str) {
    stream.write_all(text.as_bytes()).await.unwrap();
}

async fn hear(stream: &mut BoxStream, text: &str) {
    let mut heard = vec![0; text.len()];
    soon("the other side's words", stream.read_exact(&mut heard))
        .await
        .unwrap();
    assert_eq!(String::from_utf8(heard).unwrap(), text);
}

struct Meeting {
    server: MeetingServer,
    _running: Server,
}

/// A meeting server of our own, with a certificate that it makes itself.
async fn meeting() -> Meeting {
    let made = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let certificate = made.cert.der().clone();
    let key = rustls::pki_types::PrivatePkcs8KeyDer::from(made.signing_key.serialize_der());
    let tls = rustls::ServerConfig::builder_with_provider(iroh_relay::tls::default_provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate.clone()], key.into())
        .unwrap();
    let listener = std::net::TcpListener::bind((HERE, 0)).unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    let mut relay = RelayConfig::new((HERE, 0));
    relay.tls = Some(
        TlsConfig::from_https_listener(listener, CertConfig::Manual { server_config: tls })
            .unwrap(),
    );
    let mut config = ServerConfig::default();
    config.relay = Some(relay);
    config.quic = Some(QuicConfig::new((HERE, 0)));
    let running = Server::spawn(config).await.unwrap();
    let mut server = MeetingServer::new(&url).unwrap();
    server.udp_port = running.quic_addr().unwrap().port();
    server.certificate = Some(certificate.to_vec());
    Meeting {
        server,
        _running: running,
    }
}

#[tokio::test]
async fn a_guest_reaches_the_host() {
    let (door, mut guests) = door(&on(HERE)).await;
    let mut ways = reach(&door.ticket(), &on(HERE), false).unwrap().streams;
    let mut guest = soon("the guest is connected", ways.recv()).await.unwrap();
    say(&mut guest, "hello").await;
    let mut host = soon("the host sees them", guests.recv()).await.unwrap();
    hear(&mut host, "hello").await;
    say(&mut host, "welcome").await;
    hear(&mut guest, "welcome").await;
    // Much more than fits on the way.
    let film = "abcdefgh".repeat(200_000);
    tokio::join!(say(&mut host, &film), hear(&mut guest, &film));
}

#[tokio::test]
async fn a_meeting_server_is_enough() {
    let meeting = meeting().await;
    let settings = Settings {
        meeting_servers: vec![meeting.server.clone()],
        ..on(HERE)
    };
    let (door, mut guests) = door(&settings).await;
    // Whoever sees the invite does not see where the host is.
    assert!(!door.ticket().contains("a"));
    let mut ways = reach(&door.ticket(), &settings, false).unwrap().streams;
    let mut guest = soon("the guest is connected", ways.recv()).await.unwrap();
    say(&mut guest, "hello").await;
    let mut host = soon("the host sees them", guests.recv()).await.unwrap();
    hear(&mut host, "hello").await;
    // It has done its part.
    drop(meeting);
    say(&mut host, "welcome").await;
    hear(&mut guest, "welcome").await;
}

/// The ticket names one of the servers, and the door stays there.
#[tokio::test]
async fn of_several_meeting_servers_the_ticket_names_one_that_answers() {
    let (one, other) = (meeting().await, meeting().await);
    let silent = MeetingServer::new("https://127.0.0.1:1").unwrap();
    let settings = Settings {
        meeting_servers: vec![silent, one.server.clone(), other.server.clone()],
        ..on(HERE)
    };
    let (door, mut guests) = door(&settings).await;
    let named = Ticket::read(&door.ticket(), &settings).unwrap().meeting;
    let left = match named.unwrap() {
        server if server == one.server => other,
        server if server == other.server => one,
        server => panic!("{server:?} does not answer"),
    };
    drop(left);
    let mut ways = reach(&door.ticket(), &settings, false).unwrap().streams;
    let mut guest = soon("the guest is connected", ways.recv()).await.unwrap();
    say(&mut guest, "hello").await;
    let mut host = soon("the host sees them", guests.recv()).await.unwrap();
    hear(&mut host, "hello").await;
}

/// Otherwise iroh would change to another one when that is faster, and the ticket would lead nowhere.
#[tokio::test]
async fn a_door_forgets_the_other_meeting_servers() {
    let (one, other) = (meeting().await, meeting().await);
    let servers = [one.server.clone(), other.server.clone()];
    let endpoint = open(&on(HERE), &servers, SecretKey::generate(), &[HERE])
        .await
        .unwrap();
    let chosen = nearest(&endpoint, &servers).await.unwrap().server;
    for server in servers {
        let known = endpoint.remove_relay(&server.url).await.is_some();
        assert_eq!(known, server == chosen);
    }
    endpoint.close().await;
}

#[tokio::test]
async fn silent_meeting_servers_do_not_hold_the_room_up() {
    let silent = |port| MeetingServer::new(&format!("https://127.0.0.1:{port}")).unwrap();
    let settings = Settings {
        meeting_servers: vec![silent(1), silent(2)],
        ..on(HERE)
    };
    let (door, _guests) = door(&settings).await;
    let named = Ticket::read(&door.ticket(), &settings).unwrap().meeting;
    assert_eq!(named, Some(silent(1)));
    assert!(!door.can_be_found());
}

#[tokio::test]
async fn a_door_knows_whether_it_can_be_found() {
    let meeting = meeting().await;
    for (servers, can_be_found) in [
        (vec![meeting.server.clone()], true),
        (
            vec![MeetingServer::new("https://127.0.0.1:1").unwrap()],
            false,
        ),
        (vec![], true),
    ] {
        let settings = Settings {
            meeting_servers: servers,
            ..on(HERE)
        };
        let (door, _guests) = door(&settings).await;
        assert_eq!(
            door.can_be_found(),
            can_be_found,
            "{:?}",
            settings.meeting_servers
        );
    }
}

/// One has only IPv4 and the other only IPv6, so they can meet but never connect directly.
#[tokio::test]
async fn what_goes_through_the_meeting_server_does_not_count() {
    let meeting = meeting().await;
    let settings = |ip| Settings {
        meeting_servers: vec![meeting.server.clone()],
        ..on(ip)
    };
    let (door, mut guests) = door(&settings(HERE)).await;
    let mut ways = reach(&door.ticket(), &settings(HERE_V6), false)
        .unwrap()
        .streams;

    // Someone who does not care whether it is direct does get through to the host's computer.
    let host = Ticket::read(&door.ticket(), &settings(HERE_V6))
        .unwrap()
        .door;
    let endpoint = open(
        &settings(HERE_V6),
        std::slice::from_ref(&meeting.server),
        SecretKey::generate(),
        &[HERE_V6],
    )
    .await
    .unwrap();
    let connection = soon("they meet", endpoint.connect(host, ALPN))
        .await
        .unwrap();
    let (mut send, _recv) = connection.open_bi().await.unwrap();
    send.write_all(b"hello").await.unwrap();

    let ended = soon("the host gives up on them", connection.closed()).await;
    assert!(guests.try_recv().is_err(), "the host let them in: {ended}");
    assert!(ways.try_recv().is_err(), "the guest took it for direct");
    endpoint.close().await;
}

#[tokio::test]
async fn the_last_words_arrive() {
    let (door, mut guests) = door(&on(HERE)).await;
    let mut ways = reach(&door.ticket(), &on(HERE), false).unwrap().streams;
    let mut guest = soon("the guest is connected", ways.recv()).await.unwrap();
    say(&mut guest, "hello").await;
    let mut host = soon("the host sees them", guests.recv()).await.unwrap();
    let refusal = "the room is full ".repeat(5_000);
    say(&mut host, &refusal).await;
    // As the relay does.
    host.shutdown().await.unwrap();
    drop(host);
    let mut heard = String::new();
    soon("the end", guest.read_to_string(&mut heard))
        .await
        .unwrap();
    assert_eq!(heard, refusal);
}

#[tokio::test]
async fn when_the_guest_leaves_the_host_sees_the_end() {
    let (door, mut guests) = door(&on(HERE)).await;
    let mut ways = reach(&door.ticket(), &on(HERE), false).unwrap().streams;
    let mut guest = soon("the guest is connected", ways.recv()).await.unwrap();
    say(&mut guest, "bye").await;
    // As when the session ends: both go at once.
    drop((guest, ways));
    let mut host = soon("the host sees them", guests.recv()).await.unwrap();
    let mut heard = String::new();
    soon("the end", host.read_to_string(&mut heard))
        .await
        .unwrap();
    assert_eq!(heard, "bye");
}

#[tokio::test]
async fn a_closed_door_lets_nobody_in_and_everybody_out() {
    let (door, mut guests) = door(&on(HERE)).await;
    let ticket = door.ticket();
    let mut ways = reach(&ticket, &on(HERE), false).unwrap().streams;
    let mut guest = soon("the guest is connected", ways.recv()).await.unwrap();
    say(&mut guest, "hello").await;
    let _host = soon("the host sees them", guests.recv()).await.unwrap();
    drop(door);
    let mut heard = Vec::new();
    let ended = soon("the end", guest.read_to_end(&mut heard)).await;
    assert!(
        ended.is_err() && heard.is_empty(),
        "the relay did not say goodbye: {ended:?}"
    );
    let mut late = reach(&ticket, &on(HERE), false).unwrap().streams;
    assert!(timeout(Duration::from_secs(3), late.recv()).await.is_err());
}

/// The host's laptop goes from one network to another in the middle of the film.
#[tokio::test]
async fn the_guest_finds_the_host_on_another_network() {
    let meeting = meeting().await;
    let settings = Settings {
        meeting_servers: vec![meeting.server.clone()],
        ..on(HERE)
    };
    let place = Arc::new(Mutex::new(vec![HERE]));
    let look = place.clone();
    let (serve, mut guests) = unbounded_channel();
    let (beside, mut calls) = unbounded_channel();
    let serve = Serve {
        first: Box::new(move |stream| drop(serve.send(stream))),
        beside: Box::new(move |stream| drop(beside.send(stream))),
    };
    let door = Door::open_where(
        &settings,
        Box::new(move || look.lock().unwrap().clone()),
        serve,
    )
    .await
    .unwrap();

    let mut reached = reach(&door.ticket(), &settings, false).unwrap();
    let ways = &mut reached.streams;
    let mut guest = soon("the guest is connected", ways.recv()).await.unwrap();
    say(&mut guest, "hello").await;
    let mut host = soon("the host sees them", guests.recv()).await.unwrap();
    hear(&mut host, "hello").await;
    let mut call = soon("room for a call", reached.beside.open())
        .await
        .unwrap();
    say(&mut call, "ring").await;
    let mut theirs = soon("the call", calls.recv()).await.unwrap();
    hear(&mut theirs, "ring").await;

    *place.lock().unwrap() = vec![IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2))];
    let mut nothing = Vec::new();
    let _ = soon("the old way ends", guest.read_to_end(&mut nothing)).await;
    let _ = soon("so does the call", call.read_to_end(&mut nothing)).await;
    drop((guest, host));
    // Whoever asks before there is a new one gets it from that one.
    let again = reached.beside.clone();
    let again = tokio::spawn(async move { again.open().await });
    let mut guest = soon("there is a new one", ways.recv()).await.unwrap();
    say(&mut guest, "still here").await;
    let mut host = soon("the host sees them again", guests.recv())
        .await
        .unwrap();
    hear(&mut host, "still here").await;
    let mut call = soon("a call again", again).await.unwrap().unwrap();
    say(&mut call, "ring again").await;
    let mut theirs = soon("the call again", calls.recv()).await.unwrap();
    hear(&mut theirs, "ring again").await;
}

#[tokio::test]
async fn a_silent_guest_does_not_come_in() {
    let (door, mut guests) = door(&on(HERE)).await;
    let mut ways = reach(&door.ticket(), &on(HERE), false).unwrap().streams;
    let mut guest = soon("the guest is connected", ways.recv()).await.unwrap();
    let mut nothing = Vec::new();
    let _ = soon("the host gives up on them", guest.read_to_end(&mut nothing)).await;
    assert!(guests.try_recv().is_err());
    sleep(Duration::from_millis(100)).await;
    assert!(guests.try_recv().is_err());
}

/// What belongs to a call comes and goes, and the room does not notice.
#[tokio::test]
async fn more_streams_go_beside_the_first() {
    let (serve, mut guests) = unbounded_channel();
    let (beside, mut calls) = unbounded_channel();
    let serve = move |stream| drop(serve.send(stream));
    let beside = move |stream| drop(beside.send(stream));
    let door = Door::open(&on(HERE), serve, beside).await.unwrap();
    let Reached {
        mut streams,
        beside,
    } = reach(&door.ticket(), &on(HERE), false).unwrap();
    let mut guest = soon("the guest is connected", streams.recv())
        .await
        .unwrap();
    say(&mut guest, "hello").await;
    let mut host = soon("the host sees them", guests.recv()).await.unwrap();
    hear(&mut host, "hello").await;

    // More of them than may be open at once.
    for _ in 0..10 {
        let mut call = soon("a stream", beside.open()).await.unwrap();
        say(&mut call, "ring").await;
        let mut theirs = soon("the call", calls.recv()).await.unwrap();
        hear(&mut theirs, "ring").await;
        say(&mut theirs, "yes?").await;
        hear(&mut call, "yes?").await;
        drop(theirs);
        let mut rest = Vec::new();
        soon("the end", call.read_to_end(&mut rest)).await.unwrap();
        assert!(rest.is_empty());
    }
    // Nobody reads what comes on this one, and the room goes on.
    let mut full = soon("a stream", beside.open()).await.unwrap();
    let flood = vec![0; 2_000_000];
    let stuck = timeout(Duration::from_millis(500), full.write_all(&flood)).await;
    assert!(stuck.is_err());
    let film = "abcdefgh".repeat(200_000);
    tokio::join!(say(&mut guest, &film), hear(&mut host, &film));
    assert!(guests.try_recv().is_err());

    drop((guest, streams));
    let gone = soon("nobody tries any more", async {
        while beside.open().await.is_some() {}
    });
    gone.await;
}

/// Those from before a call could go this way.
#[tokio::test]
async fn an_older_guest_gets_in() {
    let (door, mut guests) = door(&on(HERE)).await;
    let host = Ticket::read(&door.ticket(), &on(HERE)).unwrap().door;
    let endpoint = open(&on(HERE), &[], SecretKey::generate(), &[HERE])
        .await
        .unwrap();
    let connection = soon("they connect", endpoint.connect(host, ONE_STREAM))
        .await
        .unwrap();
    let (mut send, _recv) = connection.open_bi().await.unwrap();
    send.write_all(b"hello").await.unwrap();
    let mut host = soon("the host sees them", guests.recv()).await.unwrap();
    hear(&mut host, "hello").await;
    endpoint.close().await;
}

#[tokio::test]
async fn an_older_host_is_not_asked_for_more() {
    let endpoint = open(&on(HERE), &[], SecretKey::generate(), &[HERE])
        .await
        .unwrap();
    endpoint.set_alpns(vec![ONE_STREAM.to_vec()]);
    let ticket = Ticket {
        door: endpoint.id(),
        meeting: None,
        addresses: endpoint.bound_sockets(),
    };
    let mut reached = reach(&ticket.write(), &on(HERE), false).unwrap();
    let host = async {
        let connection = endpoint.accept().await.unwrap().await.unwrap();
        let (_send, mut recv) = connection.accept_bi().await.unwrap();
        let mut heard = [0; 5];
        recv.read_exact(&mut heard).await.unwrap();
        assert_eq!(&heard, b"hello");
        connection
    };
    let guest = async {
        let mut guest = reached.streams.recv().await.unwrap();
        say(&mut guest, "hello").await;
        guest
    };
    let (_connection, _guest) = soon("they connect", async { tokio::join!(host, guest) }).await;
    let none = timeout(Duration::from_millis(300), reached.beside.open()).await;
    assert!(none.is_err());
    endpoint.close().await;
}
