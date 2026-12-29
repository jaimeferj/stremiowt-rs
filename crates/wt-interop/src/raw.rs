//! A guest who speaks the fast protocol by hand, and may say what our app never would.

use std::io;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use wt_fast::frames::{Answer, FromRelay, Hello, RelayReader, RelayWriter, guest_side};
use wt_fast::notes::{HEADER, Place};
use wt_fast::websocket::{PATH, WebSocket, generate_key};
use wt_protocol::PROTOCOL_VERSION;

pub struct RawStream {
    relay: RelayReader<WebSocket<TcpStream>>,
    say: RelayWriter<WebSocket<TcpStream>>,
    said: u32,
}

/// What a browser or our app sends to open a WebSocket. `more`: whole lines.
pub fn handshake(more: &str) -> String {
    let key = generate_key();
    format!(
        "GET {PATH} HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n{more}\r\n"
    )
}

impl RawStream {
    pub async fn open(relay: u16, room: &str, id: &str, name: &str) -> io::Result<Self> {
        let mut stream = TcpStream::connect(("127.0.0.1", relay)).await?;
        let _ = stream.set_nodelay(true);
        let request = handshake(&format!("{HEADER}: 1\r\n"));
        stream.write_all(request.as_bytes()).await?;
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(stream.read_u8().await?);
        }
        if !head.starts_with(b"HTTP/1.1 101 ") {
            return Err(io::Error::other(String::from_utf8_lossy(&head)));
        }
        let (mut relay, mut say) = guest_side(WebSocket::client(stream).await);
        let turn = 1;
        say.hello(&Hello {
            protocol: PROTOCOL_VERSION.to_owned(),
            room: room.to_owned(),
            id: id.to_owned(),
            name: name.to_owned(),
            place: Place {
                turn,
                ..Place::default()
            },
        });
        say.push().await?;
        match relay.answer().await? {
            Answer::Welcome { .. } => Ok(Self {
                relay,
                say,
                said: 0,
            }),
            Answer::Refused(why) => Err(io::Error::other(format!("{why:?}"))),
        }
    }

    /// Returns once the relay has dealt with it.
    pub async fn say(&mut self, body: &str) -> io::Result<()> {
        self.said += 1;
        self.say.say(0, body);
        self.say.beat(0, 0);
        self.say.push().await?;
        loop {
            if let FromRelay::Beat { got, .. } = self.relay.next().await?
                && got == self.said
            {
                return Ok(());
            }
        }
    }
}
