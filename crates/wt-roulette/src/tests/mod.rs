//! Most of these compare with what the original did, recorded in `tests/golden` by `interop/taste.sh`.

mod original;
mod room;
mod scenes;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rand::RngCore;
use regex::Regex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

fn golden(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// SplitMix64, as in `interop/dotnet/taste/Stubs.cs`.
struct Known(u64);

impl RngCore for Known {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }
    fn fill_bytes(&mut self, dest: &mut [u8]) {
        for chunk in dest.chunks_mut(8) {
            chunk.copy_from_slice(&self.next_u64().to_le_bytes()[..chunk.len()]);
        }
    }
}

/// Stremio's film catalogue on 127.0.0.1, answering from `catalog.tsv`.
struct FakeCatalogue {
    url: String,
    /// The first pattern that matches answers.
    answers: Mutex<Vec<Answer>>,
    asked: Mutex<Vec<String>>,
}

#[derive(Clone)]
struct Answer {
    path: Regex,
    delay: Duration,
    status: u16,
    body: String,
}

impl Answer {
    fn read(line: &str) -> Answer {
        let mut parts = line.splitn(4, '\t');
        let mut part = || parts.next().expect("pattern, delay, status, body");
        Answer {
            path: Regex::new(&format!("^(?:{})$", part())).unwrap(),
            delay: Duration::from_millis(part().parse().unwrap()),
            status: part().parse().unwrap(),
            body: part().to_owned(),
        }
    }
}

impl FakeCatalogue {
    async fn start() -> Arc<FakeCatalogue> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let answers = golden("catalog.tsv").lines().map(Answer::read).collect();
        let catalogue = Arc::new(FakeCatalogue {
            url: format!("http://{}", listener.local_addr().unwrap()),
            answers: Mutex::new(answers),
            asked: Mutex::default(),
        });
        let serving = catalogue.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serving.clone().serve(stream));
            }
        });
        catalogue
    }

    fn answer_first(&self, line: &str) {
        self.answers.lock().unwrap().insert(0, Answer::read(line));
    }

    async fn serve(self: Arc<Self>, mut stream: TcpStream) {
        let mut head = Vec::new();
        loop {
            while !head.ends_with(b"\r\n\r\n") {
                match stream.read_u8().await {
                    Ok(byte) => head.push(byte),
                    Err(_) => return,
                }
            }
            let request = String::from_utf8(std::mem::take(&mut head)).unwrap();
            let path = request
                .strip_prefix("GET ")
                .and_then(|r| r.split(' ').next())
                .expect("a GET request");
            self.asked.lock().unwrap().push(path.to_owned());
            let answer = {
                let answers = self.answers.lock().unwrap();
                let answer = answers.iter().find(|a| a.path.is_match(path)).cloned();
                answer.map(|mut answer| {
                    // What the pattern catches can be in the answer.
                    if let Some(id) = answer.path.captures(path).and_then(|c| c.get(1)) {
                        answer.body = answer.body.replace("$id", id.as_str());
                    }
                    answer
                })
            };
            let (delay, status, body) = match answer {
                Some(a) => (a.delay, a.status, a.body),
                None => (Duration::ZERO, 404, String::new()),
            };
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            let answer = format!(
                "HTTP/1.1 {status} x\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            if stream.write_all(answer.as_bytes()).await.is_err() {
                return;
            }
        }
    }
}
