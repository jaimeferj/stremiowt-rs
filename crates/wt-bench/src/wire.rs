//! The network between one person and the relay: a TCP proxy that takes a fixed time and counts what passes.
//!
//! It counts what our programs write. TCP, TLS and what Cloudflare adds come on top; those are only seen in a
//! measurement through a real tunnel. A new connection costs no time here, which favours 3.6: through a tunnel its
//! requests share one, but the first of them and every retry pay for it.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep_until};

use crate::clock::Traffic;

/// The header in which our program says that it knows the fast protocol, as our client writes it.
const FAST_HEADER: &str = "\r\nx-wt-fast:";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flow {
    pub bytes: u64,
    /// Bytes at the same instant count once: how often the network, and the radio of a laptop, is woken up.
    pub bursts: u64,
    last: Option<Instant>,
}

impl Flow {
    fn add(&mut self, bytes: usize) {
        let now = Some(Instant::now());
        self.bytes += bytes as u64;
        if self.last != now {
            self.bursts += 1;
            self.last = now;
        }
    }
}

/// What one person cost since the last [`Link::reset`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meter {
    pub sent: Flow,
    pub received: Flow,
    pub connections: u64,
}

#[derive(Clone)]
struct Road {
    relay: u16,
    delay: Duration,
    /// Whether to take our header out, so that both ends see an original program in the other.
    old: bool,
    meter: Arc<Mutex<Meter>>,
    traffic: Arc<Traffic>,
}

pub struct Link {
    pub url: String,
    meter: Arc<Mutex<Meter>>,
    open: watch::Sender<bool>,
    _tasks: JoinSet<()>,
}

impl Link {
    pub async fn start(
        traffic: Arc<Traffic>,
        relay: u16,
        delay: Duration,
        old: bool,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let url = format!("http://{}", listener.local_addr()?);
        let meter = Arc::<Mutex<Meter>>::default();
        let (open, gate) = watch::channel(true);
        let road = Road {
            relay,
            delay,
            old,
            meter: meter.clone(),
            traffic,
        };
        let mut tasks = JoinSet::new();
        tasks.spawn(async move {
            let mut connections = JoinSet::new();
            while let Ok((stream, _)) = listener.accept().await {
                if *gate.borrow() {
                    road.meter.lock().unwrap().connections += 1;
                    connections.spawn(carry(stream, road.clone(), gate.clone()));
                }
                while connections.try_join_next().is_some() {}
            }
        });
        Ok(Self {
            url,
            meter,
            open,
            _tasks: tasks,
        })
    }

    pub fn meter(&self) -> Meter {
        *self.meter.lock().unwrap()
    }

    pub fn reset(&self) {
        *self.meter.lock().unwrap() = Meter::default();
    }

    /// Cuts every connection and refuses new ones.
    pub fn cut(&self) {
        self.open.send_replace(false);
    }

    pub fn mend(&self) {
        self.open.send_replace(true);
    }
}

async fn carry(person: TcpStream, road: Road, mut gate: watch::Receiver<bool>) {
    let Ok(relay) = TcpStream::connect((Ipv4Addr::LOCALHOST, road.relay)).await else {
        return;
    };
    let _ = (person.set_nodelay(true), relay.set_nodelay(true));
    let (from_person, to_person) = person.into_split();
    let (from_relay, to_relay) = relay.into_split();
    tokio::select! {
        _ = async { tokio::join!(
            pump(from_person, to_relay, &road, true),
            pump(from_relay, to_person, &road, false),
        ) } => {}
        _ = gate.wait_for(|open| !open) => {}
    }
}

/// `up`: from the person to the relay.
async fn pump(mut from: OwnedReadHalf, mut to: OwnedWriteHalf, road: &Road, up: bool) {
    let (send, mut receive) = mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
    let read = async move {
        let mut buffer = vec![0; 65536];
        let mut first = true;
        loop {
            let count = from.read(&mut buffer).await.unwrap_or(0);
            let mut bytes = buffer[..count].to_vec();
            // Our client writes the head of a request in one piece, so it is all in the first bytes.
            if std::mem::take(&mut first) && up && road.old {
                without_our_header(&mut bytes);
            }
            if count > 0 {
                let mut meter = road.meter.lock().unwrap();
                let flow = if up {
                    &mut meter.sent
                } else {
                    &mut meter.received
                };
                flow.add(bytes.len());
            }
            let due = Instant::now() + road.delay;
            road.traffic.sent(due);
            // An empty one is the end.
            if send.send((due, bytes)).is_err() || count == 0 {
                return;
            }
        }
    };
    let write = async {
        while let Some((due, bytes)) = receive.recv().await {
            sleep_until(due).await;
            road.traffic.arrived();
            let end = bytes.is_empty();
            if end || to.write_all(&bytes).await.is_err() {
                let _ = to.shutdown().await;
                return;
            }
        }
    };
    tokio::join!(read, write);
}

fn without_our_header(head: &mut Vec<u8>) {
    let text = String::from_utf8_lossy(head).to_ascii_lowercase();
    if let Some(start) = text.find(FAST_HEADER).filter(|_| text.len() == head.len()) {
        let end = text[start + 2..].find("\r\n");
        head.drain(start..end.map_or(text.len(), |end| start + 2 + end));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::World;

    const DELAY: Duration = Duration::from_millis(40);

    #[test]
    fn only_our_header_is_taken_out() {
        let mut head = b"GET / HTTP/1.1\r\nx-wt-fast: 1; turn=1\r\nhost: a\r\n\r\n".to_vec();
        for _ in 0..2 {
            without_our_header(&mut head);
            assert_eq!(head, b"GET / HTTP/1.1\r\nhost: a\r\n\r\n");
        }
    }

    /// Answers every byte with two.
    async fn doubling() -> u16 {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                while let Ok(byte) = stream.read_u8().await {
                    let _ = stream.write_all(&[byte, byte]).await;
                }
            }
        });
        port
    }

    #[tokio::test(start_paused = true)]
    async fn a_question_and_its_answer_take_the_delay_twice_and_are_counted() {
        let world = World::new();
        let link = Link::start(world.traffic.clone(), doubling().await, DELAY, false)
            .await
            .unwrap();
        let address = link.url.strip_prefix("http://").unwrap().to_owned();
        let asked = tokio::spawn(async move {
            let mut stream = TcpStream::connect(address).await.unwrap();
            stream.write_all(b"abc").await.unwrap();
            let mut answer = [0; 6];
            stream.read_exact(&mut answer).await.unwrap();
            answer
        });
        let there = || asked.is_finished();
        let took = world.until(Duration::from_secs(5), there).await;
        assert_eq!(took, Some(DELAY * 2));
        assert_eq!(&asked.await.unwrap(), b"aabbcc");
        let meter = link.meter();
        assert_eq!((meter.sent.bytes, meter.received.bytes), (3, 6));
        assert_eq!((meter.sent.bursts, meter.received.bursts), (1, 1));
        assert_eq!(meter.connections, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_cut_ends_what_is_open_and_refuses_what_is_new_until_it_is_mended() {
        let world = World::new();
        let link = Link::start(world.traffic.clone(), doubling().await, DELAY, false)
            .await
            .unwrap();
        let address = link.url.strip_prefix("http://").unwrap().to_owned();
        let mut open = TcpStream::connect(&address).await.unwrap();
        world.pass(DELAY).await;
        link.cut();
        world.pass(DELAY).await;
        assert_eq!(open.read(&mut [0]).await.unwrap_or(0), 0);
        let mut refused = TcpStream::connect(&address).await.unwrap();
        world.pass(DELAY).await;
        assert_eq!(refused.read(&mut [0]).await.unwrap_or(0), 0);
        link.mend();
        let mut again = TcpStream::connect(&address).await.unwrap();
        again.write_all(b"a").await.unwrap();
        world.pass(DELAY * 3).await;
        assert_eq!(again.read_u8().await.unwrap(), b'a');
        assert_eq!(link.meter().connections, 2);
    }
}
