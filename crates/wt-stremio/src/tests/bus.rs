//! A session bus with a desktop on it that keeps the screen on, as far as this crate can tell.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use tempfile::TempDir;
use tokio::net::UnixListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use zbus::connection::Builder;
use zbus::{Guid, MessageStream, interface};

use crate::desktop::Bus;

pub struct Desktop {
    dir: TempDir,
    /// Who has a name on the bus.
    pub names: Arc<Mutex<BTreeSet<String>>>,
    /// Who keeps the screen on, and why.
    pub awake: watch::Receiver<Vec<(u32, String)>>,
    server: JoinHandle<()>,
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl Desktop {
    pub fn new() -> Desktop {
        let dir = TempDir::new().unwrap();
        let listener = UnixListener::bind(dir.path().join("bus")).unwrap();
        let names = Arc::<Mutex<BTreeSet<String>>>::default();
        let (locks, awake) = watch::channel(Vec::new());
        let server = tokio::spawn(serve(listener, names.clone(), Arc::new(locks)));
        Desktop {
            dir,
            names,
            awake,
            server,
        }
    }

    pub fn bus(&self) -> Bus {
        Bus(Some(format!(
            "unix:path={}",
            self.dir.path().join("bus").display()
        )))
    }
}

type Locks = Arc<watch::Sender<Vec<(u32, String)>>>;

async fn serve(listener: UnixListener, names: Arc<Mutex<BTreeSet<String>>>, locks: Locks) {
    let mut last = 0;
    loop {
        let (stream, _) = listener.accept().await.unwrap();
        last += 1000;
        let (names, locks, first) = (names.clone(), locks.clone(), last);
        tokio::spawn(async move {
            let saver = ScreenSaver {
                locks: locks.clone(),
                last: first,
            };
            let connection = Builder::unix_stream(stream.into_std().unwrap())
                .server(Guid::generate())
                .p2p()
                .serve_at("/org/freedesktop/DBus", Names { names })
                .serve_at("/org/freedesktop/ScreenSaver", saver)
                .build()
                .await
                .unwrap();
            let mut messages = MessageStream::from(connection);
            while let Some(Ok(_)) = messages.next().await {}
            // A desktop forgets the wishes of a program that is gone.
            locks.send_modify(|locks| locks.retain(|(cookie, _)| cookie / 1000 != first / 1000));
        });
    }
}

struct Names {
    names: Arc<Mutex<BTreeSet<String>>>,
}

#[interface(name = "org.freedesktop.DBus")]
impl Names {
    fn hello(&self) -> &str {
        ":1.1"
    }

    fn name_has_owner(&self, name: &str) -> bool {
        self.names.lock().unwrap().contains(name)
    }
}

struct ScreenSaver {
    locks: Locks,
    last: u32,
}

#[interface(name = "org.freedesktop.ScreenSaver")]
impl ScreenSaver {
    fn inhibit(&mut self, app: &str, reason: &str) -> u32 {
        self.last += 1;
        let lock = (self.last, format!("{app}: {reason}"));
        self.locks.send_modify(|locks| locks.push(lock));
        self.last
    }

    fn un_inhibit(&self, cookie: u32) {
        self.locks
            .send_modify(|locks| locks.retain(|(other, _)| *other != cookie));
    }
}
