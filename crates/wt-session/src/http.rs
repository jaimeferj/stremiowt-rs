//! Web requests: with the person's proxy settings, except to this computer.

use std::net::IpAddr;

use reqwest::{Client, RequestBuilder, Url, redirect};

/// A host's own relay and Stremio's streaming server are on this computer. A proxy cannot reach them there, and must not
/// see their addresses: the streaming server's has a secret in it.
#[derive(Clone)]
pub(crate) struct Http {
    far: Client,
    near: Client,
}

impl Http {
    pub fn new() -> Self {
        // HTTP/1.1 like the original. It also means a dead connection dies with the post that timed out on it;
        // over HTTP/2 every later post would share it.
        // Nor does a relay send us elsewhere: an invite was checked for its address, and another would be anybody's.
        let usual = || {
            Client::builder()
                .http1_only()
                .redirect(redirect::Policy::none())
        };
        Self {
            far: usual().build().expect("no setting that can fail"),
            near: usual().no_proxy().build().expect("nor here"),
        }
    }

    pub fn get(&self, url: &str) -> RequestBuilder {
        self.to(url).get(url)
    }

    pub fn post(&self, url: &str) -> RequestBuilder {
        self.to(url).post(url)
    }

    fn to(&self, url: &str) -> &Client {
        if is_here(url) { &self.near } else { &self.far }
    }
}

fn is_here(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    url.host_str().is_some_and(|host| {
        let address = host.trim_start_matches('[').trim_end_matches(']');
        host == "localhost" || address.parse().is_ok_and(|ip: IpAddr| ip.is_loopback())
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::{Http, is_here};

    #[tokio::test]
    async fn a_relay_cannot_send_us_elsewhere() {
        let relay = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", relay.local_addr().unwrap());
        // Followed, this would come back here, and nobody would answer.
        let answer = format!("HTTP/1.1 307 X\r\nLocation: {url}\r\nContent-Length: 0\r\n\r\n");
        let sent = Http::new().post(&url).timeout(Duration::from_secs(5));
        let (sent, _stream) = tokio::join!(sent.send(), async {
            let (mut stream, _) = relay.accept().await.unwrap();
            let _ = stream.read(&mut [0; 1024]).await.unwrap();
            stream.write_all(answer.as_bytes()).await.unwrap();
            stream
        });
        assert_eq!(sent.unwrap().status(), 307);
    }

    #[test]
    fn this_computer_is_told_from_others() {
        for url in [
            "http://127.0.0.1:8787/r/ABC123/poll",
            "http://127.1.2.3/",
            "http://localhost:11470",
            "http://LOCALHOST/",
            "http://[::1]:8787/",
        ] {
            assert!(is_here(url), "{url}");
        }
        for url in [
            "http://192.168.1.20:8787/r/ABC123/poll",
            "https://quiet-fake-name.trycloudflare.com/r/ABC123/poll",
            "http://127.0.0.1.example.com/",
            "http://127.0.0.1@example.com/",
            "http://localhost.example.com/",
            "not an address",
        ] {
            assert!(!is_here(url), "{url}");
        }
    }
}
