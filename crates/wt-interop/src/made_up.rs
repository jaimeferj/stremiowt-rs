//! Made-up time, for rooms where every program is ours: it jumps ahead as soon as nobody has anything left to do. A
//! minute of waiting takes no time, and a slow computer changes nothing.
//!
//! Tokio's paused clock does that. Before it jumps it asks the system what has come in on the sockets, and what is sent to
//! 127.0.0.1 has come in at once. Not if it is held back in case there is more to send, so everybody here uses `set_nodelay`.

use std::cell::Cell;
use std::time::{Duration, SystemTime};

use tokio::runtime::Builder;
use tokio::time::Instant;

thread_local! {
    /// When the room on this thread began.
    static START: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Plays `room` to its end, on this thread alone. From then on, this process has a date only in here.
pub fn run<T>(room: impl Future<Output = T>) -> T {
    wt_session::MADE_UP_DATE.get_or_init(|| || date().as_millis() as i64);
    wt_relay::MADE_UP_DATE.get_or_init(|| || SystemTime::UNIX_EPOCH + date());
    crate::page::MADE_UP_DATE.get_or_init(|| || date().as_millis() as i64);
    let mut runtime = Builder::new_current_thread();
    let runtime = runtime.enable_all().start_paused(true).build();
    let runtime = runtime.expect("a runtime");
    let end = runtime.block_on(async {
        START.set(Some(Instant::now()));
        room.await
    });
    // Without waiting for whoever is still at it.
    runtime.shutdown_background();
    START.set(None);
    end
}

fn date() -> Duration {
    let start = START
        .get()
        .expect("a room with made-up time on this thread");
    Duration::from_secs(1_800_000_000) + start.elapsed()
}
