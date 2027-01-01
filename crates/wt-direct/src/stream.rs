use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use iroh::endpoint::{Connection, RecvStream, SendStream};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf, join};
use wt_ports::BoxStream;

/// How long the last words may take to arrive after the stream has been dropped.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// Closing codes, only for the log of the other side.
const DONE: u8 = 0;
const NOT_DIRECT: u8 = 1;

/// A stream beside the first one. It ends with the connection, and the connection does not end with it.
pub(crate) fn beside((send, recv): (SendStream, RecvStream)) -> BoxStream {
    // What is said in the room goes first. It fails only when the connection has ended, and the stream says so too.
    let _ = send.set_priority(-1);
    Box::new(join(recv, send))
}

/// The stream that a connection is for. Dropping it says goodbye and closes the connection.
pub(crate) struct DirectStream {
    connection: Connection,
    // `None` only while it is being dropped.
    send: Option<SendStream>,
    recv: RecvStream,
}

impl DirectStream {
    pub fn new(connection: Connection, (send, recv): (SendStream, RecvStream)) -> Self {
        Self {
            connection,
            send: Some(send),
            recv,
        }
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    fn send(&mut self) -> Pin<&mut SendStream> {
        Pin::new(self.send.as_mut().expect("still open"))
    }
}

impl AsyncRead for DirectStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        AsyncRead::poll_read(Pin::new(&mut self.recv), cx, buf)
    }
}

impl AsyncWrite for DirectStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        AsyncWrite::poll_write(self.send(), cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.send().poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.send().poll_shutdown(cx)
    }
}

impl Drop for DirectStream {
    fn drop(&mut self) {
        let connection = self.connection.clone();
        let Some(mut send) = self.send.take() else {
            return;
        };
        // Closing the connection throws away what has not arrived yet, such as the relay's reason to refuse someone.
        let last_words = async move {
            // It fails when it was shut down before, and what was written may still be on its way then too.
            let _ = send.finish();
            let _ = tokio::time::timeout(LAST_WORDS, send.stopped()).await;
            connection.close(DONE.into(), b"");
        };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn(last_words)),
            Err(_) => self.connection.close(DONE.into(), b""),
        }
    }
}

/// Waits until what we send goes straight to the other computer. False if the connection ended first.
pub(crate) async fn becomes_direct(connection: &Connection) -> bool {
    connection
        .paths_stream()
        .wait_any(|path| path.is_selected() && path.is_ip())
        .await
        .is_some()
}

/// Returns when the connection has ended, and ends it when it stops being direct: iroh would go on through the
/// meeting server, which is not there to carry the room. The session has the tunnel for that.
pub(crate) async fn while_direct(connection: &Connection) {
    if connection
        .paths_stream()
        .wait_any(|path| path.is_selected() && !path.is_ip())
        .await
        .is_some()
    {
        tracing::info!("the direct path is lost");
        connection.close(NOT_DIRECT.into(), b"not direct");
    }
    connection.closed().await;
}
