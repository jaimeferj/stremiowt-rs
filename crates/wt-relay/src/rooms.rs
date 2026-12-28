//! Who is in which room and what waits for them. No I/O and no clock: the caller says what time it is.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::sync::Notify;
use wt_protocol::json::JsonError;
use wt_protocol::{
    CONTROL_TYPES, FLOOD_MAX, FLOOD_TYPES, FLOOD_WINDOW_SECS, HOST_ONLY_TYPES,
    MAX_CLIENTS_PER_ROOM, MAX_QUEUE, Msg, json, room,
};

const NOTHING: &str = "[]";

#[derive(Default)]
pub(crate) struct Rooms {
    /// Nobody is the host until this is set.
    pub host_id: Option<String>,
    pub admin: bool,
    rooms: HashMap<String, Vec<Client>>,
}

struct Client {
    id: String,
    /// The one given on joining; later polls do not change it.
    name: String,
    queue: Vec<Arc<str>>,
    waiter: Option<Arc<Notify>>,
    polling: bool,
    last_seen: SystemTime,
    chats: VecDeque<SystemTime>,
}

pub(crate) enum Poll {
    Full,
    Answer(String),
    /// Nothing yet. Wait for this, or as long as a poll is held, then call [`Rooms::release`].
    Hold(Arc<Notify>),
}

impl Client {
    fn take_queue(&mut self) -> String {
        let answer = format!("[{}]", self.queue.join(","));
        self.queue.clear();
        self.waiter = None;
        self.polling = false;
        answer
    }

    fn wake(&self) {
        if let Some(waiter) = &self.waiter {
            waiter.notify_one();
        }
    }
}

/// The original reads the wall clock. A clock set back counts as no time passed.
fn since(now: SystemTime, then: SystemTime) -> Duration {
    now.duration_since(then).unwrap_or_default()
}

fn find<'a>(clients: &'a mut [Client], id: &str) -> Option<&'a mut Client> {
    clients.iter_mut().find(|c| c.id == id)
}

impl Rooms {
    pub fn poll(&mut self, room: &str, id: &str, name: &str, now: SystemTime) -> Poll {
        let clients = self.rooms.entry(room.to_owned()).or_default();
        let Some(client) = find(clients, id) else {
            if clients.len() >= MAX_CLIENTS_PER_ROOM {
                return Poll::Full;
            }
            clients.push(Client {
                id: id.to_owned(),
                name: name.to_owned(),
                queue: Vec::new(),
                waiter: None,
                polling: false,
                last_seen: now,
                chats: VecDeque::new(),
            });
            tracing::info!(room, name, "joined");
            announce(clients, true, name);
            let newcomer = clients.last_mut().expect("just added");
            return Poll::Answer(newcomer.take_queue());
        };
        client.last_seen = now;
        // An older poll of the same person is let go: it finds that it is no longer the one that waits.
        client.wake();
        if !client.queue.is_empty() {
            return Poll::Answer(client.take_queue());
        }
        let waiter = Arc::new(Notify::new());
        client.waiter = Some(waiter.clone());
        client.polling = true;
        Poll::Hold(waiter)
    }

    /// The answer of a poll that was held.
    pub fn release(
        &mut self,
        room: &str,
        id: &str,
        waiter: &Arc<Notify>,
        now: SystemTime,
    ) -> String {
        let Some(client) = self.rooms.get_mut(room).and_then(|r| find(r, id)) else {
            return NOTHING.to_owned();
        };
        client.last_seen = now;
        match &client.waiter {
            Some(current) if Arc::ptr_eq(current, waiter) => client.take_queue(),
            _ => NOTHING.to_owned(),
        }
    }

    /// Notes a sign of life. False when this person is not in the room.
    pub fn seen(&mut self, room: &str, id: &str, now: SystemTime) -> bool {
        match self.rooms.get_mut(room).and_then(|r| find(r, id)) {
            Some(client) => {
                client.last_seen = now;
                true
            }
            None => false,
        }
    }

    /// Hands a message to the others, unless a rule drops it: the sender is not told. An error means that it cannot
    /// be written again.
    pub fn send(
        &mut self,
        room: &str,
        id: &str,
        mut msg: Msg,
        now: SystemTime,
    ) -> Result<(), JsonError> {
        let Some(clients) = self.rooms.get_mut(room) else {
            return Ok(());
        };
        let Some(sender) = find(clients, id) else {
            return Ok(());
        };
        let kind = msg.kind().unwrap_or_default();
        let from_host = self.host_id.as_deref() == Some(id);
        if !from_host
            && (HOST_ONLY_TYPES.contains(&kind) || (self.admin && CONTROL_TYPES.contains(&kind)))
        {
            tracing::debug!(room, name = sender.name, kind, "dropped: only the host may");
            return Ok(());
        }
        if FLOOD_TYPES.contains(&kind) {
            let window = Duration::from_secs(FLOOD_WINDOW_SECS);
            while sender
                .chats
                .front()
                .is_some_and(|t| since(now, *t) > window)
            {
                sender.chats.pop_front();
            }
            if sender.chats.len() >= FLOOD_MAX {
                tracing::debug!(room, name = sender.name, kind, "dropped: too many");
                return Ok(());
            }
            sender.chats.push_back(now);
        }
        msg.set("from", &sender.name);
        let text = json::write_msg(&msg)?.into();
        broadcast(clients, &text, Some(id));
        Ok(())
    }

    /// Removes whoever has no poll open and has been silent for longer than `gone`.
    pub fn reap(&mut self, gone: Duration, now: SystemTime) {
        self.rooms.retain(|room, clients| {
            // Everyone goes first, then each departure is told: two at once are both missing from both lists.
            let left: Vec<Client> = clients
                .extract_if(.., |c| !c.polling && since(now, c.last_seen) > gone)
                .collect();
            for client in left {
                tracing::info!(room, name = client.name, "gone");
                announce(clients, false, &client.name);
            }
            !clients.is_empty()
        });
    }
}

fn announce(clients: &mut [Client], joined: bool, who: &str) {
    let members: Vec<String> = clients.iter().map(|c| c.name.clone()).collect();
    let text = json::write_msg(&room::presence(joined, who, &members))
        .expect("names in a list can always be written")
        .into();
    broadcast(clients, &text, None);
}

fn broadcast(clients: &mut [Client], text: &Arc<str>, except: Option<&str>) {
    for client in clients {
        if Some(client.id.as_str()) == except {
            continue;
        }
        if client.queue.len() < MAX_QUEUE {
            client.queue.push(text.clone());
        }
        client.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GONE: Duration = Duration::from_secs(45);

    fn at(millis: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(1_800_000_000_000 + millis)
    }

    fn join(rooms: &mut Rooms, ids: &[&str], now: SystemTime) {
        for id in ids {
            assert!(matches!(rooms.poll("ROOM", id, id, now), Poll::Answer(_)));
        }
    }

    /// What waits for someone, or None when a poll would be held.
    fn waiting(rooms: &mut Rooms, id: &str, now: SystemTime) -> Option<String> {
        match rooms.poll("ROOM", id, id, now) {
            Poll::Answer(answer) => Some(answer),
            Poll::Hold(waiter) => {
                rooms.release("ROOM", id, &waiter, now);
                None
            }
            Poll::Full => panic!("full"),
        }
    }

    fn chat(rooms: &mut Rooms, now: SystemTime) -> bool {
        let msg = json::parse_msg(r#"{"type":"chat"}"#).unwrap().unwrap();
        rooms.send("ROOM", "a", msg, now).unwrap();
        waiting(rooms, "b", now).is_some()
    }

    #[test]
    fn sixth_chat_waits_until_the_first_is_over_ten_seconds_old() {
        let mut rooms = Rooms::default();
        join(&mut rooms, &["a", "b"], at(0));
        for n in 0..5 {
            assert!(chat(&mut rooms, at(n * 100)));
        }
        assert!(!chat(&mut rooms, at(9_000)));
        assert!(!chat(&mut rooms, at(10_000)));
        assert!(chat(&mut rooms, at(10_001)));
        assert!(!chat(&mut rooms, at(10_100)));
        assert!(chat(&mut rooms, at(10_101)));
    }

    #[test]
    fn silent_for_more_than_the_limit_is_gone() {
        let mut rooms = Rooms::default();
        join(&mut rooms, &["a", "b"], at(0));
        rooms.seen("ROOM", "b", at(10_000));
        rooms.reap(GONE, at(45_000));
        assert!(rooms.seen("ROOM", "a", at(0)));
        rooms.reap(GONE, at(45_001));
        assert!(!rooms.seen("ROOM", "a", at(45_001)));
        assert_eq!(
            waiting(&mut rooms, "b", at(45_001)).unwrap(),
            r#"[{"type":"presence","event":"leave","who":"a","members":["b"]}]"#
        );
        rooms.reap(GONE, at(200_000));
        assert!(rooms.rooms.is_empty());
    }

    #[test]
    fn whoever_has_a_poll_open_stays() {
        let mut rooms = Rooms::default();
        join(&mut rooms, &["a"], at(0));
        let Poll::Hold(waiter) = rooms.poll("ROOM", "a", "a", at(0)) else {
            panic!("not held");
        };
        rooms.reap(GONE, at(100_000));
        assert_eq!(rooms.release("ROOM", "a", &waiter, at(100_000)), "[]");
        rooms.reap(GONE, at(145_000));
        assert!(!rooms.rooms.is_empty());
        rooms.reap(GONE, at(145_001));
        assert!(rooms.rooms.is_empty());
    }

    #[test]
    fn a_clock_set_back_removes_nobody_and_keeps_counting() {
        let mut rooms = Rooms::default();
        join(&mut rooms, &["a", "b"], at(100_000));
        for _ in 0..5 {
            assert!(chat(&mut rooms, at(100_000)));
        }
        assert!(!chat(&mut rooms, at(0)));
        rooms.reap(GONE, at(0));
        assert!(rooms.seen("ROOM", "a", at(0)));
    }
}
