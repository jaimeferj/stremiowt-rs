//! A stream through an HTTP server that knows nothing about it, such as Cloudflare's: the bytes are the contents of
//! binary messages, and where one of those ends means nothing.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use futures_util::{Sink, Stream};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Bytes, Error, Message};

pub use tokio_tungstenite::tungstenite::handshake::client::generate_key;
pub use tokio_tungstenite::tungstenite::handshake::derive_accept_key;

use crate::squeeze::broken;

/// Where our relay has it. In 3.6 this is a 404.
pub const PATH: &str = "/fast";

/// Largest message we make, and four times that is the largest we take.
const PIECE: usize = 16 * 1024;

pub struct WebSocket<S> {
    messages: WebSocketStream<S>,
    /// What was not read yet of the last one.
    left: Bytes,
}

impl<S: AsyncRead + AsyncWrite + Unpin> WebSocket<S> {
    /// On the side that sent the request, after the handshake.
    pub async fn client(stream: S) -> Self {
        Self::new(stream, Role::Client).await
    }

    /// On the side that answered it.
    pub async fn server(stream: S) -> Self {
        Self::new(stream, Role::Server).await
    }

    async fn new(stream: S, role: Role) -> Self {
        // The defaults are for much more traffic: 128 KB each way.
        let config = WebSocketConfig::default()
            .read_buffer_size(4096)
            .write_buffer_size(4096)
            .max_message_size(Some(4 * PIECE))
            .max_frame_size(Some(4 * PIECE));
        Self {
            messages: WebSocketStream::from_raw_socket(stream, role, Some(config)).await,
            left: Bytes::new(),
        }
    }
}

fn to_io(e: Error) -> io::Error {
    match e {
        Error::Io(e) => e,
        e => io::Error::other(e),
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncRead for WebSocket<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        out: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        while self.left.is_empty() {
            match ready!(Pin::new(&mut self.messages).poll_next(cx)) {
                Some(Ok(Message::Binary(bytes))) => self.left = bytes,
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                Some(Ok(Message::Text(_) | Message::Frame(_))) => {
                    return Poll::Ready(Err(broken("not a binary message")));
                }
                Some(Ok(Message::Close(_))) | None => return Poll::Ready(Ok(())),
                Some(Err(e)) => return Poll::Ready(Err(to_io(e))),
            }
        }
        let length = self.left.len().min(out.remaining());
        out.put_slice(&self.left.split_to(length));
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncWrite for WebSocket<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let piece = &bytes[..bytes.len().min(PIECE)];
        let mut messages = Pin::new(&mut self.messages);
        ready!(messages.as_mut().poll_ready(cx)).map_err(to_io)?;
        let message = Message::Binary(Bytes::copy_from_slice(piece));
        messages.start_send(message).map_err(to_io)?;
        Poll::Ready(Ok(piece.len()))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.messages).poll_flush(cx).map_err(to_io)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.messages).poll_close(cx).map_err(to_io)
    }
}

#[cfg(test)]
mod tests {
    use rand::{Rng, SeedableRng, rngs::StdRng};
    use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex, split};

    use super::*;

    /// A lot in both directions at once, over a pipe that holds less than either side has to say.
    #[tokio::test]
    async fn bytes_arrive_as_they_were_sent() {
        let (here, there) = duplex(1000);
        let mut dice = StdRng::seed_from_u64(8);
        let mut some = || -> Vec<u8> { (0..300_000).map(|_| dice.random()).collect() };
        let (one, two) = (some(), some());
        let side = async |socket: WebSocket<_>, say: &[u8], hear: &[u8]| {
            let (mut read, mut write) = split(socket);
            let mut heard = vec![0; hear.len()];
            let talk = async {
                for piece in say.chunks(70_001) {
                    write.write_all(piece).await.unwrap();
                    write.flush().await.unwrap();
                }
            };
            tokio::join!(talk, async { read.read_exact(&mut heard).await.unwrap() });
            assert!(heard == hear);
            (read, write)
        };
        let (client, server) = tokio::join!(WebSocket::client(here), WebSocket::server(there));
        let (guest, relay) = tokio::join!(side(client, &one, &two), side(server, &two, &one));
        let ((mut read, _write), (_read, mut write)) = (guest, relay);
        write.shutdown().await.unwrap();
        assert_eq!(read.read(&mut [0; 10]).await.unwrap(), 0, "a clean end");
    }

    #[tokio::test]
    async fn text_is_not_ours() {
        let (here, there) = duplex(1000);
        let (mut client, mut server) =
            tokio::join!(WebSocket::client(here), WebSocket::server(there));
        let hello = Message::text("hello");
        futures_util::SinkExt::send(&mut client.messages, hello)
            .await
            .unwrap();
        assert!(server.read(&mut [0; 10]).await.is_err());
    }
}
