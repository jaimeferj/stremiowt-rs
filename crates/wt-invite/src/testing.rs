//! What the tests use instead of the Internet and of `cloudflared`.

use std::env::consts::EXE_SUFFIX;
use std::fs::{self, File, TryLockError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use crate::tunnel::{PROGRAM, Settings};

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

/// A data directory with `examples/fake-cloudflared.rs` in it, which does what this word means there.
pub fn data_dir(behave: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    // `cargo test` builds the examples too, unless told to test only one thing. How far above the tests they are depends
    // on the version of Cargo.
    let name = format!("examples/fake-cloudflared{EXE_SUFFIX}");
    let tests = std::env::current_exe().unwrap();
    let fake = (tests.ancestors().map(|above| above.join(&name)))
        .find(|fake| fake.exists())
        .expect("first: cargo build -p wt-invite --examples");
    // A copy could not always be run on Linux, while a test next to this one starts a process of its own. Windows
    // has no links without special rights, and no such problem.
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(fake, dir.path().join(PROGRAM)).unwrap();
    #[cfg(windows)]
    fs::copy(fake, dir.path().join(PROGRAM)).unwrap();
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

/// Each fake `cloudflared` holds a lock for as long as it lives. Fails if none ever ran.
pub fn is_running(data: &TempDir) -> bool {
    let lock = File::open(data.path().join("running")).unwrap();
    match lock.try_lock() {
        Ok(()) => false,
        Err(TryLockError::WouldBlock) => true,
        Err(e) => panic!("{e}"),
    }
}

pub fn wait_until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(20), "not yet: {what}");
        thread::sleep(Duration::from_millis(10));
    }
}
