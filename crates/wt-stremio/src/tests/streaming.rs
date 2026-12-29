//! What the session asks the streaming server of our Stremio.

use std::net::SocketAddr;

use super::hook::App;
use super::link::{FakePage, ask};
use super::start::Computer;
use super::*;

const HASH: &str = "0123456789abcdef0123456789abcdef01234567";

/// The server of the Stremio that `computer` has started, with the hook that it was given.
async fn server_of(computer: &Computer) -> App {
    computer.until_open().await;
    let proxy = computer.variable("http_proxy").unwrap();
    let port = proxy.rsplit(':').next().unwrap().parse().unwrap();
    let option = computer.variable("NODE_OPTIONS").unwrap();
    App::start_as("writeHead", "", option.trim(), port).await
}

fn place(link: &Link) -> (SocketAddr, String) {
    let address = link.streaming_server();
    let (host, secret) = address
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    (host.parse().unwrap(), format!("/{secret}"))
}

fn request(host: SocketAddr, path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nAccept: */*\r\nHost: {host}\r\n\r\n")
}

#[tokio::test]
async fn it_is_ours_that_is_asked() {
    let computer = Computer::new(&["installed"]);
    let stremio = computer.stremio().await;
    let (link, mut events) = link_on(no_desktop()).await;
    let address = link.streaming_server();
    let (host, secret) = place(&link);
    let paths = [
        format!("/{HASH}/remove"),
        format!("/{HASH}/12/stats.json"),
        format!("/{HASH}/-1/stats.json"),
    ];
    let removal = request(host, &format!("{secret}{}", paths[0]));
    assert_eq!(ask(host, &removal).await, "", "before Stremio is there");
    for _ in 0..2 {
        stremio.start(&link).await.unwrap();
        let app = server_of(&computer).await;
        assert_eq!(ask(host, &removal).await, "", "before its page is there");
        let page = FakePage::open(&link).await;
        assert_eq!(next(&mut events).await, PageEvent::Attached);
        for path in &paths {
            let answer = ask(host, &request(host, &format!("{secret}{path}"))).await;
            // `x-others` counts what the other Stremio, which has port 11470, was asked.
            for part in [
                "HTTP/1.1 200 OK\r\n",
                &format!("x-seen: {path} -\r\nx-others: 0\r\nx-from: 127.0.0.1:11470,\r\n"),
                "</html>",
            ] {
                assert!(answer.contains(part), "{answer}");
            }
        }
        // While the page loads again, the server is still there.
        drop(page);
        assert_eq!(next(&mut events).await, GONE);
        assert_ne!(ask(host, &removal).await, "");

        computer.close();
        assert_eq!(next(&mut events).await, CLOSED);
        assert_eq!(ask(host, &removal).await, "", "after Stremio has closed");
        drop(app);
        assert_eq!(link.streaming_server(), address);
    }
}

#[tokio::test]
async fn nobody_else_can_ask() {
    let computer = Computer::new(&["installed"]);
    let stremio = computer.stremio().await;
    let (link, mut events) = link_on(no_desktop()).await;
    stremio.start(&link).await.unwrap();
    let _app = server_of(&computer).await;
    let _page = FakePage::open(&link).await;
    assert_eq!(next(&mut events).await, PageEvent::Attached);

    let (host, secret) = place(&link);
    let good = request(host, &format!("{secret}/{HASH}/3/stats.json"));
    assert_ne!(ask(host, &good).await, "");
    let page = script_address(&link);
    let page_secret = page.split('/').nth(3).unwrap();
    assert_ne!(page_secret, &secret[1..]);
    let swap = |from: &str, to: &str| {
        let bad = good.replace(from, to);
        assert_ne!(bad, good);
        bad
    };
    let origin = "Origin: http://127.0.0.1:11470\r\nHost:";
    for bad in [
        swap("Host:", origin),
        swap("Host:", "Origin: null\r\nHost:"),
        swap("Host:", "Sec-Fetch-Site: none\r\nHost:"),
        swap(&secret, &format!("/{page_secret}")),
        swap(&secret, &format!("/{page_secret}")).replace("Host:", origin),
        swap(&secret, ""),
        swap(&format!("Host: {host}"), "Host: example.com"),
        swap("GET", "POST"),
        swap("GET", "HEAD"),
        swap(HASH, &HASH.to_uppercase()),
        swap(HASH, &HASH[1..]),
        swap(HASH, &format!("{HASH}0")),
        swap(HASH, ".."),
        swap("/3/", "/"),
        swap("/3/", "/+3/"),
        swap("/3/", "/03/"),
        swap("/3/", "/3000000000/"),
        swap("/3/", "/x/"),
        swap("/3/", "/3/4/"),
        swap("/3/", "//3/"),
        swap("stats.json", "stats.json/"),
        swap("stats.json", "stats.json?a"),
        swap("stats.json", ""),
        swap("3/stats.json", "3"),
        swap("3/stats.json", "remove/"),
        swap("3/stats.json", "remove?a"),
        swap("3/stats.json", "create"),
        swap(&format!("/{HASH}/3/stats.json"), "/settings"),
        swap(&format!("/{HASH}/3/stats.json"), "/"),
        swap(&format!("/{HASH}/3/stats.json"), ""),
    ] {
        assert_eq!(ask(host, &bad).await, "", "{bad}");
    }
}
