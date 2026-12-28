//! As much HTTP/1.1 as `Relay.cs` knows, with its oddities: one request per connection, and silence for what it
//! cannot read.

use std::io;
use std::net::Shutdown;
use std::time::SystemTime;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use wt_protocol::{
    DEFAULT_NAME, MAX_BODY, MAX_HEAD, MAX_ID, MAX_NAME, PROTOCOL_VERSION, json, text,
};

use crate::Shared;
use crate::rooms::Poll;

/// What the relay says to anyone who does not ask for a room.
pub(crate) const GREETING: &str = "Stremio Watch Together relay";

const TEXT: &str = "text/plain; charset=utf-8";
const JSON: &str = "application/json; charset=utf-8";

pub(crate) async fn handle(mut stream: TcpStream, shared: &Shared) {
    let _ = stream.set_nodelay(true);
    // A broken connection and a request that gets no answer end alike.
    let _ = serve(&mut stream, shared).await;
    // Closing alone would reset the connection when the client sent more than was read, and it could lose the
    // answer. .NET shuts the connection down first, so the answer and its end go out before any reset.
    if let Ok(stream) = stream.into_std() {
        let _ = stream.shutdown(Shutdown::Both);
    }
}

async fn serve(stream: &mut TcpStream, shared: &Shared) -> io::Result<()> {
    let Some(head) = read_head(stream).await? else {
        return Ok(());
    };
    let Some(request) = Request::parse(&head) else {
        return Ok(());
    };
    let Some((room, action)) = request.route() else {
        let status = if request.path == "/" {
            "200 OK"
        } else {
            "404 Not Found"
        };
        return respond(stream, status, TEXT, &format!("{GREETING}\n")).await;
    };
    let room = room.to_ascii_uppercase();
    let id = request.query("id").unwrap_or_default();
    if !is_room(&room) || id.is_empty() || text::len_utf16(&id) > MAX_ID {
        return respond(stream, "400 Bad Request", TEXT, "bad room or id").await;
    }
    match (action, request.method) {
        ("poll", "GET") => poll(stream, shared, &request, &room, &id).await,
        ("send", "POST") => send(stream, shared, &request, &room, &id).await,
        _ => respond(stream, "405 Method Not Allowed", TEXT, "").await,
    }
}

async fn poll(
    stream: &mut TcpStream,
    shared: &Shared,
    request: &Request<'_>,
    room: &str,
    id: &str,
) -> io::Result<()> {
    if request.query("v").as_deref() != Some(PROTOCOL_VERSION) {
        return respond(stream, "409 Conflict", TEXT, PROTOCOL_VERSION).await;
    }
    let name = match request.query("name") {
        Some(name) if !text::is_blank(&name) => text::cut_utf16(&name, MAX_NAME),
        _ => DEFAULT_NAME.to_owned(),
    };
    let poll = shared.rooms().poll(room, id, &name, SystemTime::now());
    let answer = match poll {
        Poll::Full => return respond(stream, "403 Forbidden", TEXT, "salon plein").await,
        Poll::Answer(answer) => answer,
        // The connection is not watched meanwhile: like the original, a poll whose client is gone still counts as
        // one, and takes with it what arrives.
        Poll::Hold(waiter) => {
            let _ = tokio::time::timeout(shared.timings.hold, waiter.notified()).await;
            shared.rooms().release(room, id, &waiter, SystemTime::now())
        }
    };
    respond(stream, "200 OK", JSON, &answer).await
}

async fn send(
    stream: &mut TcpStream,
    shared: &Shared,
    request: &Request<'_>,
    room: &str,
    id: &str,
) -> io::Result<()> {
    let length = request.content_length;
    if length <= 0 || length > MAX_BODY {
        return respond(stream, "400 Bad Request", TEXT, "bad length").await;
    }
    let mut body = vec![0; length as usize];
    stream.read_exact(&mut body).await?;
    if !shared.rooms().seen(room, id, SystemTime::now()) {
        return respond(stream, "403 Forbidden", TEXT, "not in room").await;
    }
    let msg = match json::parse_msg(&String::from_utf8_lossy(&body)) {
        Ok(Some(msg)) => msg,
        Ok(None) => return respond(stream, "400 Bad Request", TEXT, "bad msg").await,
        Err(_) => return respond(stream, "400 Bad Request", TEXT, "bad json").await,
    };
    let sent = shared.rooms().send(room, id, msg, SystemTime::now());
    // Nesting that can be read but not written makes the original throw, and close without an answer.
    if sent.is_err() {
        return Ok(());
    }
    respond(stream, "204 No Content", TEXT, "").await
}

async fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &str) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await
}

/// Everything up to the empty line, one character per byte. None when it is too long or never ends. What follows
/// is left unread, because that decides how the connection closes.
async fn read_head(stream: &mut TcpStream) -> io::Result<Option<String>> {
    let mut head = Vec::new();
    let mut seen = vec![0; MAX_HEAD];
    while head.len() < MAX_HEAD {
        let new = stream.peek(&mut seen[..MAX_HEAD - head.len()]).await?;
        if new == 0 {
            return Ok(None);
        }
        let known = head.len();
        head.extend_from_slice(&seen[..new]);
        let from = known.saturating_sub(3);
        let end = head[from..]
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .map(|at| from + at + 4);
        head.truncate(end.unwrap_or(head.len()));
        stream.read_exact(&mut seen[..head.len() - known]).await?;
        if end.is_some() {
            return Ok(Some(head.into_iter().map(char::from).collect()));
        }
    }
    Ok(None)
}

struct Request<'a> {
    method: &'a str,
    path: &'a str,
    query: &'a str,
    /// 0 when missing or unreadable.
    content_length: i32,
}

impl<'a> Request<'a> {
    /// None when the first line has no space. Nothing looks at the HTTP version.
    fn parse(head: &'a str) -> Option<Self> {
        let mut lines = head.split("\r\n");
        let mut words = lines.next()?.split(' ');
        let (method, target) = (words.next()?, words.next()?);
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let content_length = lines
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
            .and_then(|(_, value)| text::parse_i32(value.trim()))
            .unwrap_or(0);
        Some(Self {
            method,
            path,
            query,
            content_length,
        })
    }

    /// Room and action: `^/r/([^/]+)/(poll|send)$`, where .NET's `$` also stands before a last line feed.
    fn route(&self) -> Option<(&'a str, &'a str)> {
        let path = self.path.strip_suffix('\n').unwrap_or(self.path);
        let (room, action) = path.strip_prefix("/r/")?.split_once('/')?;
        (!room.is_empty() && matches!(action, "poll" | "send")).then_some((room, action))
    }

    fn query(&self, key: &str) -> Option<String> {
        let (_, value) = self
            .query
            .split('&')
            .filter_map(|part| part.split_once('='))
            .find(|(k, _)| *k == key)?;
        Some(text::unescape_url(&value.replace('+', " ")))
    }
}

/// `^[A-Z0-9]{3,16}$`, with the same `$`.
fn is_room(room: &str) -> bool {
    let room = room.strip_suffix('\n').unwrap_or(room);
    (3..=16).contains(&room.len())
        && room
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}
