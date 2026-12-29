//! What the tests use instead of iroh's public address lookup. It answers as the real one was seen to.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::sleep;

pub struct StandIn {
    pub address: String,
    state: Arc<Mutex<State>>,
    task: JoinHandle<()>,
}

#[derive(Default)]
pub struct State {
    /// By their key: a signature of 64 bytes, a time of 8, and the rest.
    pub records: HashMap<String, Vec<u8>>,
    /// `GET /pkarr/…`
    pub asked: Vec<String>,
    /// Answers with this instead.
    pub fails: Option<u16>,
    /// Leaves everyone waiting until it is not.
    pub is_silent: bool,
}

impl StandIn {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/pkarr", listener.local_addr().unwrap());
        let state = Arc::<Mutex<State>>::default();
        let shared = state.clone();
        let task = tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                tokio::spawn(answer(BufReader::new(stream), shared.clone()));
            }
        });
        Self {
            address,
            state,
            task,
        }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn answer(mut stream: BufReader<TcpStream>, state: Arc<Mutex<State>>) -> Option<()> {
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if stream.read_line(&mut head).await.ok()? == 0 {
            return None;
        }
    }
    let mut first = head.split(' ');
    let (method, path) = (first.next()?, first.next()?);
    let key = path.strip_prefix("/pkarr/")?.to_owned();
    let length = head.lines().find_map(|line| {
        line.to_lowercase()
            .strip_prefix("content-length: ")?
            .parse()
            .ok()
    });
    let mut body = vec![0; length.unwrap_or(0)];
    stream.read_exact(&mut body).await.ok()?;

    state.lock().unwrap().asked.push(format!("{method} {path}"));
    while state.lock().unwrap().is_silent {
        sleep(Duration::from_millis(10)).await;
    }
    let (status, body) = {
        let mut state = state.lock().unwrap();
        match (state.fails, method) {
            (Some(status), _) => (status, Vec::new()),
            (None, "PUT") => {
                let old = state.records.get(&key);
                // An older one is left out, and nobody is told.
                if old.is_none_or(|old| old[64..72] < body[64..72]) {
                    state.records.insert(key, body);
                }
                (204, Vec::new())
            }
            (None, _) => match state.records.get(&key) {
                Some(record) => (200, record.clone()),
                None => (404, b"no such record".to_vec()),
            },
        }
    };
    let length = body.len();
    let head =
        format!("HTTP/1.1 {status} X\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
    stream.write_all(head.as_bytes()).await.ok()?;
    stream.write_all(&body).await.ok()
}
