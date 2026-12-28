//! Where a relay listens and what its own check says. Uses fixed ports, so only for the sandbox.

use super::*;
use tokio::net::TcpListener;

pub const NAME: &str = "start: ports and addresses";

async fn reachable(address: [u8; 4], port: u16) -> bool {
    TcpStream::connect((Ipv4Addr::from(address), port))
        .await
        .is_ok()
}

/// Answers every connection with these bytes, or never.
async fn server(answer: Option<&'static str>) -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            tokio::spawn(async move {
                let Some(answer) = answer else {
                    return sleep(Duration::from_secs(60)).await;
                };
                let _ = stream.read(&mut [0; 4096]).await;
                let _ = stream.write_all(answer.as_bytes()).await;
            });
        }
    });
    port
}

pub async fn all(command: &[String]) -> (String, String) {
    let mut c = Case::new(0, Pace::REAL);
    let mut first = Peer::spawn(command, &["8787"]).await;
    c.note(&format!("asked for 8787, got {}", first.port()));
    let second = Peer::spawn(command, &["8787"]).await;
    c.note(&format!(
        "again: got another one, {}",
        ![0, 8787].contains(&second.port())
    ));
    let lan = Peer::spawn(command, &["8788", "lan"]).await;
    c.note(&format!("for the network: {}", lan.port()));
    for (name, peer) in [("first", &first), ("second", &second), ("lan", &lan)] {
        let (own, other) = (
            reachable([127, 0, 0, 1], peer.port()).await,
            reachable([127, 0, 0, 2], peer.port()).await,
        );
        c.note(&format!("{name}: on 127.0.0.1 {own}, on 127.0.0.2 {other}"));
    }

    const OK: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 28\r\n\r\nStremio Watch Together relay";
    const LONGER: &str =
        "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n<p>Stremio Watch Together relay</p>";
    const CASE: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 28\r\n\r\nstremio watch together relay";
    const MISSING: &str = "HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 28\r\n\r\nStremio Watch Together relay";
    for (name, port) in [
        ("itself", first.port()),
        ("another", second.port()),
        ("one for the network", lan.port()),
        ("a closed port", 9),
        ("the same text", server(Some(OK)).await),
        ("the text within another", server(Some(LONGER)).await),
        ("other case", server(Some(CASE)).await),
        ("404 with the text", server(Some(MISSING)).await),
        (
            "not HTTP",
            server(Some("Stremio Watch Together relay")).await,
        ),
        ("nothing", server(Some("")).await),
    ] {
        let found = first.answers(port).await;
        c.note(&format!("answers, {name}: {found}"));
    }
    let silent = server(None).await;
    let from = Instant::now();
    let found = first.answers(silent).await;
    let in_time = (2.5..4.5).contains(&from.elapsed().as_secs_f32());
    c.note(&format!("answers, silence: {found}, after 3 s: {in_time}"));
    drop(first);
    sleep(Duration::from_millis(200)).await;
    let next = Peer::spawn(command, &["8787"]).await;
    c.note(&format!("after the first is gone: {}", next.port()));
    (NAME.into(), c.text)
}
