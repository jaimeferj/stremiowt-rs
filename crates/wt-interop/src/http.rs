//! Just enough HTTP/1.1 to stand in for servers and to talk to a relay byte by byte.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// One request as it came: every byte, and where the body starts.
pub struct Request {
    pub bytes: Vec<u8>,
    body: usize,
}

impl Request {
    /// Reads one request, its body included. `None` if the other side hung up first.
    pub async fn read(stream: &mut (impl AsyncRead + Unpin)) -> Option<Self> {
        let mut bytes = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            if let Some(end) = find(&bytes, b"\r\n\r\n") {
                let request = Self {
                    bytes,
                    body: end + 4,
                };
                let length = request.header("content-length");
                let missing = length.and_then(|l| l.parse().ok()).unwrap_or(0_usize);
                let mut request = request;
                while request.bytes.len() < request.body + missing {
                    let n = stream.read(&mut buffer).await.ok().filter(|n| *n > 0)?;
                    request.bytes.extend_from_slice(&buffer[..n]);
                }
                return Some(request);
            }
            let n = stream.read(&mut buffer).await.ok().filter(|n| *n > 0)?;
            bytes.extend_from_slice(&buffer[..n]);
        }
    }

    pub fn head(&self) -> String {
        String::from_utf8_lossy(&self.bytes[..self.body]).into_owned()
    }

    pub fn body(&self) -> String {
        String::from_utf8_lossy(&self.bytes[self.body..]).into_owned()
    }

    pub fn method(&self) -> String {
        self.word(0)
    }

    pub fn path(&self) -> String {
        self.word(1)
    }

    fn word(&self, n: usize) -> String {
        let head = self.head();
        let line = head.lines().next().unwrap_or_default();
        line.split(' ').nth(n).unwrap_or_default().to_owned()
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.head().lines().skip(1).find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.eq_ignore_ascii_case(name)).then(|| value.trim().to_owned())
        })
    }
}

pub fn find(bytes: &[u8], what: &[u8]) -> Option<usize> {
    bytes.windows(what.len()).position(|w| w == what)
}

/// Sends these bytes to a port of this machine and gives back everything that comes until it hangs up, politely or not.
/// `whole`: nothing else can come from here, and the other side may know.
pub async fn exchange(port: u16, bytes: &[u8], whole: bool) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
    let _ = stream.set_nodelay(true);
    // A relay that refuses early may hang up before it has read everything.
    let _ = stream.write_all(bytes).await;
    if whole {
        let _ = stream.shutdown().await;
    }
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer).await;
    Ok(String::from_utf8_lossy(&answer).into_owned())
}

pub async fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(answer.as_bytes()).await;
}
