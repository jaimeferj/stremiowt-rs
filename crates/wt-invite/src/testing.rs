//! What the tests use instead of the Internet and of `cloudflared`.

use std::fs;
use std::os::unix::fs::symlink;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use crate::tunnel::Settings;

#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    pub path: String,
    /// In lower case.
    pub head: String,
    pub body: String,
}

/// A web server on a free port of this machine.
pub struct Server {
    pub url: String,
    requests: Arc<Mutex<Vec<Request>>>,
    task: JoinHandle<()>,
}

impl Server {
    /// `answer` gives the whole HTTP answer, or nothing to leave the client waiting.
    pub async fn start(
        answer: impl Fn(&Request) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::<Mutex<Vec<Request>>>::default();
        let (seen, answer) = (requests.clone(), Arc::new(answer));
        let task = tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let (seen, answer) = (seen.clone(), answer.clone());
                tokio::spawn(async move {
                    let mut stream = BufReader::new(stream);
                    let Some(request) = read(&mut stream).await else {
                        return;
                    };
                    let answer = answer(&request);
                    seen.lock().unwrap().push(request);
                    match answer {
                        Some(answer) => {
                            let _ = stream.write_all(answer.as_bytes()).await;
                        }
                        None => std::future::pending().await,
                    }
                });
            }
        });
        Self {
            url,
            requests,
            task,
        }
    }

    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn read(stream: &mut BufReader<TcpStream>) -> Option<Request> {
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if stream.read_line(&mut head).await.ok()? == 0 {
            return None;
        }
    }
    let mut first = head.split(' ');
    let (method, path) = (first.next()?.to_owned(), first.next()?.to_owned());
    let head = head.to_lowercase();
    let length = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length: "))
        .map_or(0, |n| n.parse().unwrap());
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await.ok()?;
    Some(Request {
        method,
        path,
        head,
        body: String::from_utf8(body).unwrap(),
    })
}

pub fn reply(status: u16, body: &str) -> Option<String> {
    Some(format!(
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ))
}

pub const ADDRESS: &str = "https://quiet-fake-name.trycloudflare.com";
/// A `cloudflared` that opens a tunnel and keeps it open.
pub const GOOD: &str = "
echo '2026-01-01T00:00:00Z INF Requesting new quick Tunnel on trycloudflare.com...' >&2
echo '2026-01-01T00:00:00Z INF |  https://quiet-fake-name.trycloudflare.com  |' >&2
echo '2026-01-01T00:00:00Z INF Registered tunnel connection connIndex=0' >&2
exec sleep 30";

/// A data directory with a fake `cloudflared` that does this. It is a link to a script of the repository: a
/// script written here could not always be run, while a test next to this one starts a process of its own.
pub fn data_dir(behave: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-cloudflared.sh");
    symlink(fake, dir.path().join("cloudflared")).unwrap();
    fs::write(dir.path().join("behave"), behave).unwrap();
    dir
}

/// Never the Internet: no download, and `site` stands for the address of the tunnel.
pub fn settings(site: &str) -> Settings {
    Settings {
        download: None,
        address_within: Duration::from_secs(20),
        works_within: Duration::from_secs(20),
        pause: Duration::from_millis(5),
        probe: Some(site.to_owned()),
        ..Settings::default()
    }
}

/// The number of the fake `cloudflared` that ran last.
pub fn pid(data: &TempDir) -> u32 {
    let pid = fs::read_to_string(data.path().join("pid")).unwrap();
    pid.trim().parse().unwrap()
}

pub fn is_running(pid: u32) -> bool {
    // The state comes after the name in brackets. `Z` has ended, and its parent has not been told yet.
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|stat| !stat.rsplit(')').next().unwrap().starts_with(" Z"))
}

pub fn wait_until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(20), "not yet: {what}");
        thread::sleep(Duration::from_millis(10));
    }
}
