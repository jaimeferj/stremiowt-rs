//! The hook in a server like the one of the app.

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use wt_i18n::Texts;

use super::*;
use crate::script;

const PATH: &str = "/proxy/d=https%3A%2F%2Fweb.stremio.com/";
const PAGE: &str = "<!doctype html>\n<html><HEAD lang=\"fr\"><title>é 漢</title><script src=\"main.js\"></script></head></html>";

struct App {
    node: Node,
    port: u16,
}

impl App {
    async fn start(form: &str, hook: &script::Hook) -> App {
        let options = format!("--no-warnings {} --no-deprecation", hook.option);
        let mut node = Node::start("server.mjs", form, &options);
        let line = node.line().await;
        // The programs that the server starts are not told anything.
        let (port, options) = line.split_once(' ').unwrap();
        assert_eq!(options, "--no-warnings --no-deprecation");
        App {
            port: port.parse().unwrap(),
            node,
        }
    }

    /// The head in small letters, and the body.
    async fn get(&self, path: &str) -> (String, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:11470\r\nAccept-Encoding: gzip\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        timeout(SOON, stream.read_to_end(&mut answer))
            .await
            .unwrap()
            .unwrap();
        let answer = String::from_utf8(answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        (head.to_ascii_lowercase(), body.to_owned())
    }
}

#[tokio::test]
async fn only_the_marked_page_is_changed() {
    let (link, _events) = Link::open(&Texts::new("en")).await.unwrap();
    let hook = &link.shared().hook;
    let marked = format!("{PATH}?wt={}", hook.mark);
    let tag = format!(
        "<script crossorigin src=\"{}\"></script>",
        script_address(&link)
    );
    let changed = PAGE.replacen("lang=\"fr\">", &format!("lang=\"fr\">{tag}"), 1);
    let forms = ["writeHead", "setHeader", "pieces", "flushed"];
    let apps = futures_util::future::join_all(forms.map(|form| App::start(form, hook))).await;
    for (app, form) in apps.iter().zip(forms) {
        let (head, body) = app.get(&marked).await;
        assert_eq!(body, changed, "{form}");
        assert!(head.starts_with("http/1.1 200"), "{form}: {head}");
        let length = format!("content-length: {}", changed.len());
        assert!(
            head.contains(&length) && head.contains("cache-control: no-store"),
            "{form}: {head}"
        );
        assert!(
            !head.contains("etag") && !head.contains("transfer-encoding"),
            "{form}: {head}"
        );
        // The site is not told about us.
        assert!(
            head.contains(&format!("x-seen: {} -", PATH.to_ascii_lowercase())),
            "{form}: {head}"
        );

        let wrong = marked.replace("?wt=", "?wt=0");
        for other in [
            "/",
            PATH,
            &format!("{PATH}?wt="),
            &wrong,
            &format!("{marked}&a"),
        ] {
            let (head, body) = app.get(other).await;
            assert!(
                body.contains(PAGE) || head.contains("chunked"),
                "{form}: {body}"
            );
            assert!(!body.contains(&tag), "{form}: {other}");
            assert!(
                head.contains(&format!("x-seen: {} gzip", other.to_ascii_lowercase())),
                "{form}: {head}"
            );
        }
    }
}

#[tokio::test]
async fn what_is_not_a_whole_page_goes_through() {
    let (link, _events) = Link::open(&Texts::new("en")).await.unwrap();
    let hook = &link.shared().hook;
    let marked = format!("{PATH}?wt={}", hook.mark);
    for (form, status, body) in [
        ("no head", 200, "<p>é"),
        ("not a page", 200, "\"<head>\""),
        ("compressed", 200, "<head>"),
        ("error", 502, "<head>"),
        ("list", 200, "<head>"),
        ("empty", 304, ""),
    ] {
        let app = App::start(form, hook).await;
        let (head, answer) = app.get(&marked).await;
        assert!(
            head.starts_with(&format!("http/1.1 {status}")),
            "{form}: {head}"
        );
        assert!(!answer.contains("<script"), "{form}: {answer}");
        assert!(answer.contains(body), "{form}: {answer}");
    }
}

#[tokio::test]
async fn without_the_program_the_page_is_as_it_was() {
    // One that is stuck: it takes the connection and says nothing.
    let stuck = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/x/page.js", stuck.local_addr().unwrap());
    let (link, _events) = Link::open(&Texts::new("en")).await.unwrap();
    let gone = script_address(&link);
    drop(link);
    for address in [address, gone] {
        let hook = script::hook(&address);
        let mut app = App::start("writeHead", &hook).await;
        let (_, body) = app.get(&format!("{PATH}?wt={}", hook.mark)).await;
        assert_eq!(body, PAGE);
        assert!(app.node.child.try_wait().unwrap().is_none());
    }
}
