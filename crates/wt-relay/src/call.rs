//! The relay of a call is another program on this computer. Here is only the way in: what comes for `/call/` goes on
//! to it, so that a call needs no other address than the room's. Nothing of it is read or kept.

use std::io;
use std::net::Ipv4Addr;

use tokio::io::{AsyncWriteExt, copy_bidirectional};
use tokio::net::TcpStream;

use crate::Shared;
use crate::http::{Request, TEXT, read_head, respond};

/// Everybody has one connection, and two for a moment after a new start.
pub(crate) const MAX_CALLERS: usize = 64;

const PLACE: &str = "/call/";

/// `None` when this is not for the call's relay, or there is no call.
pub(crate) fn port(request: &Request<'_>, shared: &Shared) -> Option<u16> {
    request
        .path
        .starts_with(PLACE)
        .then(|| shared.call_relay())?
}

pub(crate) async fn pass_on(
    stream: &mut TcpStream,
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
    let Ok(mut relay) = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await else {
        return respond(stream, "502 Bad Gateway", TEXT, "").await;
    };
    let _ = relay.set_nodelay(true);
    let asked = request.head.replacen(PLACE, "/", 1);
    relay.write_all(&bytes(&asked)).await?;
    let Some(answer) = read_head(&mut relay).await? else {
        return respond(stream, "502 Bad Gateway", TEXT, "").await;
    };
    if !answer.starts_with("HTTP/1.1 101 ") {
        return respond(stream, "403 Forbidden", TEXT, "").await;
    }
    stream.write_all(&bytes(&answer)).await?;
    copy_bidirectional(stream, &mut relay).await?;
    Ok(())
}

/// [`read_head`] gives a character for each byte.
fn bytes(head: &str) -> Vec<u8> {
    head.chars().map(|c| c as u8).collect()
}
