//! Made-up time: two hours pass in seconds, and every delay comes out the same on any machine.
//!
//! Sockets are real, so tokio must not jump to the next timer by itself: it cannot see bytes on their way. Time only
//! moves in [`World::pass`], once nobody has anything left to do.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;

use tokio::time::Instant;

/// How often things happen that no byte on its way announces: timers, video players.
pub const TICK: Duration = Duration::from_millis(50);
/// How often everyone gets a turn without anything moving before time goes on.
const QUIET_TURNS: u32 = 40;

/// The date, for whoever asks the system for it: the session does, because a real computer may sleep for a while.
/// It moves with the made-up time.
pub fn unix_ms() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    1_800_000_000_000 + START.get_or_init(Instant::now).elapsed().as_millis() as i64
}

/// Tokio leaves a paused clock alone while a blocking task runs, so this one runs until it is dropped.
struct Still(#[allow(dead_code)] mpsc::Sender<()>);

/// What is on its way in every [`crate::wire::Link`].
#[derive(Default)]
pub struct Traffic {
    due: Mutex<BTreeSet<Instant>>,
    moved: AtomicU64,
}

impl Traffic {
    pub fn sent(&self, due: Instant) {
        self.due.lock().unwrap().insert(due);
        self.moved.fetch_add(1, Ordering::Relaxed);
    }

    pub fn arrived(&self) {
        self.moved.fetch_add(1, Ordering::Relaxed);
    }

    /// When the next bytes arrive after `now`.
    fn next(&self, now: Instant) -> Option<Instant> {
        let mut due = self.due.lock().unwrap();
        while due.first().is_some_and(|first| *first <= now) {
            due.pop_first();
        }
        due.first().copied()
    }
}

pub struct World {
    pub traffic: Arc<Traffic>,
    _still: Still,
}

impl World {
    pub fn new() -> Self {
        wt_session::MADE_UP_DATE.get_or_init(|| unix_ms);
        let (alive, gone) = mpsc::channel::<()>();
        tokio::task::spawn_blocking(move || gone.recv());
        Self {
            traffic: Arc::default(),
            _still: Still(alive),
        }
    }

    /// Lets everyone finish what they are doing. No time passes.
    async fn settle(&self) {
        let moves = || self.traffic.moved.load(Ordering::Relaxed);
        let mut moved = moves();
        let mut quiet = 0;
        while quiet < QUIET_TURNS {
            // Each turn also asks the system which sockets have something.
            tokio::task::yield_now().await;
            let now = moves();
            quiet = if now == moved { quiet + 1 } else { 0 };
            moved = now;
        }
    }

    pub async fn pass(&self, time: Duration) {
        self.until(time, || false).await;
    }

    /// Lets time pass until `there`, and says how much. `None` if it did not come within `patience`.
    pub async fn until(&self, patience: Duration, there: impl Fn() -> bool) -> Option<Duration> {
        let started = Instant::now();
        let end = started + patience;
        loop {
            self.settle().await;
            if there() {
                return Some(started.elapsed());
            }
            let now = Instant::now();
            if now >= end {
                return None;
            }
            let mut next = end.min(now + TICK);
            if let Some(due) = self.traffic.next(now) {
                next = next.min(due);
            }
            tokio::time::advance(next - now).await;
        }
    }
}
