//! The way in for a call: what goes on to its relay, and what never does.

use std::net::Ipv4Addr;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use wt_relay::{Relay, RelayConfig};

const JOIN: &str = "GET /call/relay HTTP/1.1\r\nHost: a.example\r\nUpgrade: websocket\r\nAuthorization: Bearer secret\r\n\r\n";
const WELCOME: &str = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n";

async fn relay() -> Relay {
    let config = RelayConfig {
        port: 0,
        ..RelayConfig::default()
    };
    Relay::start(config).await.unwrap()
}

/// What stands in for the relay of a call.
async fn other() -> (TcpListener, u16) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    (listener, port)
}

async fn ask(relay: &Relay, request: &str) -> TcpStream {
    let at = (Ipv4Addr::LOCALHOST, relay.port());
    let mut stream = TcpStream::connect(at).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    stream
}

async fn all(stream: &mut TcpStream) -> String {
    let mut answer = String::new();
    let read = stream.read_to_string(&mut answer);
    let read = timeout(Duration::from_secs(5), read).await;
    read.expect("the connection ends").unwrap();
    answer
}

async fn next(stream: &mut TcpStream, length: usize) -> String {
    let mut seen = vec![0; length];
    let read = stream.read_exact(&mut seen);
    timeout(Duration::from_secs(5), read)
        .await
        .expect("it arrives")
        .unwrap();
    String::from_utf8(seen).unwrap()
}

#[tokio::test]
async fn a_connection_goes_on_to_the_relay_of_the_call() {
    let relay = relay().await;
    let (listener, port) = other().await;
    relay.set_call_relay(Some(port));

    let mut caller = ask(&relay, JOIN).await;
    let (mut other, _) = listener.accept().await.unwrap();
    let expected = JOIN.replace("/call/relay", "/relay");
    assert_eq!(next(&mut other, expected.len()).await, expected);

    // Its first words may come right behind the head.
    let welcome = format!("{WELCOME}hello");
    other.write_all(welcome.as_bytes()).await.unwrap();
    assert_eq!(next(&mut caller, welcome.len()).await, welcome);
    caller.write_all(b"to the call").await.unwrap();
    assert_eq!(next(&mut other, 11).await, "to the call");
    other.write_all(b"from the call").await.unwrap();
    assert_eq!(next(&mut caller, 13).await, "from the call");
    drop(caller);
    assert_eq!(all(&mut other).await, "");

    // Whoever is quiet hears of the end too, and does not keep their seat.
    let mut caller = ask(&relay, JOIN).await;
    let (mut other, _) = listener.accept().await.unwrap();
    other.write_all(WELCOME.as_bytes()).await.unwrap();
    assert_eq!(next(&mut caller, WELCOME.len()).await, WELCOME);
    drop(other);
    assert_eq!(all(&mut caller).await, "");
}

#[tokio::test]
async fn nothing_else_reaches_it() {
    let relay = relay().await;
    let (listener, port) = other().await;
    relay.set_call_relay(Some(port));

    let looks = all(&mut ask(&relay, "GET /call/anything HTTP/1.1\r\n\r\n").await).await;
    assert!(looks.starts_with("HTTP/1.1 200 OK\r\n"), "{looks}");
    for request in [
        JOIN.replace("/call/relay", "/call/other"),
        JOIN.replace("/call/relay", "/call/../relay"),
    ] {
        let refused = all(&mut ask(&relay, &request).await).await;
        assert!(refused.starts_with("HTTP/1.1 404 "), "{refused}");
    }
    let unseen = timeout(Duration::from_millis(100), listener.accept()).await;
    assert!(unseen.is_err());
    // A room is still a room.
    let poll = "GET /r/ROOM/poll?id=a&name=a&v=3.6 HTTP/1.1\r\n\r\n";
    let joined = all(&mut ask(&relay, poll).await).await;
    assert!(joined.contains(r#""event":"join""#), "{joined}");
}

/// Whoever is refused gets a whole answer and no open connection: a tunnel would send the next request on it.
#[tokio::test]
async fn a_refused_connection_ends() {
    let relay = relay().await;
    let (listener, port) = other().await;
    relay.set_call_relay(Some(port));
    let mut caller = ask(&relay, JOIN).await;
    let (mut other, _) = listener.accept().await.unwrap();
    let refused = b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n";
    other.write_all(refused).await.unwrap();
    let answer = all(&mut caller).await;
    assert!(answer.starts_with("HTTP/1.1 403 "), "{answer}");

    drop(listener);
    let answer = all(&mut ask(&relay, JOIN).await).await;
    assert!(answer.starts_with("HTTP/1.1 502 "), "{answer}");
}

#[tokio::test]
async fn without_a_call_it_is_an_address_like_any_other() {
    let relay = relay().await;
    let unknown = all(&mut ask(&relay, "GET /anything HTTP/1.1\r\n\r\n").await).await;
    assert!(unknown.starts_with("HTTP/1.1 404 "), "{unknown}");
    assert_eq!(all(&mut ask(&relay, JOIN).await).await, unknown);
    relay.set_call_relay(Some(1));
    relay.set_call_relay(None);
    assert_eq!(all(&mut ask(&relay, JOIN).await).await, unknown);
}

/// Whoever came directly asks for it on a stream that is only for that.
#[tokio::test]
async fn a_direct_stream_leads_to_the_call_and_to_nothing_else() {
    let relay = relay().await;
    let asks = async |request: &str| {
        let (mut caller, ours) = duplex(1024);
        relay.serve_call(Box::new(ours));
        caller.write_all(request.as_bytes()).await.unwrap();
        caller
    };
    let refused = async |request: &str| {
        let mut answer = String::new();
        let mut caller = asks(request).await;
        let read = timeout(Duration::from_secs(5), caller.read_to_string(&mut answer)).await;
        read.expect("the connection ends").unwrap();
        assert!(answer.starts_with("HTTP/1.1 404 "), "{answer}");
    };
    refused(JOIN).await;

    let (listener, port) = other().await;
    relay.set_call_relay(Some(port));
    // The host's own computer is not a way around the rules of the room.
    refused("GET /r/ROOM/poll?id=a&name=a&v=3.6 HTTP/1.1\r\n\r\n").await;
    refused(&JOIN.replace("/call/relay", "/call/../relay")).await;

    let mut caller = asks(&format!("{JOIN}first words")).await;
    let (mut other, _) = listener.accept().await.unwrap();
    let head = JOIN.replace("/call/relay", "/relay");
    assert_eq!(next(&mut other, head.len()).await, head);
    other.write_all(WELCOME.as_bytes()).await.unwrap();
    let mut seen = vec![0; WELCOME.len()];
    caller.read_exact(&mut seen).await.unwrap();
    assert_eq!(seen, WELCOME.as_bytes());
    assert_eq!(next(&mut other, 11).await, "first words");
    drop(caller);
    assert_eq!(all(&mut other).await, "");
}
