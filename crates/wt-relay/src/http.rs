//! As much HTTP/1.1 as `Relay.cs` knows, with its oddities: one request per connection, and silence for what it
//! cannot read.

use std::io;
use std::net::Shutdown;

use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use wt_fast::notes::{Answered, HEADER, KEY, Numbered, Place, is_ours};
use wt_fast::websocket::{self, WebSocket};
use wt_protocol::{
    DEFAULT_NAME, MAX_BODY, MAX_HEAD, MAX_ID, MAX_NAME, PROTOCOL_VERSION, json, text,
};

use crate::rooms::{Claim, Heard, Poll};
use crate::{Shared, call, fast};

/// What the relay says to anyone who does not ask for a room.
pub(crate) const GREETING: &str = "Stremio Watch Together relay";

const FULL: &str = "salon plein";
pub(crate) const TEXT: &str = "text/plain; charset=utf-8";
const JSON: &str = "application/json; charset=utf-8";

/// Bytes of messages in the answer to a numbered poll, or one message. A guest that does not have all of it in 40 s
/// asks for the same again, so it has to be little for a slow connection too.
const MAX_ANSWER: usize = 64 * 1024;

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
    if let Some(key) = request.asks_for_stream() {
        let head = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n{HEADER}: {}\r\n\r\n",
            websocket::derive_accept_key(key.as_bytes()),
            wt_fast::VERSION,
        );
        stream.write_all(head.as_bytes()).await?;
        fast::serve(WebSocket::server(stream).await, shared).await;
        return Ok(());
    }
    if let Some(port) = call::port(&request, shared) {
        return call::pass_on(stream, shared, port, &request).await;
    }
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
    if !is_room(&room) || !is_id(&id) {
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
    let name = name(request.query("name"));
    if let Some(place) = request.note().as_deref().and_then(Place::read) {
        return numbered_poll(stream, shared, room, id, &name, place).await;
    }
    let now = shared.now();
    let poll = shared.rooms().poll(room, id, &name, now);
    let answer = match poll {
        Poll::Full => return respond(stream, "403 Forbidden", TEXT, FULL).await,
        Poll::Answer(answer) => answer,
        // The connection is not watched meanwhile: like the original, a poll whose client is gone still counts as
        // one, and takes with it what arrives.
        Poll::Hold(waiter) => {
            let _ = timeout(shared.timings.hold, waiter.notified()).await;
            let now = shared.now();
            shared.rooms().release(room, id, &waiter, now)
        }
    };
    respond(stream, "200 OK", JSON, &answer).await
}

/// A poll of a guest that counts messages. The first line of the answer says what their numbers are and how old they
/// are, and each has a line of its own: with a header instead, someone between the two who drops headers would make
/// it look like the answer of an original.
async fn numbered_poll(
    stream: &mut TcpStream,
    shared: &Shared,
    room: &str,
    id: &str,
    name: &str,
    place: Place,
) -> io::Result<()> {
    let now = shared.now();
    let claim = shared.rooms().claim(room, id, name, place, now);
    let held = match claim {
        Claim::Full => return respond(stream, "403 Forbidden", TEXT, FULL).await,
        // Nobody reads this: the guest has gone on with something newer.
        Claim::Late => return Ok(()),
        Claim::Yours(held) => held,
    };
    let after = || shared.rooms().after(room, id, &held.waiter, held.seen);
    let mut news = after();
    if news
        .as_ref()
        .is_some_and(|(messages, _)| messages.is_empty())
    {
        let _ = timeout(shared.timings.hold, held.waiter.notified()).await;
        news = after();
    }
    let now = shared.now();
    shared.rooms().hang_up(room, id, &held.waiter, now);
    // Overtaken while it was held, which is late too.
    let Some((mut messages, _)) = news else {
        return Ok(());
    };
    let mut bytes = 0;
    let fit = messages.iter().take_while(|message| {
        bytes += message.text.len();
        bytes <= MAX_ANSWER
    });
    messages.truncate(fit.count().max(1));
    let ago = |said| wt_fast::clock::since(now.clock, said);
    let note = Answered {
        visit: held.visit,
        last: held.seen + messages.len() as u32,
        ago: messages.iter().map(|message| ago(message.said)).collect(),
    };
    let mut answer = note.to_string();
    for message in &messages {
        answer.push('\n');
        answer.push_str(&message.text);
    }
    // It is a copy: what is in it stays in the queue. So nobody keeps it for longer than this by not reading it.
    let answer = respond(stream, "200 OK", TEXT, &answer);
    timeout(shared.timings.gone, answer).await.unwrap_or(Ok(()))
}

async fn send(
    stream: &mut TcpStream,
    shared: &Shared,
    request: &Request<'_>,
    room: &str,
    id: &str,
) -> io::Result<()> {
    let length = request.content_length();
    if length <= 0 || length > MAX_BODY {
        return respond(stream, "400 Bad Request", TEXT, "bad length").await;
    }
    let mut body = vec![0; length as usize];
    stream.read_exact(&mut body).await?;
    // `hear` asks this too, but reading JSON for a stranger would be work for nothing.
    if !shared.rooms().has(room, id) {
        return respond(stream, "403 Forbidden", TEXT, "not in room").await;
    }
    let msg = json::parse_msg(&String::from_utf8_lossy(&body));
    let note = request.note().as_deref().and_then(Numbered::read);
    let now = shared.now();
    let said = now.clock.wrapping_sub(note.map_or(0, |note| note.ago));
    let number = note.map(|note| (note.visit, note.number));
    let heard = shared.rooms().hear(room, id, number, said, msg, now);
    match heard {
        Heard::Fine => respond(stream, "204 No Content", TEXT, "").await,
        Heard::NotHere => respond(stream, "403 Forbidden", TEXT, "not in room").await,
        Heard::BadMsg => respond(stream, "400 Bad Request", TEXT, "bad msg").await,
        Heard::BadJson => respond(stream, "400 Bad Request", TEXT, "bad json").await,
        // Nesting that can be read but not written makes the original throw, and close without an answer.
        Heard::Unwritable => Ok(()),
    }
}

pub(crate) async fn respond<S: AsyncWrite + Unpin>(
    stream: &mut S,
    status: &str,
    kind: &str,
    body: &str,
) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await
}

/// Everything up to the empty line, one character per byte. None when it is too long or never ends. What follows
/// is left unread, because that decides how the connection closes.
pub(crate) async fn read_head(stream: &mut TcpStream) -> io::Result<Option<String>> {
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

pub(crate) struct Request<'a> {
    method: &'a str,
    pub(crate) path: &'a str,
    query: &'a str,
    pub(crate) head: &'a str,
}

impl<'a> Request<'a> {
    /// None when the first line has no space. Nothing looks at the HTTP version.
    pub(crate) fn parse(head: &'a str) -> Option<Self> {
        let mut words = head.split("\r\n").next()?.split(' ');
        let (method, target) = (words.next()?, words.next()?);
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        Some(Self {
            method,
            path,
            query,
            head,
        })
    }

    fn header(&self, name: &str) -> Option<&'a str> {
        let mut fields = self.head.split("\r\n").skip(1);
        fields
            .find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.trim().eq_ignore_ascii_case(name).then_some(value)
            })
            .map(str::trim)
    }

    /// What only our app says: in the address, or in the header of whoever does not know us yet.
    fn note(&self) -> Option<String> {
        let header = || self.header(HEADER).map(str::to_owned);
        self.query(KEY).or_else(header)
    }

    /// 0 when missing or unreadable.
    fn content_length(&self) -> i32 {
        let length = self.header("Content-Length").and_then(text::parse_i32);
        length.unwrap_or(0)
    }

    /// The key of a WebSocket handshake from one of our apps. Anything else gets what 3.6 says about this path.
    fn asks_for_stream(&self) -> Option<&'a str> {
        let ours = self.header(HEADER).is_some_and(is_ours);
        (self.path == websocket::PATH && ours && self.wants_websocket())
            .then(|| self.header("Sec-WebSocket-Key"))?
    }

    pub(crate) fn wants_websocket(&self) -> bool {
        let upgrade = self.header("Upgrade");
        self.method == "GET" && upgrade.is_some_and(|to| to.eq_ignore_ascii_case("websocket"))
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

pub(crate) fn name(given: Option<String>) -> String {
    match given {
        Some(name) if !text::is_blank(&name) => text::cut_utf16(&name, MAX_NAME),
        _ => DEFAULT_NAME.to_owned(),
    }
}

pub(crate) fn is_id(id: &str) -> bool {
    !id.is_empty() && text::len_utf16(id) <= MAX_ID
}

/// `^[A-Z0-9]{3,16}$`, with the same `$`.
pub(crate) fn is_room(room: &str) -> bool {
    let room = room.strip_suffix('\n').unwrap_or(room);
    (3..=16).contains(&room.len())
        && room
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}
