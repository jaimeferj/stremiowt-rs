//! The room server a host runs: long polling over HTTP/1.1, byte for byte what `Relay.cs` answers, and the fast
//! protocol for whoever asks for it.

mod call;
mod fast;
mod http;
mod role;
mod rooms;

use std::future::poll_fn;
use std::io;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::task::Poll;
use std::time::{Duration, SystemTime};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use wt_fast::clock::Clock;
use wt_ports::{BoxStream, RelayControl};

use rooms::{Now, Rooms};

#[derive(Clone, Debug)]
pub struct RelayConfig {
    /// Taken over by a free port if it is in use.
    pub port: u16,
    /// Listen on every address instead of only this machine.
    pub lan: bool,
    pub timings: Timings,
}

/// Shorter ones are for tests.
#[derive(Clone, Debug)]
pub struct Timings {
    /// How long a poll with nothing to say is held.
    pub hold: Duration,
    /// Silence after which someone is considered gone.
    pub gone: Duration,
    /// How often that is checked.
    pub reap: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            hold: Duration::from_secs(25),
            gone: Duration::from_secs(45),
            reap: Duration::from_secs(5),
        }
    }
}

impl Default for RelayConfig {
    fn default() -> Self {
        Self {
            port: 8787,
            lan: false,
            timings: Timings::default(),
        }
    }
}

/// A running relay. Dropping it closes the rooms.
pub struct Relay {
    port: u16,
    door: Arc<Door>,
    shared: Arc<Shared>,
    /// Stopped when dropped, held polls included.
    _tasks: JoinSet<()>,
    /// Those handed to [`Relay::serve`] and [`Relay::serve_call`]. Stopped when dropped too.
    streams: Mutex<JoinSet<()>>,
}

struct Shared {
    timings: Timings,
    rooms: Mutex<Rooms>,
    clock: Clock,
    /// Streams that may be open without having said who they are.
    strangers: Semaphore,
    /// Streams that may be open after that.
    seats: Semaphore,
    /// Where the relay of a call listens on this computer. 0 while there is none.
    call: AtomicU16,
    /// Connections to it that may be open.
    callers: Semaphore,
}

/// For tests whose time is made up, like the session's.
#[doc(hidden)]
pub static MADE_UP_DATE: OnceLock<fn() -> SystemTime> = OnceLock::new();

impl Shared {
    fn rooms(&self) -> MutexGuard<'_, Rooms> {
        self.rooms.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn now(&self) -> Now {
        Now {
            wall: MADE_UP_DATE
                .get()
                .map_or_else(SystemTime::now, |date| date()),
            clock: self.clock.now(),
        }
    }

    fn call_relay(&self) -> Option<u16> {
        Some(self.call.load(Ordering::Relaxed)).filter(|port| *port != 0)
    }
}

/// The listener, where [`Relay::drop`] can reach it: a stopped task lets go of what it owns a little later, and the
/// next relay may want the port at once.
struct Door(Mutex<Option<TcpListener>>);

impl Door {
    fn listener(&self) -> MutexGuard<'_, Option<TcpListener>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// None once closed.
    async fn accept(&self) -> Option<io::Result<TcpStream>> {
        poll_fn(|cx| match &*self.listener() {
            Some(listener) => listener
                .poll_accept(cx)
                .map_ok(|(stream, _)| stream)
                .map(Some),
            None => Poll::Ready(None),
        })
        .await
    }
}

impl Relay {
    pub async fn start(config: RelayConfig) -> io::Result<Relay> {
        let address = if config.lan {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        };
        let listener = match TcpListener::bind((address, config.port)).await {
            Ok(listener) => listener,
            Err(error) => {
                tracing::warn!(port = config.port, %error, "port not available, taking a free one");
                TcpListener::bind((address, 0)).await?
            }
        };
        let port = listener.local_addr()?.port();
        let door = Arc::new(Door(Mutex::new(Some(listener))));
        let shared = Arc::new(Shared {
            timings: config.timings,
            rooms: Mutex::default(),
            clock: Clock::start(),
            strangers: Semaphore::new(fast::MAX_STRANGERS),
            seats: Semaphore::new(fast::MAX_STREAMS),
            call: AtomicU16::new(0),
            callers: Semaphore::new(call::MAX_CALLERS),
        });
        let mut tasks = JoinSet::new();
        tasks.spawn(accept(door.clone(), shared.clone()));
        tasks.spawn(reap(shared.clone()));
        Ok(Relay {
            port,
            door,
            shared,
            _tasks: tasks,
            streams: Mutex::default(),
        })
    }

    /// Speaks the fast protocol with a guest over a stream that did not come through our port. Returns at once; the
    /// stream is closed when either side ends it or the relay is dropped. Call it from within the runtime.
    pub fn serve(&self, stream: BoxStream) {
        let shared = self.shared.clone();
        self.spawn(async move { fast::serve(stream, &shared).await });
    }

    /// The same for somebody who wants the relay of the call: they ask for it as they would at our port, and can ask for
    /// nothing else.
    pub fn serve_call(&self, stream: BoxStream) {
        let shared = self.shared.clone();
        self.spawn(async move { call::serve(stream, &shared).await });
    }

    fn spawn(&self, serve: impl Future<Output = ()> + Send + 'static) {
        let mut streams = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
        while streams.try_join_next().is_some() {}
        streams.spawn(serve);
    }

    /// Passes everything under `/call/` on to the relay of a call, which listens on this port of this computer.
    /// Without one, that is an address like any other that we don't know.
    pub fn set_call_relay(&self, port: Option<u16>) {
        self.shared.call.store(port.unwrap_or(0), Ordering::Relaxed);
    }

    /// The port really in use.
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.door.listener().take();
    }
}

impl RelayControl for Relay {
    fn set_host_id(&self, id: &str) {
        self.shared.rooms().role.home = Some(id.to_owned());
    }

    fn set_admin(&self, on: bool) {
        let mut rooms = self.shared.rooms();
        // The role may have gone before the program here has heard of it.
        if !rooms.role.is_away() {
            rooms.admin = on;
        }
    }
}

async fn accept(door: Arc<Door>, shared: Arc<Shared>) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            accepted = door.accept() => match accepted {
                Some(Ok(stream)) => {
                    #[cfg(windows)]
                    keep_from_programs(&stream);
                    let shared = shared.clone();
                    connections.spawn(async move { http::handle(stream, &shared).await });
                }
                // The original stops listening for good here, for instance when it runs out of file handles.
                Some(Err(error)) => {
                    tracing::warn!(%error, "connection not accepted");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                None => return,
            },
            Some(_) = connections.join_next() => {}
        }
    }
}

/// Without this, a program we start later holds the connection too, and the other end does not see it end with us. Rust
/// does it for the listener, but not for what that accepts.
#[cfg(windows)]
pub fn keep_from_programs(stream: &TcpStream) {
    if let Err(error) = socket2::SockRef::from(stream).set_no_inherit(true) {
        tracing::warn!(%error, "programs started from now on will hold this connection");
    }
}

async fn reap(shared: Arc<Shared>) {
    loop {
        tokio::time::sleep(shared.timings.reap).await;
        let now = shared.now();
        shared.rooms().reap(shared.timings.gone, now);
    }
}

/// Whether a StremioWT relay answers on this port of this machine (3 s at most).
pub async fn answers(port: u16) -> bool {
    tokio::time::timeout(Duration::from_secs(3), greets(port))
        .await
        .is_ok_and(|asked| asked.unwrap_or(false))
}

async fn greets(port: u16) -> io::Result<bool> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
    let request = format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await?;
    let mut answer = Vec::new();
    stream.take(65536).read_to_end(&mut answer).await?;
    let answer = String::from_utf8_lossy(&answer);
    Ok(answer.starts_with("HTTP/1.1 2") && answer.contains(http::GREETING))
}
