//! Who is in which room and what waits for them. No I/O and no clock: the caller says what time it is.
//!
//! Polls of 3.6 and whoever speaks the fast protocol (`docs/FAST.md`) come here alike. The rules are here, once.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::sync::Notify;
use wt_fast::clock;
use wt_fast::host::{self, HostIs, ToRelay};
use wt_fast::notes::Place;
use wt_protocol::json::JsonError;
use wt_protocol::{
    CONTROL_TYPES, FLOOD_MAX, FLOOD_TYPES, FLOOD_WINDOW_SECS, HOST_ONLY_TYPES,
    MAX_CLIENTS_PER_ROOM, MAX_QUEUE, Msg, json, room,
};

use crate::role::Role;

const NOTHING: &str = "[]";
/// The relay for calls is there. Only from home, where it is, whoever the host is.
const CALL_RELAY: &str = "rs-call-relay";
/// Somebody is in the call under this `id`, or not any more.
const CALL_HERE: &str = "rs-call-here";
const CALL_GONE: &str = "rs-call-gone";
/// A guest who says that something was said longer ago than this, in milliseconds, is not believed.
const MAX_AGO: u32 = 60_000;

#[derive(Default)]
pub(crate) struct Rooms {
    pub role: Role,
    /// Host controls.
    pub admin: bool,
    rooms: HashMap<String, Vec<Client>>,
}

#[derive(Clone, Copy)]
pub(crate) struct Now {
    /// The time of day, which is what the original counts with.
    pub wall: SystemTime,
    /// The relay's clock, which the fast protocol tells to guests.
    pub clock: u32,
}

pub(crate) struct Client {
    pub id: String,
    /// The one given on joining; later polls do not change it.
    pub name: String,
    pub queue: VecDeque<Queued>,
    waiter: Option<Arc<Notify>>,
    /// A poll is held, or a stream is open.
    polling: bool,
    last_seen: SystemTime,
    chats: VecDeque<SystemTime>,
    /// Their `id` in the call. Two people may have the same name, so the others cannot tell whose it is.
    call: Option<String>,
    /// None for whoever speaks 3.6.
    fast: Option<Fast>,
    /// What they last heard about the host on this visit.
    pub told: Option<(HostIs, bool)>,
}

#[derive(Clone)]
pub(crate) struct Queued {
    pub text: Arc<str>,
    /// When, on the relay's clock.
    pub said: u32,
}

/// One stay in the room of someone who counts messages.
#[derive(Clone, Copy)]
struct Fast {
    /// Of the protocol: the one we both know.
    version: u32,
    visit: u64,
    /// The visit they thought they were on when this one began. They go on saying so until they hear of this one.
    before: Option<u64>,
    /// They have heard of this one. Whoever still names the one before is late, or someone else.
    named: bool,
    /// Of the poll or stream that has the place.
    turn: u32,
    /// The last message that is known to have arrived. The queue holds the ones after it.
    seen: u32,
    /// The last one that came from there.
    got: u32,
}

pub(crate) enum Poll {
    Full,
    Answer(String),
    /// Nothing yet. Wait for this, or as long as a poll is held, then call [`Rooms::release`].
    Hold(Arc<Notify>),
}

pub(crate) enum Claim {
    Full,
    /// A newer poll or stream of the same person has the place.
    Late,
    /// Until someone newer takes it or [`Rooms::hang_up`].
    Yours(Held),
}

pub(crate) struct Held {
    pub visit: u64,
    pub seen: u32,
    pub got: u32,
    /// Wakes when [`Rooms::after`] has something to tell.
    pub waiter: Arc<Notify>,
}

/// What became of a message.
pub(crate) enum Heard {
    /// Told to the others, dropped by a rule, or here for the second time. The sender is not told which.
    Fine,
    NotHere,
    BadMsg,
    BadJson,
    /// It could be read but cannot be written again.
    Unwritable,
}

impl Client {
    /// Whether they speak a version that can say who the host is.
    pub fn knows_of_host(&self) -> bool {
        self.fast.is_some_and(|fast| fast.version >= host::SINCE)
    }

    pub fn knows_clock(&self) -> bool {
        self.polling && self.fast.is_some_and(|fast| fast.version >= 3)
    }

    // Only at a change of connection, after counting what arrived. Nothing still on its way is numbered again until then.
    fn forget_clock(&mut self) {
        let knows_host = self.knows_of_host();
        self.queue.retain_mut(|queued| {
            let Ok(Some(mut msg)) = json::parse_msg(&queued.text) else {
                return true;
            };
            if msg.kind() == Some("rs-clock") || (!knows_host && HostIs::read(&msg).is_some()) {
                return false;
            }
            if msg.contains("rsClock") {
                msg.remove("rsClock");
                queued.text = json::write_msg(&msg).expect("already written").into();
            }
            true
        });
    }

    fn take_queue(&mut self) -> String {
        let texts: Vec<&str> = self.queue.iter().map(|message| &*message.text).collect();
        let answer = format!("[{}]", texts.join(","));
        self.queue.clear();
        self.let_go();
        answer
    }

    fn let_go(&mut self) {
        self.waiter = None;
        self.polling = false;
    }

    fn hold(&mut self) -> Arc<Notify> {
        let waiter = Arc::new(Notify::new());
        self.waiter = Some(waiter.clone());
        self.polling = true;
        waiter
    }

    fn is_held_by(&self, waiter: &Arc<Notify>) -> bool {
        matches!(&self.waiter, Some(current) if Arc::ptr_eq(current, waiter))
    }

    pub fn wake(&self) {
        if let Some(waiter) = &self.waiter {
            waiter.notify_one();
        }
    }

    /// Everything up to number `seen` of this visit has arrived.
    fn confirm(&mut self, seen: u32) {
        if let Some(fast) = &mut self.fast {
            fast.named = true;
            let arrived = seen.saturating_sub(fast.seen).min(self.queue.len() as u32);
            self.queue.drain(..arrived as usize);
            fast.seen += arrived;
        }
    }
}

/// The original reads the wall clock. A clock set back counts as no time passed.
pub(crate) fn since(now: SystemTime, then: SystemTime) -> Duration {
    now.duration_since(then).unwrap_or_default()
}

fn find<'a>(clients: &'a mut [Client], id: &str) -> Option<&'a mut Client> {
    clients.iter_mut().find(|c| c.id == id)
}

impl Rooms {
    /// Whoever is not in the room yet joins it. None when it is full.
    fn enter(&mut self, room: &str, id: &str, name: &str, now: Now) -> Option<&mut Client> {
        let clients = self.rooms.entry(room.to_owned()).or_default();
        if let Some(at) = clients.iter().position(|c| c.id == id) {
            clients[at].last_seen = now.wall;
            return Some(&mut clients[at]);
        }
        if clients.len() >= MAX_CLIENTS_PER_ROOM {
            return None;
        }
        clients.push(Client {
            id: id.to_owned(),
            name: name.to_owned(),
            queue: VecDeque::new(),
            waiter: None,
            polling: false,
            last_seen: now.wall,
            chats: VecDeque::new(),
            call: None,
            fast: None,
            told: None,
        });
        tracing::info!(people = clients.len(), "joined");
        announce(clients, true, name, now);
        clients.last_mut()
    }

    fn client(&mut self, room: &str, id: &str) -> Option<&mut Client> {
        find(self.rooms.get_mut(room)?, id)
    }

    /// Call it when who is in the room has changed, or which version they speak.
    fn settle(&mut self, room: &str, now: Now) {
        if let Some(clients) = self.rooms.get_mut(room) {
            self.role.settle(clients, self.admin, now);
        }
    }

    pub fn has(&mut self, room: &str, id: &str) -> bool {
        self.client(room, id).is_some()
    }

    /// A poll of 3.6: what it is given counts as delivered.
    pub fn poll(&mut self, room: &str, id: &str, name: &str, now: Now) -> Poll {
        let known = self.has(room, id);
        let Some(client) = self.enter(room, id, name, now) else {
            return Poll::Full;
        };
        if client.fast.take().is_some() || !known {
            client.forget_clock();
            client.told = None;
            self.settle(room, now);
        }
        let client = self.client(room, id).expect("just entered");
        // An older poll of the same person is let go: it finds that it is no longer the one that waits.
        client.wake();
        if !client.queue.is_empty() {
            return Poll::Answer(client.take_queue());
        }
        Poll::Hold(client.hold())
    }

    /// The answer of a poll that was held.
    pub fn release(&mut self, room: &str, id: &str, waiter: &Arc<Notify>, now: Now) -> String {
        let Some(client) = self.client(room, id) else {
            return NOTHING.to_owned();
        };
        client.last_seen = now.wall;
        if client.is_held_by(waiter) {
            client.take_queue()
        } else {
            NOTHING.to_owned()
        }
    }

    /// The same for someone who counts messages. An older poll or stream of theirs is let go.
    pub fn claim(&mut self, room: &str, id: &str, name: &str, place: Place, now: Now) -> Claim {
        let mut known = self.client(room, id).and_then(|client| client.fast);
        if let Some(fast) = known {
            let here = place.visit == Some(fast.visit);
            let before = place.visit == fast.before;
            // No sign of life, so it comes before `enter`.
            if (here || before) && place.turn < fast.turn {
                return Claim::Late;
            }
            // Someone who only knows the id gets a visit of their own. In this one, a high turn would keep its owner out.
            known = known.filter(|_| here || !fast.named && before);
        }
        let Some(client) = self.enter(room, id, name, now) else {
            return Claim::Full;
        };
        // Someone we do not know, or who was away for too long. What waits for them stays, and gets new numbers.
        let fast = known.unwrap_or_else(|| Fast {
            version: place.version,
            visit: rand::random(),
            before: place.visit,
            named: false,
            turn: 0,
            seen: 0,
            got: 0,
        });
        if client.knows_clock() {
            // Their last stream has not ended yet, but what waits in it is gone. So the agreement ends first, for everybody.
            client.polling = false;
            self.settle(room, now);
        }
        let client = self.client(room, id).expect("just entered");
        let previous = client.fast.map(|fast| fast.version);
        client.fast = Some(Fast {
            version: place.version,
            turn: place.turn,
            ..fast
        });
        if place.visit == Some(fast.visit) {
            client.confirm(place.seen);
        }
        client.wake();
        let waiter = client.hold();
        if known.is_none() || previous != Some(place.version) || client.knows_clock() {
            if previous.is_some() {
                client.forget_clock();
            }
            client.told = None;
            self.settle(room, now);
        }
        let client = self.client(room, id).expect("just entered");
        let Fast {
            visit, seen, got, ..
        } = client.fast.expect("just set");
        Claim::Yours(Held {
            visit,
            seen,
            got,
            waiter,
        })
    }

    /// The messages after number `last`, and the number of the last one. They stay here until
    /// [`confirm`](Self::confirm). None when the place is no longer this one's.
    pub fn after(
        &mut self,
        room: &str,
        id: &str,
        waiter: &Arc<Notify>,
        last: u32,
    ) -> Option<(Vec<Queued>, u32)> {
        let client = self.client(room, id)?;
        let seen = client.fast?.seen;
        client.is_held_by(waiter).then(|| {
            let known = last.saturating_sub(seen) as usize;
            let messages = client.queue.iter().skip(known).cloned().collect();
            (messages, seen + client.queue.len() as u32)
        })
    }

    /// Whether a place that was claimed is still this one's.
    pub fn holds(&mut self, room: &str, id: &str, waiter: &Arc<Notify>) -> bool {
        self.client(room, id)
            .is_some_and(|client| client.is_held_by(waiter))
    }

    pub fn confirm(&mut self, room: &str, id: &str, waiter: &Arc<Notify>, seen: u32) {
        if let Some(client) = self.client(room, id)
            && client.is_held_by(waiter)
        {
            client.confirm(seen);
        }
    }

    /// Nobody waits in a place that was claimed any more, unless it is someone newer. Until then it is still this
    /// one's.
    pub fn hang_up(&mut self, room: &str, id: &str, waiter: &Arc<Notify>, now: Now) {
        if let Some(client) = self.client(room, id) {
            client.last_seen = now.wall;
            if client.is_held_by(waiter) {
                let clock = client.knows_clock();
                client.polling = false;
                if clock {
                    self.settle(room, now);
                }
            }
        }
    }

    /// Takes a message, whichever way it came. `number` is the visit and the number of whoever counts them; `said` is
    /// on the relay's clock.
    pub fn hear(
        &mut self,
        room: &str,
        id: &str,
        number: Option<(u64, u32)>,
        said: u32,
        msg: Result<Option<Msg>, JsonError>,
        now: Now,
    ) -> Heard {
        let Some(sender) = self.client(room, id) else {
            return Heard::NotHere;
        };
        if let Some((visit, number)) = number {
            let Some(fast) = sender.fast.as_mut().filter(|fast| fast.visit == visit) else {
                return Heard::NotHere;
            };
            sender.last_seen = now.wall;
            fast.named = true;
            if number <= fast.got {
                return Heard::Fine;
            }
            // Also when it is refused below, or it would be sent again for ever.
            fast.got = number;
        }
        sender.last_seen = now.wall;
        let msg = match msg {
            Ok(Some(msg)) => msg,
            Ok(None) => return Heard::BadMsg,
            Err(_) => return Heard::BadJson,
        };
        let ago = clock::since(now.clock, said).min(MAX_AGO);
        match self.send(room, id, msg, now.clock.wrapping_sub(ago), now) {
            Ok(()) => Heard::Fine,
            Err(_) => Heard::Unwritable,
        }
    }

    /// Hands a message to the others, unless a rule drops it: the sender is not told. An error means that it cannot
    /// be written again.
    fn send(
        &mut self,
        room: &str,
        id: &str,
        mut msg: Msg,
        said: u32,
        now: Now,
    ) -> Result<(), JsonError> {
        let Some(clients) = self.rooms.get_mut(room) else {
            return Ok(());
        };
        let is_host = self.role.is_host(id) && self.role.is_about(clients);
        let clock = msg.kind() == Some("rs-clock") || msg.contains("rsClock");
        if clock
            && (!self.role.is_about(clients)
                || !clients
                    .iter()
                    .all(|c| c.knows_clock() && c.told.as_ref().is_some_and(|(_, on)| *on)))
        {
            if msg.kind() == Some("rs-clock") {
                return Ok(());
            }
            msg.remove("rsClock");
        }
        let Some(sender) = find(clients, id) else {
            return Ok(());
        };
        if sender.knows_of_host()
            && let Some(said) = ToRelay::read(&msg)
        {
            self.role.hear(clients, id, said, now);
            self.role.settle(clients, self.admin, now);
            return Ok(());
        }
        let kind = msg.kind().unwrap_or_default();
        let is_home = self.role.is_home(id);
        let only_host = match kind {
            // The list of films is a file at home, whoever the host is.
            "roulette-list" if is_home => false,
            // As in the original, until there is someone who was the host.
            "sync" => self.role.moved || msg.contains("rsClock"),
            "rs-clock" => !matches!(msg.str("what"), Some("ready" | "gap" | "ack")),
            // A film that opens for everybody is playback too.
            "rs-roulette-start" => self.admin,
            _ => HOST_ONLY_TYPES.contains(&kind) || (self.admin && CONTROL_TYPES.contains(&kind)),
        };
        let only_home = matches!(kind, CALL_RELAY | "rs-roulette-list");
        if (only_host && !is_host) || (only_home && !is_home) {
            tracing::debug!(room, name = sender.name, kind, "dropped: only the host may");
            return Ok(());
        }
        if FLOOD_TYPES.contains(&kind) {
            let window = Duration::from_secs(FLOOD_WINDOW_SECS);
            while sender
                .chats
                .front()
                .is_some_and(|t| since(now.wall, *t) > window)
            {
                sender.chats.pop_front();
            }
            if sender.chats.len() >= FLOOD_MAX {
                tracing::debug!(room, name = sender.name, kind, "dropped: too many");
                return Ok(());
            }
            sender.chats.push_back(now.wall);
        }
        // At home it is switched directly, and this only tells the others.
        if kind == "admin" && !is_home {
            self.admin = msg.flag("on");
        }
        msg.set("from", &sender.name);
        let text = json::write_msg(&msg)?.into();
        // Only now: what cannot be passed on changes nothing.
        if !on_call(clients, id, &msg, now) {
            tracing::debug!(room, "dropped: not theirs to say");
            return Ok(());
        }
        let to_host = !is_host && clients.iter().any(|c| self.role.is_host(&c.id));
        let has_use = |c: &Client| match msg.kind() {
            // Only the host has any for what guests say of their clocks.
            Some("rs-clock") if to_host => self.role.is_host(&c.id),
            // The original can't answer, and what matters must not find a queue full of these.
            Some("rs-ping") => c.fast.is_some() && c.queue.len() < MAX_QUEUE / 2,
            Some("rs-pong") => msg.str("to") == Some(&c.name),
            Some(kind) if kind.starts_with("rs-roulette-") => c.fast.is_some(),
            _ => true,
        };
        let to = clients.iter_mut().filter(|c| has_use(c));
        broadcast(to, &Queued { text, said }, Some(id));
        Ok(())
    }

    /// Removes whoever has no poll open and has been silent for longer than `gone`.
    pub fn reap(&mut self, gone: Duration, now: Now) {
        self.rooms.retain(|_, clients| {
            // Everyone goes first, then each departure is told: two at once are both missing from both lists.
            let left: Vec<Client> = clients
                .extract_if(.., |c| !c.polling && since(now.wall, c.last_seen) > gone)
                .collect();
            for client in left {
                tracing::info!(people = clients.len(), "gone");
                if let Some(call) = &client.call {
                    call_is_over(clients, &client.name, call, None, now);
                }
                announce(clients, false, &client.name, now);
            }
            self.role.settle(clients, self.admin, now);
            !clients.is_empty()
        });
    }
}

fn announce(clients: &mut [Client], joined: bool, who: &str, now: Now) {
    let members: Vec<String> = clients.iter().map(|c| c.name.clone()).collect();
    let text = json::write_msg(&room::presence(joined, who, &members))
        .expect("names in a list can always be written")
        .into();
    let said = now.clock;
    broadcast(clients, &Queued { text, said }, None);
}

/// Whether somebody may say this about the call. Each has one `id` there, and nobody else can use it as long as it is
/// theirs.
fn on_call(clients: &mut [Client], id: &str, msg: &Msg, now: Now) -> bool {
    let is_over = match msg.kind() {
        Some(CALL_HERE) => false,
        Some(CALL_GONE) => true,
        _ => return true,
    };
    let Some(call) = msg.str("id") else {
        return false;
    };
    let is_taken = (clients.iter()).any(|c| c.id != id && c.call.as_deref() == Some(call));
    let Some(sender) = find(clients, id) else {
        return false;
    };
    let is_theirs = sender.call.as_deref() == Some(call);
    if is_over {
        sender.call.take_if(|_| is_theirs);
        return is_theirs;
    }
    if !is_theirs && !is_taken {
        let name = sender.name.clone();
        if let Some(old) = sender.call.replace(call.to_owned()) {
            call_is_over(clients, &name, &old, Some(id), now);
        }
    }
    !is_taken
}

/// For somebody who does not say it themselves.
fn call_is_over(clients: &mut [Client], name: &str, call: &str, except: Option<&str>, now: Now) {
    let gone = Msg::typed(CALL_GONE).with("id", call).with("from", name);
    let text = json::write_msg(&gone)
        .expect("text can always be written")
        .into();
    let said = now.clock;
    broadcast(clients, &Queued { text, said }, except);
}

fn broadcast<'a>(
    clients: impl IntoIterator<Item = &'a mut Client>,
    message: &Queued,
    except: Option<&str>,
) {
    for client in clients {
        if Some(client.id.as_str()) == except {
            continue;
        }
        if client.queue.len() < MAX_QUEUE {
            client.queue.push_back(message.clone());
        }
        client.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GONE: Duration = Duration::from_secs(45);

    fn at(millis: u64) -> Now {
        Now {
            wall: SystemTime::UNIX_EPOCH + Duration::from_millis(1_800_000_000_000 + millis),
            clock: millis as u32,
        }
    }

    fn join(rooms: &mut Rooms, ids: &[&str], now: Now) {
        for id in ids {
            assert!(matches!(rooms.poll("ROOM", id, id, now), Poll::Answer(_)));
        }
    }

    /// What waits for someone, or None when a poll would be held.
    fn waiting(rooms: &mut Rooms, id: &str, now: Now) -> Option<String> {
        match rooms.poll("ROOM", id, id, now) {
            Poll::Answer(answer) => Some(answer),
            Poll::Hold(waiter) => {
                rooms.release("ROOM", id, &waiter, now);
                None
            }
            Poll::Full => panic!("full"),
        }
    }

    impl Heard {
        fn is_fine(&self) -> bool {
            matches!(self, Heard::Fine)
        }
    }

    fn say(rooms: &mut Rooms, id: &str, text: &str, now: Now) -> Heard {
        rooms.hear("ROOM", id, None, now.clock, json::parse_msg(text), now)
    }

    fn chat(rooms: &mut Rooms, now: Now) -> bool {
        assert!(say(rooms, "a", r#"{"type":"chat"}"#, now).is_fine());
        waiting(rooms, "b", now).is_some()
    }

    /// Whether someone is in the room. If so, this counts as a sign of life.
    fn alive(rooms: &mut Rooms, id: &str, now: Now) -> bool {
        !matches!(say(rooms, id, "null", now), Heard::NotHere)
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
        assert!(alive(&mut rooms, "b", at(10_000)));
        rooms.reap(GONE, at(45_000));
        assert!(alive(&mut rooms, "a", at(0)));
        rooms.reap(GONE, at(45_001));
        assert!(!alive(&mut rooms, "a", at(45_001)));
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

    fn claim(rooms: &mut Rooms, id: &str, place: Place, now: Now) -> Option<Held> {
        match rooms.claim("ROOM", id, id, place, now) {
            Claim::Yours(held) => Some(held),
            Claim::Late => None,
            Claim::Full => panic!("full"),
        }
    }

    /// The numbers and texts that wait after number `last`.
    fn after(rooms: &mut Rooms, id: &str, held: &Held, last: u32) -> Option<(usize, u32)> {
        let (messages, last) = rooms.after("ROOM", id, &held.waiter, last)?;
        Some((messages.len(), last))
    }

    #[test]
    fn a_clock_agreement_never_follows_a_guest_to_an_older_connection() {
        let now = at(0);
        let mut rooms = Rooms::default();
        rooms.role.home = Some("host".into());
        let stream = Place {
            version: 3,
            ..Place::default()
        };
        claim(&mut rooms, "host", stream, now).unwrap();
        let guest = claim(&mut rooms, "guest", stream, now).unwrap();
        let sync = r#"{"type":"sync","time":1,"rsClock":{"heard":4}}"#;
        let meet = r#"{"type":"rs-clock","what":"meet"}"#;
        let plain = r#"{"type":"sync","time":1,"from":"host"}"#;
        let tell = |rooms: &mut Rooms| {
            assert!(say(rooms, "host", sync, now).is_fine());
            assert!(say(rooms, "host", meet, now).is_fine());
        };
        tell(&mut rooms);
        let texts = |rooms: &mut Rooms| {
            rooms
                .client("ROOM", "guest")
                .unwrap()
                .queue
                .iter()
                .map(|q| q.text.to_string())
                .collect::<Vec<_>>()
        };
        let all = texts(&mut rooms);
        assert!(all.iter().any(|t| t.contains(r#""rsClock":true"#)));
        assert!(all.iter().any(|t| t.contains("heard")));
        assert!(all.last().unwrap().contains("rs-clock"));
        rooms.hang_up("ROOM", "guest", &guest.waiter, now);
        let old = Place {
            visit: Some(guest.visit),
            turn: 1,
            ..Place::default()
        };
        let next = claim(&mut rooms, "guest", old, now).unwrap();
        assert_eq!(next.visit, guest.visit);
        tell(&mut rooms);
        let queued = texts(&mut rooms);
        assert_eq!(queued.iter().filter(|t| *t == plain).count(), 2);
        assert!(
            queued
                .iter()
                .all(|t| !t.contains("rsClock") && !t.contains("rs-clock"))
        );
        claim(
            &mut rooms,
            "guest",
            Place {
                version: 3,
                turn: 2,
                ..old
            },
            now,
        )
        .unwrap();
        tell(&mut rooms);
        let answer = waiting(&mut rooms, "guest", now).unwrap();
        assert!(!answer.contains("rsClock") && !answer.contains("rs-clock"));
        tell(&mut rooms);
        assert_eq!(
            waiting(&mut rooms, "guest", now).unwrap(),
            format!("[{plain}]")
        );
    }

    #[test]
    fn a_new_stream_in_the_place_of_a_live_one_ends_what_was_agreed() {
        let now = at(0);
        let mut rooms = Rooms::default();
        rooms.role.home = Some("host".into());
        let stream = Place {
            version: 3,
            ..Place::default()
        };
        claim(&mut rooms, "host", stream, now).unwrap();
        for id in ["guest", "other"] {
            claim(&mut rooms, id, stream, now).unwrap();
        }
        let told = |rooms: &mut Rooms, id: &str| {
            let queue = &mut rooms.client("ROOM", id).unwrap().queue;
            let texts = queue.drain(..).map(|q| q.text.to_string());
            texts.collect::<Vec<_>>()
        };
        for id in ["host", "guest", "other"] {
            told(&mut rooms, id);
        }
        // Only the host counts who stands where.
        let ready = r#"{"type":"rs-clock","what":"ready"}"#;
        assert!(say(&mut rooms, "guest", ready, now).is_fine());
        assert!(told(&mut rooms, "host")[0].contains("ready"));
        assert_eq!(told(&mut rooms, "other"), [""; 0]);

        // What the host asked of the guest is lost with the old stream.
        let prepare = r#"{"type":"rs-clock","what":"prepare"}"#;
        assert!(say(&mut rooms, "host", prepare, now).is_fine());
        claim(&mut rooms, "guest", stream, now).unwrap();
        let agreed: Vec<_> = (told(&mut rooms, "host").iter())
            .map(|t| t.contains(r#""rsClock":true"#))
            .collect();
        assert_eq!(agreed, [false, true]);
    }

    #[test]
    fn a_stream_stays_like_a_poll_and_is_missed_as_late() {
        let mut rooms = Rooms::default();
        let held = claim(&mut rooms, "a", Place::default(), at(0)).unwrap();
        rooms.reap(GONE, at(500_000));
        rooms.hang_up("ROOM", "a", &held.waiter, at(500_000));
        rooms.reap(GONE, at(545_000));
        assert!(!rooms.rooms.is_empty());
        rooms.reap(GONE, at(545_001));
        assert!(rooms.rooms.is_empty());
    }

    #[test]
    fn a_late_poll_is_no_sign_of_life() {
        let mut rooms = Rooms::default();
        let held = claim(&mut rooms, "a", Place::default(), at(0)).unwrap();
        let place = |turn| Place {
            visit: Some(held.visit),
            turn,
            ..Place::default()
        };
        let newer = claim(&mut rooms, "a", place(5), at(0)).unwrap();
        rooms.hang_up("ROOM", "a", &newer.waiter, at(0));
        assert!(claim(&mut rooms, "a", place(4), at(40_000)).is_none());
        rooms.reap(GONE, at(45_001));
        assert!(rooms.rooms.is_empty());
    }

    #[test]
    fn messages_wait_until_they_are_confirmed() {
        let mut rooms = Rooms::default();
        let first = claim(&mut rooms, "b", Place::default(), at(0)).unwrap();
        join(&mut rooms, &["a"], at(0));
        for _ in 0..3 {
            say(&mut rooms, "a", "{}", at(0));
        }
        assert_eq!(after(&mut rooms, "b", &first, 0), Some((5, 5)));
        assert_eq!(after(&mut rooms, "b", &first, 4), Some((1, 5)));
        rooms.confirm("ROOM", "b", &first.waiter, 3);
        assert_eq!(after(&mut rooms, "b", &first, 5), Some((0, 5)));
        let place = |turn, seen| Place {
            visit: Some(first.visit),
            turn,
            seen,
            ..Place::default()
        };
        let second = claim(&mut rooms, "b", place(5, 4), at(0)).unwrap();
        assert_eq!((second.visit, second.seen), (first.visit, 4));
        assert_eq!(
            after(&mut rooms, "b", &first, 5),
            None,
            "no longer its place"
        );
        rooms.confirm("ROOM", "b", &first.waiter, 5);
        rooms.hang_up("ROOM", "b", &first.waiter, at(0));
        assert_eq!(after(&mut rooms, "b", &second, 4), Some((1, 5)));
        // Slower than what came after it, then the same one once more.
        assert!(claim(&mut rooms, "b", place(4, 4), at(0)).is_none());
        assert_eq!(after(&mut rooms, "b", &second, 4), Some((1, 5)));
        let again = claim(&mut rooms, "b", place(5, 4), at(0)).unwrap();
        // More than there ever was.
        rooms.confirm("ROOM", "b", &again.waiter, u32::MAX);
        assert_eq!(after(&mut rooms, "b", &again, 4), Some((0, 5)));
        assert!(say(&mut rooms, "a", "{}", at(0)).is_fine());
        assert_eq!(after(&mut rooms, "b", &again, 5), Some((1, 6)));
    }

    #[test]
    fn another_visit_starts_counting_again_and_loses_nothing() {
        let mut rooms = Rooms::default();
        join(&mut rooms, &["a", "b"], at(0));
        waiting(&mut rooms, "a", at(0));
        assert!(say(&mut rooms, "b", "{}", at(0)).is_fine());
        // From the relay before this one.
        let place = Place {
            visit: Some(7),
            turn: 90,
            seen: 60,
            ..Place::default()
        };
        let held = claim(&mut rooms, "a", place, at(0)).unwrap();
        assert!(held.visit != 7 && held.seen == 0 && held.got == 0);
        assert_eq!(after(&mut rooms, "a", &held, 0), Some((1, 1)));
        // A poll of 3.6 takes the place too, and what waits. Numbers mean nothing after it.
        assert_eq!(
            waiting(&mut rooms, "a", at(0)).unwrap(),
            r#"[{"from":"b"}]"#
        );
        assert_eq!(after(&mut rooms, "a", &held, 0), None);
        let number = Some((held.visit, 1));
        let heard = rooms.hear("ROOM", "a", number, 0, json::parse_msg("{}"), at(0));
        assert!(matches!(heard, Heard::NotHere));
    }

    #[test]
    fn a_full_queue_leaves_no_hole_in_the_numbers() {
        let mut rooms = Rooms::default();
        let held = claim(&mut rooms, "a", Place::default(), at(0)).unwrap();
        join(&mut rooms, &["b"], at(0));
        for _ in 0..MAX_QUEUE {
            say(&mut rooms, "b", "{}", at(0));
        }
        let all = MAX_QUEUE as u32;
        assert_eq!(after(&mut rooms, "a", &held, 0), Some((MAX_QUEUE, all)));
        rooms.confirm("ROOM", "a", &held.waiter, all);
        say(&mut rooms, "b", "{}", at(0));
        assert_eq!(after(&mut rooms, "a", &held, all), Some((1, all + 1)));
    }

    /// The others only see the name, and two people may have the same.
    #[test]
    fn a_ping_goes_to_whoever_can_answer_and_the_answer_to_whoever_asked() {
        let mut rooms = Rooms::default();
        for id in ["a", "b", "c"] {
            claim(&mut rooms, id, Place::default(), at(0)).unwrap();
        }
        join(&mut rooms, &["old"], at(0));
        let mut heard = |by: &str, text: &str| {
            let queued = |rooms: &mut Rooms| {
                ["a", "b", "c", "old"].map(|id| rooms.client("ROOM", id).unwrap().queue.len())
            };
            let before = queued(&mut rooms);
            assert!(say(&mut rooms, by, text, at(0)).is_fine());
            let after = queued(&mut rooms);
            std::array::from_fn(|i| after[i] - before[i])
        };
        assert_eq!(heard("a", r#"{"type":"rs-ping"}"#), [0, 1, 1, 0]);
        assert_eq!(heard("b", r#"{"type":"rs-pong","to":"a"}"#), [1, 0, 0, 0]);
        for _ in 0..MAX_QUEUE {
            heard("a", r#"{"type":"rs-ping"}"#);
        }
        // Somebody who is away still hears what matters.
        assert_eq!(heard("a", r#"{"type":"play"}"#), [0, 1, 1, 1]);
    }

    /// "home" has the relay and is the host, "ours" has our program, "old" the original.
    #[test]
    fn the_roulette_together_is_between_our_programs() {
        let mut rooms = Rooms::default();
        rooms.role.home = Some("home".into());
        for id in ["home", "ours"] {
            claim(&mut rooms, id, Place::default(), at(0)).unwrap();
        }
        join(&mut rooms, &["old"], at(0));
        let mut now = 0;
        let mut heard = |rooms: &mut Rooms, by: &str, kind: &str| {
            now += 60_000;
            let queued = |rooms: &mut Rooms| {
                ["home", "ours", "old"].map(|id| rooms.client("ROOM", id).unwrap().queue.len())
            };
            let before = queued(rooms);
            assert!(say(rooms, by, &format!(r#"{{"type":"{kind}"}}"#), at(now)).is_fine());
            let after = queued(rooms);
            std::array::from_fn(|i| after[i] - before[i])
        };
        let everyone = [
            "rs-roulette-here",
            "rs-roulette-start",
            "rs-roulette-list-add",
        ];
        for kind in everyone {
            assert_eq!(heard(&mut rooms, "ours", kind), [1, 0, 0], "{kind}");
            assert_eq!(heard(&mut rooms, "home", kind), [0, 1, 0], "{kind}");
        }
        for kind in ["rs-roulette-spin", "rs-roulette-open", "rs-roulette-list"] {
            assert_eq!(heard(&mut rooms, "ours", kind), [0, 0, 0], "{kind}");
            assert_eq!(heard(&mut rooms, "home", kind), [0, 1, 0], "{kind}");
        }
        // The list still works while the host controls, but nobody else starts.
        rooms.admin = true;
        assert_eq!(heard(&mut rooms, "ours", "rs-roulette-start"), [0, 0, 0]);
        assert_eq!(heard(&mut rooms, "home", "rs-roulette-start"), [0, 1, 0]);
        assert_eq!(heard(&mut rooms, "ours", "rs-roulette-list-add"), [1, 0, 0]);
    }

    #[test]
    fn nobody_speaks_for_somebody_else_in_the_call() {
        let mut rooms = Rooms::default();
        join(&mut rooms, &["c"], at(0));
        for id in ["a", "b"] {
            rooms.poll("ROOM", id, "Ana", at(0));
        }
        waiting(&mut rooms, "c", at(0));
        let from = |line: &str| line.replace('}', r#","from":"Ana"}"#);
        let here = |call: u8| format!(r#"{{"type":"rs-call-here","id":"{call}"}}"#);
        let gone = |call: u8| format!(r#"{{"type":"rs-call-gone","id":"{call}"}}"#);
        let mut heard = |said: &[(&str, String)]| {
            for (id, line) in said {
                assert!(say(&mut rooms, id, line, at(40_000)).is_fine());
            }
            waiting(&mut rooms, "c", at(40_000)).unwrap_or_default()
        };
        let said = [
            ("a", here(1)),
            ("b", here(1)),
            ("b", gone(1)),
            ("b", r#"{"type":"rs-call-here"}"#.to_owned()),
            ("b", here(2)),
        ];
        let both = [from(&here(1)), from(&here(2))].join(",");
        assert_eq!(heard(&said), format!("[{both}]"));
        // The program was started again.
        let other = [from(&gone(1)), from(&here(3))].join(",");
        assert_eq!(heard(&[("a", here(3))]), format!("[{other}]"));
        assert_eq!(
            heard(&[("a", gone(3)), ("a", gone(3))]),
            format!("[{}]", from(&gone(3)))
        );
        // Without a goodbye.
        assert!(alive(&mut rooms, "a", at(80_000)) && alive(&mut rooms, "c", at(80_000)));
        rooms.reap(GONE, at(90_000));
        let left = r#"{"type":"presence","event":"leave","who":"Ana","members":["c","Ana"]}"#;
        assert_eq!(
            waiting(&mut rooms, "c", at(90_000)).unwrap(),
            format!("[{},{left}]", from(&gone(2)))
        );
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
        assert!(alive(&mut rooms, "a", at(0)));
    }
}
