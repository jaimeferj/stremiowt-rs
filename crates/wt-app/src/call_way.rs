//! How the call of somebody who came directly reaches the host's relay. Our end of the call gets one address on this
//! computer that stays the same for as long as they are in the room, and each connection to it goes on over the direct
//! connection, or through the tunnel if that is what works. `docs/CALLS.md`.

use std::io;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::{BoxFuture, select_ok};
use reqwest::{Client, StatusCode, redirect};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt, copy, split};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use wt_direct::Beside;
use wt_ports::BoxStream;
use wt_protocol::MAX_HEAD;

/// For what is said on this computer.
const ASKS_WITHIN: Duration = Duration::from_secs(5);
/// Before the tunnel is tried too, which is there for when the direct connection is not.
const HEAD_START: Duration = Duration::from_millis(500);
/// Our end of the call gives up after 10 s, and then waits longer each time before it asks again.
const FINDS_WITHIN: Duration = Duration::from_secs(8);

/// Our end of the call has one, and a second for a moment when it connects again or asks whether the relay answers.
const AT_ONCE: usize = 16;

/// The only thing to ask for, as iroh does after the room's address and `/call/`.
const RELAY: &str = "/call/relay";

struct Ways {
    beside: Beside,
    /// The room's own address, if it has one.
    tunnel: Option<String>,
    http: Client,
}

/// The address for our end of the call, and what has to run for as long as it is used. Call it from within the runtime.
pub fn open(
    beside: Beside,
    tunnel: Option<String>,
) -> io::Result<(String, impl Future<Output = ()> + Send + 'static)> {
    // An invite was checked for its address, and a redirect would lead to anybody's.
    let http = Client::builder()
        .http1_only()
        .redirect(redirect::Policy::none())
        .build()
        .map_err(io::Error::other)?;
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let listener = TcpListener::from_std(listener)?;
    let address = format!("http://{}", listener.local_addr()?);
    let ways = Arc::new(Ways {
        beside,
        tunnel,
        http,
    });
    Ok((address, accept(listener, ways)))
}

async fn accept(listener: TcpListener, ways: Arc<Ways>) {
    let mut callers = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept(), if callers.len() < AT_ONCE => match accepted {
                Ok((mut caller, _)) => {
                    #[cfg(windows)]
                    wt_relay::keep_from_programs(&caller);
                    let ways = ways.clone();
                    callers.spawn(async move {
                        if let Err(error) = ways.carry(&mut caller).await {
                            tracing::debug!(%error, "a connection of the call ended");
                        }
                    });
                }
                Err(error) => {
                    tracing::warn!(%error, "connection of the call not accepted");
                    sleep(Duration::from_millis(100)).await;
                }
            },
            Some(_) = callers.join_next() => {}
        }
    }
}

impl Ways {
    async fn carry(&self, caller: &mut TcpStream) -> io::Result<()> {
        let _ = caller.set_nodelay(true);
        let head = timeout(ASKS_WITHIN, head_of(caller)).await??;
        if !asks_for_the_relay(&head) {
            // Before it uses a relay, iroh sees whether it answers at all.
            return respond(caller, "200 OK").await;
        }
        let Ok(Ok((relay, answer))) = timeout(FINDS_WITHIN, self.find(&head)).await else {
            tracing::info!("no way to the relay of the call");
            return respond(caller, "502 Bad Gateway").await;
        };
        caller.write_all(&bytes(&answer)).await?;
        let (mut from_caller, mut to_caller) = caller.split();
        let (mut from_relay, mut to_relay) = split(relay);
        // The first end is the end of both, and our end of the call asks again.
        tokio::select! {
            done = copy(&mut from_caller, &mut to_relay) => done?,
            done = copy(&mut from_relay, &mut to_caller) => done?,
        };
        Ok(())
    }

    /// A connection to the relay by the first way that works, and what it answered.
    async fn find(&self, head: &str) -> io::Result<(BoxStream, String)> {
        let direct: BoxFuture<'_, _> = Box::pin(self.directly(head));
        let tunnel: BoxFuture<'_, _> = Box::pin(async {
            sleep(HEAD_START).await;
            self.by_tunnel(head).await
        });
        let ((found, way), _) = select_ok([direct, tunnel]).await?;
        tracing::info!(way, "reached the relay of the call");
        Ok(found)
    }

    async fn directly(&self, head: &str) -> io::Result<((BoxStream, String), &'static str)> {
        let stream = self.beside.open().await;
        let mut stream = stream.ok_or(io::ErrorKind::NotConnected)?;
        stream.write_all(&bytes(head)).await?;
        let answer = head_of(&mut stream).await?;
        if !answer.starts_with("HTTP/1.1 101 ") {
            return Err(io::ErrorKind::ConnectionRefused.into());
        }
        Ok(((stream, answer), "direct"))
    }

    async fn by_tunnel(&self, head: &str) -> io::Result<((BoxStream, String), &'static str)> {
        let server = self.tunnel.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        let mut request = self
            .http
            .get(format!("{}{RELAY}", server.trim_end_matches('/')));
        for (name, value) in fields(head) {
            // That one is ours, and the tunnel goes by it.
            if !name.eq_ignore_ascii_case("host") {
                request = request.header(name, value);
            }
        }
        let answer = request.send().await.map_err(io::Error::other)?;
        if answer.status() != StatusCode::SWITCHING_PROTOCOLS {
            return Err(io::ErrorKind::ConnectionRefused.into());
        }
        let mut head = "HTTP/1.1 101 Switching Protocols\r\n".to_owned();
        for (name, value) in answer.headers() {
            if let Ok(value) = value.to_str() {
                head += &format!("{name}: {value}\r\n");
            }
        }
        head += "\r\n";
        let stream = answer.upgrade().await.map_err(io::Error::other)?;
        Ok(((Box::new(stream), head), "tunnel"))
    }
}

fn asks_for_the_relay(head: &str) -> bool {
    let target = head.strip_prefix("GET ").and_then(|rest| {
        let (target, _) = rest.split_once(' ')?;
        Some(target)
    });
    target == Some(RELAY)
        && fields(head).any(|(name, value)| {
            name.eq_ignore_ascii_case("upgrade") && value.eq_ignore_ascii_case("websocket")
        })
}

fn fields(head: &str) -> impl Iterator<Item = (&str, &str)> {
    let lines = head.split("\r\n").skip(1);
    lines.filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        Some((name.trim(), value.trim()))
    })
}

/// Everything up to the empty line, one character per byte. A byte at a time, because what follows is not for us.
async fn head_of(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<String> {
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if head.len() >= MAX_HEAD {
            return Err(io::ErrorKind::InvalidData.into());
        }
        head.push(char::from(stream.read_u8().await?));
    }
    Ok(head)
}

fn bytes(head: &str) -> Vec<u8> {
    head.chars().map(|c| c as u8).collect()
}

async fn respond(caller: &mut TcpStream, status: &str) -> io::Result<()> {
    let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    caller.write_all(answer.as_bytes()).await
}
