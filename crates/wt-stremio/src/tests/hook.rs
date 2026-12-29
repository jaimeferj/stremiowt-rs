//! The hook in a server like the one of the app.

use std::fs;
use std::io;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tracing::Dispatch;
use tracing::subscriber::NoSubscriber;
use wt_protocol::Msg;

use super::*;
use crate::hook;

const PATH: &str = "/proxy/d=https%3A%2F%2Fweb.stremio.com/";
const PAGE: &str = "<!doctype html>\n<html><HEAD lang=\"fr\"><title>é 漢</title><script src=\"main.js\"></script></head></html>";

pub struct App {
    node: Node,
    /// The one that Stremio's server really has.
    port: u16,
    proxy: u16,
    /// The path of the marked page.
    marked: String,
}

impl App {
    async fn start(form: &str, script_address: &str) -> App {
        Self::start_with(form, script_address, free_port(), &Msg::new()).await
    }

    async fn start_with(form: &str, script_address: &str, proxy: u16, theirs: &Msg) -> App {
        let hook = hook::hook(script_address, proxy, theirs);
        Self::start_as(form, &hook.mark, &hook.option, proxy).await
    }

    pub async fn start_as(form: &str, mark: &str, option: &str, proxy: u16) -> App {
        Self::start_in(None, form, mark, option, proxy).await
    }

    async fn start_in(
        home: Option<&Path>,
        form: &str,
        mark: &str,
        option: &str,
        proxy: u16,
    ) -> App {
        let guard = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tests/guard.cjs");
        let options = format!("--require={guard} {option} --no-deprecation");
        let mut node = Node::start_in(home, "server.mjs", form, &options);
        let line = node.line().await;
        // The programs that the server starts are not told anything.
        let (port, options) = line.split_once(' ').unwrap();
        assert_eq!(options, format!("--require={guard} --no-deprecation"));
        until_taken(proxy).await;
        App {
            port: port.parse().unwrap(),
            node,
            proxy,
            marked: format!("{PATH}?wt={mark}"),
        }
    }

    /// The head in small letters, and the body.
    async fn get(&self, path: &str) -> (String, String) {
        self.answer(self.port, path, "Accept-Encoding: gzip\r\n")
            .await
    }

    /// As the app does, which believes that its proxy takes it to other places.
    async fn get_through_proxy(&self, address: &str) -> (String, String) {
        let headers = "Proxy-Connection: Keep-Alive\r\nX-Own: a  b\r\nAccept-Encoding: gzip\r\n";
        self.answer(self.proxy, address, headers).await
    }

    async fn get_marked(&self) -> (String, String) {
        self.get_through_proxy(&format!("http://127.0.0.1:11470{}", self.marked))
            .await
    }

    async fn answer(&self, port: u16, address: &str, headers: &str) -> (String, String) {
        let host = address
            .strip_prefix("http://")
            .and_then(|rest| rest.split(['/', '?']).next())
            .unwrap_or("127.0.0.1:11470");
        let request =
            format!("GET {address} HTTP/1.1\r\nHost: {host}\r\n{headers}Connection: close\r\n\r\n");
        let answer = say(port, &request).await;
        let (head, body) = answer
            .split_once("\r\n\r\n")
            .unwrap_or((&answer, "nothing"));
        (head.to_ascii_lowercase(), body.to_owned())
    }
}

/// Everything that comes back until the connection ends.
async fn say(port: u16, request: &str) -> String {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)).await else {
        return "nobody is there".to_owned();
    };
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    // One that is cut off is an answer too.
    let _ = timeout(SOON, stream.read_to_end(&mut answer))
        .await
        .unwrap();
    String::from_utf8(answer).unwrap()
}

/// On a port that no other test is given by the system in the meantime: those begin above 32000.
fn listener() -> std::net::TcpListener {
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let first = 20_000 + (std::process::id() % 10_000) as u16;
    loop {
        let port = first + NEXT.fetch_add(1, Ordering::Relaxed);
        if let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", port)) {
            return listener;
        }
    }
}

fn free_port() -> u16 {
    listener().local_addr().unwrap().port()
}

async fn until_taken(port: u16) {
    let taken = async {
        while TcpStream::connect(("127.0.0.1", port)).await.is_err() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    timeout(SOON, taken).await.unwrap();
}

#[tokio::test]
async fn only_the_marked_page_is_changed() {
    let (link, _events) = link_on(no_desktop()).await;
    let address = script_address(&link);
    let tag = format!("<script crossorigin src=\"{address}\"></script>");
    let changed = PAGE.replacen("lang=\"fr\">", &format!("lang=\"fr\">{tag}"), 1);
    let forms = ["writeHead", "setHeader", "pieces", "flushed"];
    let apps = futures_util::future::join_all(forms.map(|form| App::start(form, &address))).await;
    for (app, form) in apps.iter().zip(forms) {
        let marked = &app.marked;
        let (head, body) = app.get_marked().await;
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

        let through_proxy = |path: &str| format!("http://127.0.0.1:11470{path}");
        for (other, address) in [
            "/",
            PATH,
            &format!("{PATH}?wt="),
            &marked.replace("?wt=", "?wt=0"),
            &format!("{marked}&a"),
        ]
        .map(|path| (path, through_proxy(path)))
        .into_iter()
        // The right one, but where nobody knows who asks.
        .chain([(&**marked, marked.clone())])
        {
            let port = [app.port, app.proxy][usize::from(address != *marked)];
            let (head, body) = app
                .answer(port, &address, "Accept-Encoding: gzip\r\n")
                .await;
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
    let (link, _events) = link_on(no_desktop()).await;
    for (form, status, body) in [
        ("no head", 200, "<p>é"),
        ("not a page", 200, "\"<head>\""),
        ("compressed", 200, "<head>"),
        ("error", 502, "<head>"),
        ("list", 200, "<head>"),
        ("empty", 304, ""),
    ] {
        let app = App::start(form, &script_address(&link)).await;
        let (head, answer) = app.get_marked().await;
        assert!(
            head.starts_with(&format!("http/1.1 {status}")),
            "{form}: {head}"
        );
        assert!(!answer.contains("<script"), "{form}: {answer}");
        assert!(answer.contains(body), "{form}: {answer}");
    }
}

/// The network was away for a moment. Nobody can load a page again in the app, so the app is told to do it.
#[tokio::test]
async fn a_page_that_did_not_come_is_asked_for_again() {
    let (log, _guard) = Log::start();
    let (link, _events) = link_on(no_desktop()).await;
    let refresh = |head: &str| {
        let (_, value) = head.split_once("\r\nrefresh: ")?;
        value.lines().next()?.parse::<u32>().ok()
    };

    let app = App::start("away every other time", &script_address(&link)).await;
    for _ in 0..2 {
        let (head, body) = app.get_marked().await;
        assert!(head.starts_with("http/1.1 500"), "{head}");
        assert!(!body.contains("<script"), "{body}");
        assert_eq!(refresh(&head), Some(1), "{head}");
        let (head, body) = app.get_marked().await;
        assert!(head.starts_with("http/1.1 200"), "{head}");
        assert!(body.contains("<script crossorigin"), "{body}");
        assert_eq!(refresh(&head), None, "{head}");
    }
    log.wait_for("Stremio's page did not come (500, asked for again in 1 s)")
        .await;

    // Only the page.
    let app = App::start("away", &script_address(&link)).await;
    let (head, _) = app.get_through_proxy("http://127.0.0.1:11470/").await;
    assert!(head.starts_with("http/1.1 500"), "{head}");
    assert_eq!(refresh(&head), None, "{head}");
    // It has an end. The page without the mark, which our program leaves behind, is no different.
    let plain = format!("http://127.0.0.1:11470{PATH}");
    let mut pauses = Vec::new();
    for n in 0..14 {
        let (head, _) = match n % 2 {
            0 => app.get_marked().await,
            _ => app.get_through_proxy(&plain).await,
        };
        pauses.push(refresh(&head));
    }
    let expected = [1, 2, 4, 8, 16, 30, 30, 30, 30, 30, 30, 30].map(Some);
    assert_eq!(pauses[..12], expected);
    assert_eq!(pauses[12..], [None, None]);
    log.wait_for("Stremio's page did not come (500, not asked for again)")
        .await;
}

#[tokio::test]
async fn without_the_program_the_page_is_as_it_was() {
    // One that is stuck: it takes the connection and says nothing.
    let stuck = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/x/page.js", stuck.local_addr().unwrap());
    let (link, _events) = link_on(no_desktop()).await;
    let gone = script_address(&link);
    drop(link);
    for address in [address, gone] {
        let mut app = App::start("writeHead", &address).await;
        let (_, body) = app.get_marked().await;
        assert_eq!(body, PAGE);
        assert!(app.node.child.try_wait().unwrap().is_none());
    }
}

const NOWHERE: &str = "http://127.0.0.1:1/x/page.js";

/// Takes one connection, reads what is said there up to the empty line, and gives `answer`.
async fn site(answer: &'static str) -> (u16, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut asked = Vec::new();
        while !asked.ends_with(b"\r\n\r\n") {
            asked.push(stream.read_u8().await.unwrap());
        }
        stream.write_all(answer.as_bytes()).await.unwrap();
        String::from_utf8(asked).unwrap()
    });
    (port, asked)
}

#[tokio::test]
async fn stremio_keeps_its_address_without_its_port() {
    // `guard.cjs` would end the server if it took port 11470.
    let (link, _events) = link_on(no_desktop()).await;
    let app = App::start("writeHead", &script_address(&link)).await;
    for host in ["127.0.0.1", "localhost"] {
        let address = format!("http://{host}:11470");
        let (_, body) = app
            .get_through_proxy(&format!("{address}{}", app.marked))
            .await;
        assert!(body.contains(&script_address(&link)), "{body}");
        // Stremio's server is told what it would be told without a proxy.
        let (head, body) = app
            .get_through_proxy(&format!("{address}/a%20b?c=/d"))
            .await;
        assert_eq!(body, PAGE);
        assert!(head.contains("x-seen: /a%20b?c=/d gzip"), "{head}");
        assert!(
            head.contains(&format!("x-from: {host}:11470,\r\n")),
            "{head}"
        );
        // The same through a tunnel.
        let tunnel = format!(
            "CONNECT {host}:11470 HTTP/1.1\r\nHost: x\r\n\r\nGET /t HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
        );
        let answer = say(app.proxy, &tunnel).await;
        assert!(
            answer.starts_with("HTTP/1.1 200 OK\r\n\r\nHTTP/1.1 200"),
            "{answer}"
        );
        assert!(answer.contains("/t -"), "{answer}");
    }
}

/// Everybody on the computer can see its port and the mark, on the command line of the app.
#[tokio::test]
async fn the_proxy_is_for_nobody_else() {
    let app = App::start("stranger", NOWHERE).await;
    for address in [&*app.marked, "/"] {
        let answer = app
            .get_through_proxy(&format!("http://127.0.0.1:11470{address}"))
            .await;
        assert_eq!(answer, (String::new(), "nothing".to_owned()));
        // Stremio's own server is as open as it is without us.
        assert_eq!(app.get(address).await.1, PAGE);
    }
}

#[tokio::test]
async fn what_the_server_asks_at_its_address_is_for_itself() {
    let mut theirs = Msg::new();
    theirs.set("https_proxy", "http://proxy.example:3128");
    theirs.set("no_proxy", "example.org");
    let app = App::start_with("asks", NOWHERE, free_port(), &theirs).await;
    let (_, body) = app.get("/").await;
    let port = app.port;
    assert_eq!(
        body,
        format!(
            "[\"mine\",\"mine\",\"http://127.0.0.1:{port}/film?a=localhost:{port}\",\
             {{\"https_proxy\":\"http://proxy.example:3128\",\"no_proxy\":\"example.org\",\"NO_HTTPS_SERVER\":\"1\"}}]"
        )
    );
}

#[tokio::test]
async fn everything_else_is_passed_on() {
    let mut app = App::start("writeHead", NOWHERE).await;
    let (port, asked) =
        site("HTTP/1.1 206 Some of it\r\nX-Own: 1\r\nx-own: 2\r\nContent-Length: 2\r\n\r\nab")
            .await;
    let answer = app
        .get_through_proxy(&format!("http://127.0.0.1:{port}?q"))
        .await;
    assert_eq!(
        asked.await.unwrap(),
        format!(
            "GET /?q HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Own: a  b\r\nAccept-Encoding: gzip\r\nConnection: close\r\n\r\n"
        )
    );
    let head = "http/1.1 206 some of it\r\nx-own: 1\r\nx-own: 2\r\ncontent-length: 2";
    assert!(answer.0.starts_with(head), "{}", answer.0);
    assert_eq!(answer.1, "ab");

    // A tunnel is for the two ends, whoever speaks first and however much. The site ends it.
    let (port, asked) = site("welcome").await;
    let answer = say(
        app.proxy,
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\nhello\r\n\r\n"),
    )
    .await;
    assert_eq!(asked.await.unwrap(), "hello\r\n\r\n");
    assert_eq!(answer, "HTTP/1.1 200 OK\r\n\r\nwelcome");

    // Nobody there; and what is not said to a proxy, which is all that a website can say.
    let nobody = free_port();
    for address in [
        &format!("http://127.0.0.1:{nobody}/"),
        "/",
        &app.marked,
        "http://user@127.0.0.1:11470/",
        "https://127.0.0.1:11470/",
        "ftp://127.0.0.1/",
        "*",
    ] {
        let answer = app.get_through_proxy(address).await;
        assert_eq!(answer, (String::new(), "nothing".to_owned()), "{address}");
    }
    for request in [
        "CONNECT 127.0.0.1 HTTP/1.1\r\n\r\n",
        "GET http://127.0.0.1:11470/ HTTP/1.1\r\nHost: evil.example\r\n\r\n",
        "GET http://127.0.0.1:11470/ HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        "GET ws://127.0.0.1:11470/ HTTP/1.1\r\nHost: evil.example\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n",
    ] {
        assert_eq!(say(app.proxy, request).await, "", "{request}");
    }
    assert!(app.node.child.try_wait().unwrap().is_none());
}

/// Stremio's server lives on when a site answers with what cannot be passed on.
#[tokio::test]
async fn an_answer_that_node_does_not_write() {
    let mut app = App::start("writeHead", NOWHERE).await;
    for bad in [
        "HTTP/1.1 200 OK\r\nX-Bad: a\u{1}b\r\nContent-Length: 2\r\n\r\nab",
        "HTTP/1.1 200 O\u{1}K\r\nContent-Length: 2\r\n\r\nab",
    ] {
        let (port, asked) = site(bad).await;
        let answer = app
            .get_through_proxy(&format!("http://127.0.0.1:{port}/"))
            .await;
        asked.await.unwrap();
        assert_eq!(answer, (String::new(), "nothing".to_owned()), "{bad:?}");
        let (_, body) = app.get_through_proxy("http://127.0.0.1:11470/").await;
        assert_eq!(body, PAGE);
    }
    assert!(app.node.child.try_wait().unwrap().is_none());
}

#[tokio::test]
async fn our_link_goes_through_it() {
    let (link, mut events) = link_on(no_desktop()).await;
    let address = script_address(&link);
    let app = App::start("writeHead", &address).await;
    let link_address = address.replace("http:", "ws:").replace("/page.js", "/link");
    let host = address.split('/').nth(2).unwrap();
    let mut page = TcpStream::connect(("127.0.0.1", app.proxy)).await.unwrap();
    let hello = format!(
        "GET {link_address} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://127.0.0.1:11470\r\nUpgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    );
    page.write_all(hello.as_bytes()).await.unwrap();
    assert_eq!(next(&mut events).await, PageEvent::Attached);
    let mut answer = [0; 12];
    page.read_exact(&mut answer).await.unwrap();
    assert_eq!(&answer, b"HTTP/1.1 101");
    drop(page);
    assert_eq!(next(&mut events).await, GONE);
}

#[tokio::test]
async fn behind_a_proxy_of_the_person() {
    let (port, asked) = site("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nab").await;
    let mut theirs = Msg::new();
    theirs.set("HTTP_PROXY", format!("127.0.0.1:{port}"));
    theirs.set("no_proxy", "localhost, .not.example");
    let app = App::start_with("writeHead", NOWHERE, free_port(), &theirs).await;
    // Not for this computer, nor for what the person excepted.
    let (_, body) = app.get_through_proxy("http://127.0.0.1:11470/").await;
    assert_eq!(body, PAGE);
    let (_, body) = app.get_through_proxy("http://very.not.example/").await;
    assert_eq!(body, "nothing");
    let (_, body) = app.get_through_proxy("http://site.example/a").await;
    assert_eq!(body, "ab");
    let asked = asked.await.unwrap();
    assert!(
        asked.starts_with("GET http://site.example/a HTTP/1.1\r\n"),
        "{asked}"
    );

    let (port, asked) = site("HTTP/1.1 200 Fine\r\n\r\nab").await;
    let mut theirs = Msg::new();
    let with_login = format!("http://ana:p%40ss@127.0.0.1:{port}/");
    theirs.set("https_proxy", with_login);
    let app = App::start_with("writeHead", NOWHERE, free_port(), &theirs).await;
    let answer = say(app.proxy, "CONNECT site.example:443 HTTP/1.1\r\n\r\n").await;
    assert_eq!(answer, "HTTP/1.1 200 Fine\r\n\r\nab");
    assert_eq!(
        asked.await.unwrap(),
        "CONNECT site.example:443 HTTP/1.1\r\nHost: site.example:443\r\nProxy-Authorization: Basic YW5hOnBAc3M=\r\n\r\n"
    );
}

#[tokio::test]
async fn a_port_that_is_taken_for_a_moment() {
    let taken = listener();
    let port = taken.local_addr().unwrap().port();
    let app = App::start_with("writeHead", NOWHERE, port, &Msg::new()).await;
    drop(taken);
    let answers = async {
        while app.get_through_proxy("http://127.0.0.1:11470/").await.1 != PAGE {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    timeout(SOON, answers).await.unwrap();
}

/// Starts the server of our Stremio in this home, and gives the folder that it is told to use. The log has what the
/// program says when the page is asked for.
async fn folder_in(home: &Path) -> (String, String) {
    let (log, _guard) = Log::start();
    let (link, _events) = link_on(no_desktop()).await;
    let proxy = free_port();
    let hook = hook::hook(&script_address(&link), proxy, &Msg::new());
    let start = |form| App::start_in(Some(home), form, &hook.mark, &hook.option, proxy);
    let folder = start("folder").await.get("/").await.1;
    let app = start("writeHead").await;
    let (_, page) = app.get_marked().await;
    assert!(page.contains("<script crossorigin"), "{page}");
    (folder, log.text())
}

/// While there is only one log in the process, `tracing` switches a line off for everybody if a test without a log is the first to
/// get there. With this one there are always two.
static NO_LOG: LazyLock<Dispatch> = LazyLock::new(|| Dispatch::new(NoSubscriber::default()));

#[derive(Clone, Default)]
pub struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    /// For this thread, on which the whole test runs.
    pub fn start() -> (Log, tracing::subscriber::DefaultGuard) {
        LazyLock::force(&NO_LOG);
        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt().with_writer(move || writer.clone());
        (log, tracing::subscriber::set_default(subscriber.finish()))
    }

    pub fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }

    pub async fn wait_for(&self, line: &str) {
        let there = async {
            while !self.text().contains(line) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let there = timeout(SOON, there).await;
        assert!(there.is_ok(), "no {line:?} in {}", self.text());
    }
}

impl io::Write for Log {
    fn write(&mut self, text: &[u8]) -> io::Result<usize> {
        io::Write::write(&mut *self.0.lock().unwrap(), text)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn the_server_has_a_folder_of_its_own() {
    let home = TempDir::new().unwrap();
    let home = home.path();
    let (theirs, folder) = (home.join(".stremio-server"), home.join("data/stremiowt-rs"));
    let settings = folder.join("server-settings.json");
    let told = (folder.to_str().unwrap().to_owned(), String::new());

    // Stremio was never open here, or what it left cannot be read: its server makes its own settings.
    assert_eq!(folder_in(home).await, told);
    assert!(folder.is_dir() && !settings.exists());
    fs::create_dir(&theirs).unwrap();
    let theirs = theirs.join("server-settings.json");
    fs::write(&theirs, "{\"cacheSize\":").unwrap();
    assert_eq!(folder_in(home).await, told);
    assert!(!settings.exists());

    // The first time it gets the person's, except for the places.
    let text = r#"{"serverVersion":"4.20.17","appPath":"/a","cacheRoot":"/b","cacheSize":5,"cacheRootVersion":2,"cacheRootsToClean":["/c"],"btMaxConnections":null}"#;
    fs::write(&theirs, text).unwrap();
    assert_eq!(folder_in(home).await, told);
    let copied = r#"{"serverVersion":"4.20.17","cacheSize":5,"btMaxConnections":null}"#;
    assert_eq!(fs::read_to_string(&settings).unwrap(), copied);
    assert_eq!(fs::read_to_string(&theirs).unwrap(), text);

    // After that it has its own.
    fs::write(&settings, "{\"cacheSize\":7}").unwrap();
    assert_eq!(folder_in(home).await, told);
    assert_eq!(fs::read_to_string(&settings).unwrap(), "{\"cacheSize\":7}");
}

#[tokio::test]
async fn without_a_folder_stremio_starts_and_the_log_says_so() {
    let home = TempDir::new().unwrap();
    fs::write(home.path().join("data"), "a file in its place").unwrap();
    let (folder, log) = folder_in(home.path()).await;
    assert_eq!(folder, "none");
    let warning = "no folder for the server of our Stremio (ENOTDIR): it shares films and settings with any other Stremio";
    assert!(log.contains(warning), "{log}");
}

#[tokio::test]
async fn without_a_place_for_folders_neither() {
    let app = App::start("folder", NOWHERE).await;
    assert_eq!(app.get("/").await.1, "none");
    let (port, asked) = site("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").await;
    let app = App::start("writeHead", &format!("http://127.0.0.1:{port}/x/page.js")).await;
    app.get_marked().await;
    let asked = asked.await.unwrap();
    assert!(
        asked.contains("x-wt-no-folder: no XDG_DATA_HOME\r\n"),
        "{asked}"
    );
}
