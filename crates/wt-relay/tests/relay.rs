//! What the original cannot show: how a relay ends, and what a second one on the same port does.

use std::net::Ipv4Addr;
use std::process::{Command, Stdio};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use wt_relay::{Relay, RelayConfig, answers};

async fn relay(port: u16) -> Relay {
    let config = RelayConfig {
        port,
        ..RelayConfig::default()
    };
    Relay::start(config).await.unwrap()
}

async fn ask(port: u16, target: &str) -> TcpStream {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    let request = format!("GET {target} HTTP/1.1\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    stream
}

async fn read(mut stream: TcpStream) -> String {
    let mut answer = String::new();
    let read = stream.read_to_string(&mut answer);
    let read = timeout(Duration::from_secs(5), read).await;
    read.expect("the connection ends").unwrap();
    answer
}

#[tokio::test]
async fn dropping_it_ends_held_polls_and_frees_the_port() {
    let first = relay(0).await;
    let port = first.port();
    let joined = read(ask(port, "/r/ROOM/poll?id=a&name=a&v=3.6").await).await;
    assert!(joined.ends_with(r#"[{"type":"presence","event":"join","who":"a","members":["a"]}]"#));
    let held = ask(port, "/r/ROOM/poll?id=a&name=a&v=3.6").await;
    let unfinished = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    let quiet = timeout(Duration::from_millis(100), held.peek(&mut [0])).await;
    assert!(quiet.is_err());

    drop(first);
    // No wait in between: the port is free as soon as the relay is gone.
    let second = relay(port).await;
    assert_eq!(second.port(), port);
    assert_eq!(read(held).await, "");
    assert_eq!(read(unfinished).await, "");
    // Nobody is left from before.
    let joined = read(ask(port, "/r/ROOM/poll?id=b&name=b&v=3.6").await).await;
    assert!(joined.ends_with(r#""members":["b"]}]"#));
}

/// On Windows a program gets our open sockets unless we say no, and `cloudflared` is one.
#[tokio::test]
async fn a_program_started_meanwhile_holds_no_connection() {
    let relay = relay(0).await;
    let port = relay.port();
    // One whole answer first, so that the connection opened before it has been accepted too.
    let unfinished = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    assert!(answers(port).await);
    let mut program = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "a_program"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();

    drop(relay);
    assert_eq!(read(unfinished).await, "");
    assert!(program.try_wait().unwrap().is_none(), "it still runs");
    program.kill().unwrap();
    program.wait().unwrap();
}

#[test]
#[ignore = "the program of the test above"]
fn a_program() {
    std::thread::sleep(Duration::from_secs(30));
}

#[tokio::test]
async fn a_port_in_use_is_left_alone() {
    let first = relay(0).await;
    let second = relay(first.port()).await;
    assert_ne!(first.port(), second.port());
    assert!(answers(first.port()).await);
    assert!(answers(second.port()).await);
}

#[tokio::test]
async fn answers_only_where_a_relay_is() {
    let relay = relay(0).await;
    let port = relay.port();
    assert!(answers(port).await);
    drop(relay);
    assert!(!answers(port).await);
}
