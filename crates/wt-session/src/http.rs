//! Web requests: with the person's proxy settings, except to this computer.

use std::net::IpAddr;

use reqwest::{Client, RequestBuilder, Url};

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
        let usual = || Client::builder().http1_only();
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
    use super::is_here;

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
