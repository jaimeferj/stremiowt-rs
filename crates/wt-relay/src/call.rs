//! The relay of a call is another program on this computer. Here is only the way in: what comes for `/call/` goes on
//! to it, so that a call needs no other address than the room's. Nothing of it is read or kept.

use std::io;
use std::net::Ipv4Addr;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, copy, split};
use tokio::net::TcpStream;
use tokio::time::timeout;
use wt_ports::BoxStream;
use wt_protocol::MAX_HEAD;

use crate::Shared;
use crate::http::{Request, TEXT, read_head, respond};

/// Everybody has one connection, and two for a moment after a new start.
pub(crate) const MAX_CALLERS: usize = 64;

/// How long somebody who came directly may take to say what they want.
const ASKS_WITHIN: Duration = Duration::from_secs(10);

/// How long the call's relay may take to answer. It is on this computer.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);

const PLACE: &str = "/call/";

/// `None` when this is not for the call's relay, or there is no call.
pub(crate) fn port(request: &Request<'_>, shared: &Shared) -> Option<u16> {
    request
        .path
        .starts_with(PLACE)
        .then(|| shared.call_relay())?
}

/// Somebody who came directly, on a stream that is only for the call: nothing else of ours can be asked for on it.
pub(crate) async fn serve(mut stream: BoxStream, shared: &Shared) {
    let Ok(Ok(head)) = timeout(ASKS_WITHIN, head_of(&mut stream)).await else {
        return;
    };
    let Some(request) = Request::parse(&head) else {
        return;
    };
    // A broken connection and a request that gets no answer end alike.
    let _ = match port(&request, shared) {
        Some(port) => pass_on(&mut stream, shared, port, &request).await,
        None => respond(&mut stream, "404 Not Found", TEXT, "").await,
    };
    let _ = stream.shutdown().await;
}

/// [`read_head`] for a stream that cannot be looked at without reading it. A byte at a time, because what follows is
/// already for the call's relay.
async fn head_of(stream: &mut BoxStream) -> io::Result<String> {
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if head.len() >= MAX_HEAD {
            return Err(io::ErrorKind::InvalidData.into());
        }
        head.push(char::from(stream.read_u8().await?));
    }
    Ok(head)
}

pub(crate) async fn pass_on<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    shared: &Shared,
    port: u16,
    request: &Request<'_>,
) -> io::Result<()> {
    if !request.wants_websocket() {
        // Before it uses a relay, iroh sees whether it answers at all. This must not reach the other program: a tunnel
        // may send the next request, for a room, on the same connection.
        return respond(stream, "200 OK", TEXT, "").await;
    }
    if request.path != "/call/relay" {
        return respond(stream, "404 Not Found", TEXT, "").await;
    }
    let Ok(_seat) = shared.callers.try_acquire() else {
        return respond(stream, "503 Service Unavailable", TEXT, "").await;
    };
    let asked = request.head.replacen(PLACE, "/", 1);
    let Ok(Ok((mut relay, answer))) = timeout(ANSWERS_WITHIN, ask(port, &asked)).await else {
        return respond(stream, "502 Bad Gateway", TEXT, "").await;
    };
    if !answer.starts_with("HTTP/1.1 101 ") {
        return respond(stream, "403 Forbidden", TEXT, "").await;
    }
    stream.write_all(&bytes(&answer)).await?;
    let (mut from_caller, mut to_caller) = split(stream);
    let (mut from_relay, mut to_relay) = relay.split();
    // The first end is the end of both: the other side may have nothing more to say, and would keep its seat.
    tokio::select! {
        done = copy(&mut from_caller, &mut to_relay) => done?,
        done = copy(&mut from_relay, &mut to_caller) => done?,
    };
    Ok(())
}

/// A connection to the call's relay, and its answer.
async fn ask(port: u16, head: &str) -> io::Result<(TcpStream, String)> {
    let mut relay = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
    let _ = relay.set_nodelay(true);
    relay.write_all(&bytes(head)).await?;
    let answer = read_head(&mut relay).await?;
    Ok((relay, answer.ok_or(io::ErrorKind::UnexpectedEof)?))
}

/// [`read_head`] gives a character for each byte.
fn bytes(head: &str) -> Vec<u8> {
    head.chars().map(|c| c as u8).collect()
}
