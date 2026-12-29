//! The server on 127.0.0.1 that Stremio's page loads our script from and then talks to.
//!
//! Every program on this computer can reach it, and so can every website open in a browser. It answers only a request
//! that knows the secret, comes from Stremio's page and was made by a program of the same user. All others get nothing,
//! not even an error: the connection closes.

use std::fs;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::os::unix::fs::MetadataExt;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tracing::{debug, warn};

use crate::link::Shared;
use crate::random_name;

/// Where Stremio's page comes from.
const ORIGIN: &str = "http://127.0.0.1:11470";
const MAX_HEAD: usize = 16 * 1024;
const HEAD_WITHIN: Duration = Duration::from_secs(5);
/// Requests that have not shown yet that they come from the page.
const MAX_STRANGERS: usize = 32;
const MAX_MESSAGE: usize = 64 << 20;

pub struct Server {
    listener: TcpListener,
    port: u16,
    secret: String,
}

impl Server {
    pub async fn bind() -> io::Result<Server> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        Ok(Server {
            port: listener.local_addr()?.port(),
            listener,
            secret: random_name(),
        })
    }

    pub fn script_address(&self) -> String {
        format!("http://127.0.0.1:{}/{}/page.js", self.port, self.secret)
    }

    /// Never ends by itself. When it is stopped, its connections close.
    pub async fn run(self, script: String, shared: Arc<Shared>) {
        let expected = Arc::new(Expected {
            host: format!("127.0.0.1:{}", self.port),
            script_path: format!("/{}/page.js", self.secret),
            link_path: format!("/{}/link", self.secret),
            script,
            strangers: Semaphore::new(MAX_STRANGERS),
        });
        let mut connections = JoinSet::new();
        loop {
            tokio::select! {
                accepted = self.listener.accept() => match accepted {
                    Ok((stream, peer)) => {
                        let (expected, shared) = (expected.clone(), shared.clone());
                        connections.spawn(async move {
                            if let Err(why) = expected.serve(stream, peer, &shared).await {
                                debug!("a connection got no answer: {why}");
                            }
                        });
                    }
                    Err(e) => {
                        warn!("cannot accept a connection: {e}");
                        sleep(Duration::from_millis(200)).await;
                    }
                },
                Some(_) = connections.join_next() => {}
            }
        }
    }
}

struct Expected {
    host: String,
    script_path: String,
    link_path: String,
    script: String,
    strangers: Semaphore,
}

impl Expected {
    async fn serve(
        &self,
        mut stream: TcpStream,
        peer: SocketAddr,
        shared: &Shared,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        // First, so that other users of the computer cannot even fill the places below.
        if !is_our_user(peer, stream.local_addr()?)? {
            return Err("it is from another user".into());
        }
        let head = {
            let _place = self.strangers.try_acquire()?;
            timeout(HEAD_WITHIN, read_head(&mut stream)).await??
        };
        let request = Request::parse(&head).ok_or("not a request we know")?;
        if request.only("host") != Some(&self.host) || request.only("origin") != Some(ORIGIN) {
            return Err("it is not from Stremio's page".into());
        }
        if shared.is_released() {
            return Err("the page was given back".into());
        }
        let _ = stream.set_nodelay(true);
        if is_same(request.path, &self.script_path) {
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/javascript; charset=utf-8\r\nContent-Length: {}\r\n\
                 Access-Control-Allow-Origin: {ORIGIN}\r\nCache-Control: no-store\r\n\
                 X-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{}",
                self.script.len(),
                self.script
            );
            stream.write_all(answer.as_bytes()).await?;
            stream.shutdown().await?;
        } else if is_same(request.path, &self.link_path) {
            let key = request.websocket_key().ok_or("not a WebSocket")?;
            let answer = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                 Sec-WebSocket-Accept: {}\r\n\r\n",
                derive_accept_key(key.as_bytes())
            );
            stream.write_all(answer.as_bytes()).await?;
            // WebKit sends a message in one frame, whatever its size.
            let config = WebSocketConfig::default()
                .max_message_size(Some(MAX_MESSAGE))
                .max_frame_size(Some(MAX_MESSAGE));
            let socket = WebSocketStream::from_raw_socket(stream, Role::Server, Some(config)).await;
            shared.talk(socket).await;
        } else {
            return Err("it does not know the secret".into());
        }
        Ok(())
    }
}

/// The headers, without a body: nothing that has one is for us.
async fn read_head(stream: &mut TcpStream) -> io::Result<String> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > MAX_HEAD || stream.read_buf(&mut head).await? == 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    String::from_utf8(head).map_err(|_| io::ErrorKind::InvalidData.into())
}

struct Request<'a> {
    path: &'a str,
    headers: Vec<(&'a str, &'a str)>,
}

impl<'a> Request<'a> {
    fn parse(head: &'a str) -> Option<Request<'a>> {
        let mut lines = head.trim_end().split("\r\n");
        let path = lines
            .next()?
            .strip_prefix("GET ")?
            .strip_suffix(" HTTP/1.1")?;
        let headers = lines
            .map(|line| {
                line.split_once(':')
                    .map(|(name, value)| (name, value.trim()))
            })
            .collect::<Option<_>>()?;
        Some(Request { path, headers })
    }

    /// `None` as well if it is there twice: a browser never does that.
    fn only(&self, name: &str) -> Option<&'a str> {
        let mut found = self
            .headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(name));
        let (_, value) = found.next()?;
        found.next().is_none().then_some(value)
    }

    fn websocket_key(&self) -> Option<&'a str> {
        let is_websocket = self.only("upgrade")?.eq_ignore_ascii_case("websocket")
            && self.only("sec-websocket-version")? == "13";
        is_websocket
            .then(|| self.only("sec-websocket-key"))
            .flatten()
    }
}

/// Takes the same time wherever the difference is.
fn is_same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

/// The kernel's list of connections says whose the other end is.
fn is_our_user(peer: SocketAddr, ours: SocketAddr) -> io::Result<bool> {
    let us = fs::metadata("/proc/self")?.uid();
    let owner = owner_in(&fs::read_to_string("/proc/net/tcp")?, peer, ours);
    Ok(owner == Some(us))
}

/// The user in the line of the connection `from` → `to`.
pub fn owner_in(connections: &str, from: SocketAddr, to: SocketAddr) -> Option<u32> {
    let hex = |address: SocketAddr| match address {
        // As the kernel prints it: the four bytes of the address as one number of this processor.
        SocketAddr::V4(a) => Some(format!(
            "{:08X}:{:04X}",
            u32::from_ne_bytes(a.ip().octets()),
            a.port()
        )),
        SocketAddr::V6(_) => None,
    };
    let (from, to) = (hex(from)?, hex(to)?);
    connections.lines().find_map(|line| {
        let mut fields = line.split_ascii_whitespace().skip(1);
        (fields.next()? == from && fields.next()? == to)
            .then(|| fields.nth(4)?.parse().ok())
            .flatten()
    })
}
