//! How long a message takes to each person in the room and back. See docs/adr/ping-in-the-room.md.

use tokio::time::Instant;
use wt_ports::SessionEvent;
use wt_protocol::{Msg, Value, room};

use crate::core::Core;

/// After this it says more about a connection that was gone than about the way there.
const TOO_LATE_MS: i64 = 10_000;

/// Nothing has to be remembered about a question: its answer brings back when it was asked.
pub(crate) struct Pinger {
    /// An answer is found by it, and not by our name, which somebody else may have too.
    id: String,
    since: Instant,
}

impl Pinger {
    pub fn new() -> Self {
        Pinger {
            id: format!("{:016x}", rand::random::<u64>()),
            since: Instant::now(),
        }
    }

    fn now(&self) -> i64 {
        self.since.elapsed().as_millis() as i64
    }
}

impl Core {
    pub fn ping(&self) {
        if self.state().connected {
            self.post(&room::ping(&self.pinger.id, self.pinger.now()));
        }
    }

    pub fn on_ping(&self, msg: &Msg) {
        if let (Some(from), Some(id), Some(&Value::Int(at))) =
            (msg.str("from"), msg.str("id"), msg.get("at"))
        {
            self.post(&room::pong(from, id, at));
        }
    }

    pub fn on_pong(&self, msg: &Msg) {
        let (Some(from), Some(&Value::Int(at))) = (msg.str("from"), msg.get("at")) else {
            return;
        };
        if msg.str("id") != Some(&self.pinger.id) {
            return;
        }
        // Anybody can write anything there.
        let ms = self.pinger.now().saturating_sub(at);
        if (0..=TOO_LATE_MS).contains(&ms) {
            self.emit(SessionEvent::Ping {
                who: from.to_owned(),
                ms: ms as u32,
            });
        }
    }
}
