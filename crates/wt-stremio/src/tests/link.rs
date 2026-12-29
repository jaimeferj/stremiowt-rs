//! The program's end of the link, with a page made here.

use std::net::SocketAddr;

use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{WebSocketStream, client_async};
use wt_ports::{Page, PageError};
use wt_protocol::{Msg, Value};

use super::*;
use crate::server;

pub struct FakePage(WebSocketStream<TcpStream>);

impl FakePage {
    /// One that has just been loaded.
    pub async fn open(link: &Link) -> FakePage {
        Self::connect(link, "link").await
    }

    /// The same page once more, which had lost the connection.
    async fn back(link: &Link) -> FakePage {
        Self::connect(link, "link?again").await
    }

    async fn connect(link: &Link, end: &str) -> FakePage {
        let address = script_address(link);
        let path = address.strip_prefix("http://").unwrap();
        let (host, _) = path.split_once('/').unwrap();
        let mut request = format!("ws://{}", path.replace("page.js", end))
            .into_client_request()
            .unwrap();
        let origin = "http://127.0.0.1:11470".parse().unwrap();
        request.headers_mut().insert("origin", origin);
        let stream = TcpStream::connect(host).await.unwrap();
        FakePage(client_async(request, stream).await.unwrap().0)
    }

    async fn say(&mut self, text: &str) {
        self.0.send(Message::text(text)).await.unwrap();
    }

    /// The next order, or `None` when the program has closed the connection.
    async fn hear(&mut self) -> Option<String> {
        let message = timeout(SOON, self.0.next()).await.unwrap();
        message?.ok().map(|m| m.into_text().unwrap().to_string())
    }
}

async fn attached() -> (Link, mpsc::UnboundedReceiver<PageEvent>, FakePage) {
    let (link, mut events) = link_on(no_desktop()).await;
    let page = FakePage::open(&link).await;
    assert_eq!(next(&mut events).await, PageEvent::Attached);
    (link, events, page)
}

#[tokio::test]
async fn values_and_errors() {
    let (link, _events, mut page) = attached().await;
    let long = "é".repeat(3 << 20);
    let page = async {
        assert_eq!(page.hear().await.unwrap(), "eval 2 one\n+ 1");
        assert_eq!(page.hear().await.unwrap(), "eval 3 two");
        // Not in the order they were asked.
        page.say("error 3 it is\nbroken").await;
        page.say("value 2 {\"a\":[1,null]}").await;
        assert_eq!(page.hear().await.unwrap(), "eval 4 three");
        page.say("value 4 {").await;
        assert_eq!(page.hear().await.unwrap(), "eval 5 four");
        page.say(&format!("value 5 \"{long}\"")).await;
        page
    };
    let program = async {
        let (one, two) = tokio::join!(link.eval("one\n+ 1"), link.eval("two"));
        assert_eq!(
            wt_protocol::json::write(&one.unwrap()).unwrap(),
            r#"{"a":[1,null]}"#
        );
        assert_eq!(two, Err(PageError::Script("it is\nbroken".into())));
        assert!(matches!(
            link.eval("three").await,
            Err(PageError::Script(_))
        ));
        assert_eq!(link.eval("four").await.unwrap().as_str(), Some(&*long));
    };
    tokio::join!(page, program);
}

#[tokio::test]
async fn a_page_that_does_not_answer() {
    let (link, mut events, mut page) = attached().await;
    tokio::time::pause();
    assert_eq!(link.eval("slow").await, Err(PageError::Timeout));
    tokio::time::resume();
    assert_eq!(page.hear().await.unwrap(), "eval 2 slow");

    // The late answer is for nobody, and does no harm.
    let (answer, ()) = tokio::join!(link.eval("next"), async {
        assert_eq!(page.hear().await.unwrap(), "eval 3 next");
        page.say("value 2 \"late\"").await;
        page.say("value 3 null").await;
    });
    assert_eq!(answer, Ok(Value::Null));

    let (answer, ()) = tokio::join!(link.eval("last"), async {
        page.hear().await;
        drop(page);
    });
    assert_eq!(answer, Err(PageError::Detached));
    assert_eq!(next(&mut events).await, GONE);
    assert_eq!(link.eval("nobody").await, Err(PageError::Detached));
}

#[tokio::test]
async fn messages_keep_their_order() {
    let (_link, mut events, mut page) = attached().await;
    page.say("send [1]").await;
    page.say("send {").await;
    page.say("hello").await;
    for i in 0..200 {
        page.say(&format!(r#"send {{"type":"n{i}"}}"#)).await;
    }
    drop(page);
    for i in 0..200 {
        let PageEvent::Message(msg) = next(&mut events).await else {
            panic!("not a message");
        };
        assert_eq!(msg.kind(), Some(&*format!("n{i}")));
    }
    assert_eq!(next(&mut events).await, GONE);
}

#[tokio::test]
async fn a_new_page_takes_the_place_of_the_old_one() {
    let (link, mut events, mut old) = attached().await;
    link.reload();
    assert_eq!(old.hear().await.unwrap(), "reload");
    let mut new = FakePage::open(&link).await;
    assert_eq!(next(&mut events).await, GONE);
    assert_eq!(next(&mut events).await, PageEvent::Attached);
    // The program hung up on the old one, whose end changes nothing for the new one.
    assert!(!matches!(old.hear().await, Some(text) if !text.is_empty()));
    let (answer, ()) = tokio::join!(link.eval("1"), async {
        let order = new.hear().await.unwrap();
        new.say(&order.replace("eval", "value")).await;
    });
    assert!(answer.is_ok());
    assert!(events.try_recv().is_err());
}

/// A room can be left while the page is on its way back to us, or the connection can end with the order still in it. The
/// page still shows that room.
#[tokio::test]
async fn a_reload_waits_for_the_page() {
    for told_before in [false, true] {
        let (link, mut events, page) = attached().await;
        if told_before {
            link.reload();
        }
        drop(page);
        assert_eq!(next(&mut events).await, GONE);
        if !told_before {
            link.reload();
        }
        // As often as it comes back without having been loaded again.
        for _ in 0..2 {
            let mut back = FakePage::back(&link).await;
            assert_eq!(back.hear().await.unwrap(), "reload");
            // What it says is about the room that was left.
            back.say(r#"send {"type":"old"}"#).await;
            assert_eq!(link.eval("1").await, Err(PageError::Detached));
        }

        let page = FakePage::open(&link).await;
        assert_eq!(next(&mut events).await, PageEvent::Attached);
        // From then on it can come and go like any other.
        drop(page);
        assert_eq!(next(&mut events).await, GONE);
        let mut back = FakePage::back(&link).await;
        assert_eq!(next(&mut events).await, PageEvent::Attached);
        back.say(r#"send {"type":"new"}"#).await;
        let new = PageEvent::Message(Msg::typed("new"));
        assert_eq!(next(&mut events).await, new);
        assert!(events.try_recv().is_err());
    }
}

#[tokio::test]
async fn released_for_good() {
    let (link, mut events, mut page) = attached().await;
    tokio::join!(link.release(), async {
        assert_eq!(page.hear().await.unwrap(), "leave");
        drop(page);
    });
    assert_eq!(next(&mut events).await, GONE);
    let (host, path) = address(&link);
    assert_eq!(ask(host, &request(host, &path)).await, "");
}

fn address(link: &Link) -> (SocketAddr, String) {
    let address = script_address(link);
    let rest = address.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    (host.parse().unwrap(), format!("/{path}"))
}

fn request(host: SocketAddr, path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://127.0.0.1:11470\r\n\r\n")
}

/// Everything that comes back.
pub async fn ask(host: SocketAddr, request: &str) -> String {
    let mut stream = TcpStream::connect(host).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    // A connection that is reset has given nothing either.
    let _ = timeout(SOON, stream.read_to_end(&mut answer))
        .await
        .unwrap();
    String::from_utf8(answer).unwrap()
}

#[tokio::test]
async fn strangers_get_nothing() {
    let (link, mut events) = link_on(no_desktop()).await;
    let (host, path) = address(&link);
    let good = request(host, &path);
    let answer = ask(host, &good).await;
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(answer.contains("\r\nAccess-Control-Allow-Origin: http://127.0.0.1:11470\r\n"));
    assert!(answer.contains("window.__wtSend"));

    let port = host.port();
    let swap = |from: &str, to: &str| {
        let bad = good.replace(from, to);
        assert_ne!(bad, good);
        bad
    };
    let mut wrong_secret = path.clone();
    wrong_secret.replace_range(1..2, if path.starts_with("/0") { "1" } else { "0" });
    for bad in [
        swap("Origin: http://127.0.0.1:11470\r\n", ""),
        swap(
            "Origin: http://127.0.0.1:11470",
            "Origin: https://web.stremio.com",
        ),
        swap("Origin: http://127.0.0.1:11470", "Origin: null"),
        swap("Origin:", "Origin: http://127.0.0.1:11470\r\nOrigin:"),
        // What a website sees that has its own name point at 127.0.0.1.
        swap(
            &format!("Host: {host}"),
            &format!("Host: example.com:{port}"),
        ),
        swap(&format!("Host: {host}"), &format!("Host: localhost:{port}")),
        swap(&format!("Host: {host}\r\n"), ""),
        swap("Host:", &format!("Host: {host}\r\nHost:")),
        swap(&path, &wrong_secret),
        swap(&path, "/"),
        swap(&path, "/page.js"),
        swap(&path, &path[..path.len() - 1]),
        swap("GET", "POST"),
        swap("GET", "OPTIONS"),
        swap(
            "\r\n\r\n",
            &format!("\r\nX: {}\r\n\r\n", "x".repeat(100_000)),
        ),
        // Not a WebSocket.
        swap("page.js", "link"),
        "\r\n\r\n".into(),
        "\u{16}\u{3}\u{1}\r\n\r\n".into(),
    ] {
        assert_eq!(ask(host, &bad).await, "", "{bad}");
    }
    assert!(events.try_recv().is_err());
}

#[tokio::test]
async fn a_stranger_does_not_wait_for_ever() {
    let (link, _events) = link_on(no_desktop()).await;
    let (host, path) = address(&link);
    let mut stream = TcpStream::connect(host).await.unwrap();
    stream.write_all(b"GET ").await.unwrap();
    tokio::time::pause();
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer).await;
    assert!(answer.is_empty());
    tokio::time::resume();
    assert_ne!(ask(host, &request(host, &path)).await, "");
}

#[test]
fn whose_connection_it_is() {
    let line = |from: &str, to: &str, user: u32| {
        format!(
            "   1: {from} {to} 01 00000000:00000000 00:00000000 00000000  {user}        0 123 1 0 20 4 30 10 -1\n"
        )
    };
    let hex = |ip: [u8; 4], port: u16| format!("{:08X}:{port:04X}", u32::from_ne_bytes(ip));
    let (us, them) = (hex([127, 0, 0, 1], 80), hex([127, 0, 0, 1], 40000));
    let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n"
        .to_owned()
        + &line(&us, &them, 1)
        + &line(&hex([127, 0, 0, 2], 40000), &us, 2)
        + &line(&them, &us, 1000);
    let at = |text: &str| text.parse::<SocketAddr>().unwrap();
    let owner = |from, to| server::owner_in(&table, at(from), at(to));
    assert_eq!(owner("127.0.0.1:40000", "127.0.0.1:80"), Some(1000));
    assert_eq!(owner("127.0.0.1:40001", "127.0.0.1:80"), None);
    assert_eq!(owner("[::1]:40000", "127.0.0.1:80"), None);
}
