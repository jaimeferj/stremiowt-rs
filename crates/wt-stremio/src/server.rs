//! The server on 127.0.0.1 that Stremio's page loads our script from and then talks to.
//!
//! Every program on this computer can reach it, and so can every website open in a browser. It answers only a request
//! that knows the secret, comes from Stremio's page and was made by a program of the same user. All others get nothing,
//! not even an error: the connection closes.
//!
//! With another secret, this program itself can ask Stremio's streaming server about a torrent here: our Stremio is not
//! at the usual port, where somebody else's may be.

use std::fs;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::os::unix::fs::MetadataExt;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tracing::{debug, info, warn};

use crate::link::Shared;
use crate::random_name;

/// Where Stremio's page comes from.
const ORIGIN: &str = "http://127.0.0.1:11470";
const MAX_HEAD: usize = 16 * 1024;
const HEAD_WITHIN: Duration = Duration::from_secs(5);
/// Requests that have not shown yet that they come from the page.
const MAX_STRANGERS: usize = 32;
const MAX_MESSAGE: usize = 64 << 20;
/// More than anybody waits for the streaming server.
const STREAMING_WITHIN: Duration = Duration::from_secs(10);

pub struct Server {
    listener: TcpListener,
    port: u16,
    secret: String,
    /// Every script in Stremio's page can read the one above, so this is another.
    streaming_secret: String,
}

impl Server {
    pub async fn bind() -> io::Result<Server> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        Ok(Server {
            port: listener.local_addr()?.port(),
            listener,
            secret: random_name(),
            streaming_secret: random_name(),
        })
    }

    pub fn script_address(&self) -> String {
        format!("http://127.0.0.1:{}/{}/page.js", self.port, self.secret)
    }

    pub fn streaming_address(&self) -> String {
        format!("http://127.0.0.1:{}/{}", self.port, self.streaming_secret)
    }

    /// Never ends by itself. When it is stopped, its connections close.
    pub async fn run(self, script: String, shared: Arc<Shared>) {
        let expected = Arc::new(Expected {
            host: format!("127.0.0.1:{}", self.port),
            script_path: format!("/{}/page.js", self.secret),
            link_path: format!("/{}/link", self.secret),
            streaming_path: format!("/{}", self.streaming_secret),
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
    streaming_path: String,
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
        if request.only("host") != Some(&self.host) {
            return Err("it is for somebody else".into());
        }
        if let Some(path) = self.streaming(request.path) {
            // Our own process sends neither, and a browser one of them at least.
            if request.has("origin") || request.has("sec-fetch-site") {
                return Err("it is from a browser".into());
            }
            let port = shared
                .extras
                .streaming_port()
                .ok_or("Stremio is not there")?;
            return Ok(timeout(STREAMING_WITHIN, pass_on(path, port, &mut stream)).await??);
        }
        if request.only("origin") != Some(ORIGIN) {
            return Err("it is not from Stremio's page".into());
        }
        if shared.is_released() {
            return Err("the page was given back".into());
        }
        let _ = stream.set_nodelay(true);
        if is_same(request.path, &self.script_path) {
            // The hook says it when it asks whether we are here.
            if let Some(why) = request.only("x-wt-no-folder") {
                warn!(
                    "no folder for the server of our Stremio ({why}): it shares films and settings with any other Stremio"
                );
            }
            if let Some(what) = request.only("x-wt-no-page") {
                warn!("Stremio's page did not come ({what})");
            }
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/javascript; charset=utf-8\r\nContent-Length: {}\r\n\
                 Access-Control-Allow-Origin: {ORIGIN}\r\nCache-Control: no-store\r\n\
                 X-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{}",
                self.script.len(),
                self.script
            );
            stream.write_all(answer.as_bytes()).await?;
            stream.shutdown().await?;
        } else if let (path, again) = is_again(request.path)
            && is_same(path, &self.link_path)
        {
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
            talk(shared, socket, again).await;
        } else {
            return Err("it does not know the secret".into());
        }
        Ok(())
    }

    /// What is asked of the streaming server, if it is one of the two things that `wt-session` asks.
    fn streaming<'a>(&self, path: &'a str) -> Option<&'a str> {
        let (secret, path) = path.split_at_checked(self.streaming_path.len())?;
        (is_same(secret, &self.streaming_path) && is_about_a_torrent(path)).then_some(path)
    }
}

/// Talks with a page until it goes away or another one takes its place.
async fn talk(shared: &Shared, socket: WebSocketStream<TcpStream>, again: bool) {
    let (mut to_page, mut from_page) = socket.split();
    let Some((number, mut orders)) = shared.attach(again) else {
        return;
    };
    let write = async {
        while let Some(order) = orders.recv().await {
            if to_page.send(Message::text(order)).await.is_err() {
                break;
            }
        }
    };
    let read = async {
        loop {
            match from_page.next().await {
                Some(Ok(Message::Text(text))) => shared.heard(number, text.as_str()),
                Some(Ok(_)) => {}
                Some(Err(e)) => break info!("the page's connection broke: {e}"),
                None => break,
            }
        }
    };
    tokio::select! {
        () = write => {}
        () = read => {}
    }
    shared.detach(number);
}

/// `/{hash}/remove` or `/{hash}/{file}/stats.json`.
fn is_about_a_torrent(path: &str) -> bool {
    let mut parts = path.split('/');
    let hash = parts.next().and(parts.next()).unwrap_or_default();
    let is_hash = hash.len() == 40 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let is_file = |file: &str| file.parse::<i32>().is_ok_and(|n| n.to_string() == file);
    is_hash
        && match (parts.next(), parts.next(), parts.next()) {
            (Some("remove"), None, _) => true,
            (Some(file), Some("stats.json"), None) => is_file(file),
            _ => false,
        }
}

/// Through the proxy that the hook has in Stremio's server: at that address it can only be our Stremio that answers.
async fn pass_on(path: &str, port: u16, to: &mut TcpStream) -> io::Result<()> {
    let mut stremio = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
    let host = ORIGIN.trim_start_matches("http://");
    let request =
        format!("GET {ORIGIN}{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stremio.write_all(request.as_bytes()).await?;
    tokio::io::copy(&mut stremio, to).await?;
    to.shutdown().await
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

    fn has(&self, name: &str) -> bool {
        self.headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(name))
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

/// The path without what the page adds when it was connected before.
fn is_again(path: &str) -> (&str, bool) {
    match path.strip_suffix("?again") {
        Some(path) => (path, true),
        None => (path, false),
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
