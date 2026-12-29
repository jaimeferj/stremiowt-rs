//! Who the host is. `docs/FAST.md`, section 8.

use std::time::{Duration, SystemTime};

use wt_fast::host::{HostIs, Kept, ToRelay};
use wt_protocol::{MAX_QUEUE, json};

use crate::rooms::{Client, Now, Queued, since};

/// How long a question waits for its answer.
const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(crate) struct Role {
    /// Whoever is on this computer. Until this is set nobody is the host.
    pub home: Option<String>,
    /// Whoever else has the role.
    away: Option<String>,
    asked: Option<Asked>,
    /// From the last host, until the new one is told.
    kept: Option<Kept>,
    /// It has not been at home all the time.
    pub moved: bool,
}

struct Asked {
    /// Not the name: someone else may take that.
    id: String,
    yes: bool,
    at: SystemTime,
}

impl Role {
    pub fn is_host(&self, id: &str) -> bool {
        self.away.as_deref().or(self.home.as_deref()) == Some(id)
    }

    pub fn is_home(&self, id: &str) -> bool {
        self.home.as_deref() == Some(id)
    }

    pub fn is_away(&self) -> bool {
        self.away.is_some()
    }

    /// The role is about the room where home is. In another one an id proves nothing: whoever made it up can go there
    /// with it, too.
    pub fn is_about(&self, clients: &[Client]) -> bool {
        clients.iter().any(|client| self.is_home(&client.id))
    }

    fn go_to(&mut self, id: Option<String>, kept: Option<Kept>) {
        self.away = id.filter(|id| !self.is_home(id));
        self.asked = None;
        self.kept = kept;
        self.moved = true;
    }

    /// Someone in the room, or None when the role cannot go to them.
    fn can_ask<'a>(
        &self,
        clients: &'a [Client],
        is: impl Fn(&Client) -> bool,
    ) -> Option<&'a Client> {
        let client = clients.iter().find(|client| is(client))?;
        let namesakes = clients.iter().filter(|c| c.name == client.name).count();
        (client.knows_of_host() && !self.is_host(&client.id) && namesakes == 1).then_some(client)
    }

    /// What someone who [knows of it](Client::knows_of_host) says. Call [`settle`](Self::settle) afterwards.
    pub fn hear(&mut self, clients: &mut [Client], id: &str, said: ToRelay, now: Now) {
        if !self.is_about(clients) {
            return;
        }
        match said {
            ToRelay::Answer(yes) => {
                if let Some(asked) = self.asked.as_mut().filter(|asked| asked.id == id) {
                    asked.yes = yes;
                    if !yes {
                        self.asked = None;
                    }
                }
            }
            _ if !self.is_host(id) => {}
            ToRelay::Ask(to) => {
                let to = to.and_then(|name| self.can_ask(clients, |c| c.name == name));
                let before = self.asked.take();
                self.asked = to.map(|client| Asked {
                    id: client.id.clone(),
                    yes: before.is_some_and(|asked| asked.yes && asked.id == client.id),
                    at: now.wall,
                });
            }
            ToRelay::Pass { to, kept } => {
                // The host does nothing until they hear what came of it, so they hear it also when nothing did.
                if let Some(host) = clients.iter_mut().find(|c| c.id == id) {
                    host.told = None;
                }
                match to {
                    Some(name) => {
                        let ready = self.asked.as_ref().filter(|asked| asked.yes);
                        let to = ready.and_then(|to| self.can_ask(clients, |c| c.id == to.id));
                        if let Some(client) = to.filter(|client| client.name == name) {
                            self.go_to(Some(client.id.clone()), Some(kept));
                        }
                    }
                    None if self.is_away() => self.go_to(None, Some(kept)),
                    None => {}
                }
            }
        }
    }

    /// Takes in what changed in a room, and tells everyone for whom something did.
    pub fn settle(&mut self, clients: &mut [Client], admin: bool, now: Now) {
        if !self.is_about(clients) {
            return;
        }
        let away = clients.iter().find(|c| Some(&c.id) == self.away.as_ref());
        if self.is_away() && !away.is_some_and(Client::knows_of_host) {
            self.go_to(None, None);
        }
        if let Some(asked) = &self.asked {
            let late = !asked.yes && since(now.wall, asked.at) > PATIENCE;
            if late || self.can_ask(clients, |c| c.id == asked.id).is_none() {
                self.asked = None;
            }
        }
        let Some(host) = clients.iter().find(|c| self.is_host(&c.id)) else {
            return;
        };
        let who = host.name.clone();
        let can: Vec<String> = clients
            .iter()
            .filter_map(|client| self.can_ask(clients, |c| c.id == client.id))
            .map(|client| client.name.clone())
            .collect();
        let asked = self.asked.as_ref().and_then(|asked| {
            let client = clients.iter().find(|c| c.id == asked.id)?;
            Some((client.id.clone(), client.name.clone(), asked.yes))
        });

        // The guest's name identifies whose action the host has applied.
        let together = clients.len() > 1
            && clients.iter().all(Client::knows_clock)
            && can.len() + 1 == clients.len();
        for client in clients.iter_mut().filter(|c| c.knows_of_host()) {
            let you = self.is_host(&client.id);
            let asks = asked.as_ref().is_some_and(|(id, ..)| *id == client.id);
            let mut is = HostIs {
                who: who.clone(),
                you,
                asks,
                ..HostIs::default()
            };
            if you {
                is.can.clone_from(&can);
                is.asked = asked.as_ref().map(|(_, name, _)| name.clone());
            }
            if you || asks {
                is.yes = asked.as_ref().is_some_and(|(.., yes)| *yes);
            }
            // The limit is against people who say too much. Whoever misses this would act on what was before, so there is
            // room for it.
            if client
                .told
                .as_ref()
                .is_some_and(|(last, clock)| last == &is && *clock == together)
                || client.queue.len() >= 2 * MAX_QUEUE
            {
                continue;
            }
            client.told = Some((is.clone(), together));
            // Not a reason to tell them, but as it is now.
            is.admin = admin;
            if you {
                is.kept = self.kept.take();
            }
            let mut msg = is.into_msg();
            if together {
                msg.set("rsClock", true);
            }
            let text = json::write_msg(&msg).expect("strings can always be written");
            client.queue.push_back(Queued {
                text: text.into(),
                said: now.clock,
            });
            client.wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use tokio::sync::Notify;
    use wt_fast::notes::Place;

    use super::*;
    use crate::rooms::{Claim, Heard, Poll, Rooms};

    const GONE: Duration = Duration::from_secs(45);

    /// People by their id. Their name is what comes before a `-` in it.
    #[derive(Default)]
    struct Room {
        rooms: Rooms,
        millis: u64,
        /// Where someone waits, and the last message they took.
        places: HashMap<&'static str, (Arc<Notify>, u32)>,
    }

    impl Room {
        /// `home` is the host.
        fn of(people: &[&'static str]) -> Self {
            let mut room = Self::default();
            room.rooms.role.home = Some("home".into());
            for id in people {
                room.come(id, 2);
            }
            for id in people {
                room.hears(id);
            }
            room
        }

        fn now(&self) -> Now {
            Now {
                wall: SystemTime::UNIX_EPOCH
                    + Duration::from_millis(1_800_000_000_000 + self.millis),
                clock: self.millis as u32,
            }
        }

        fn come(&mut self, id: &'static str, version: u32) {
            let place = Place {
                version,
                turn: 1,
                ..Place::default()
            };
            let name = id.split('-').next().unwrap();
            let now = self.now();
            let Claim::Yours(held) = self.rooms.claim("ROOM", id, name, place, now) else {
                panic!("no place");
            };
            self.places.insert(id, (held.waiter, held.seen));
        }

        /// The answer of a poll of 3.6.
        fn polls(&mut self, id: &str) -> String {
            let now = self.now();
            match self.rooms.poll("ROOM", id, id, now) {
                Poll::Answer(answer) => answer,
                Poll::Hold(waiter) => self.rooms.release("ROOM", id, &waiter, now),
                Poll::Full => panic!("full"),
            }
        }

        fn says(&mut self, id: &str, text: &str) {
            let now = self.now();
            let msg = json::parse_msg(text);
            let heard = self.rooms.hear("ROOM", id, None, now.clock, msg, now);
            assert!(matches!(heard, Heard::Fine));
        }

        /// What is new for them, without what is in every one: who is there, and `from`.
        fn hears(&mut self, id: &str) -> Vec<String> {
            let (waiter, last) = self.places.get_mut(id).unwrap();
            let (messages, new) = self.rooms.after("ROOM", id, waiter, *last).unwrap();
            *last = new;
            let texts = messages.iter().map(|message| &*message.text);
            let texts = texts.filter(|text| !text.contains("presence"));
            texts.map(str::to_owned).collect()
        }

        fn is_silent(&mut self, id: &str) -> bool {
            self.hears(id).is_empty()
        }

        /// Whoever it is stops waiting, and is missed.
        fn lose(&mut self, id: &str) {
            let (waiter, _) = self.places.remove(id).unwrap();
            let now = self.now();
            self.rooms.hang_up("ROOM", id, &waiter, now);
            self.millis += 45_001;
            self.look();
        }

        fn look(&mut self) {
            let now = self.now();
            self.rooms.reap(GONE, now);
        }

        fn passes_to_bea(&mut self) {
            self.says("home", r#"{"type":"host-ask","to":"bea"}"#);
            self.says("bea", r#"{"type":"host-answer","yes":true}"#);
            self.says("home", r#"{"type":"host-pass","to":"bea"}"#);
            for id in self.places.keys().copied().collect::<Vec<_>>() {
                self.hears(id);
            }
        }

        fn host(&self) -> &'static str {
            let mut hosts = self.places.keys().filter(|id| self.rooms.role.is_host(id));
            let host = hosts.next().expect("a host");
            assert_eq!(hosts.next(), None, "never two");
            host
        }
    }

    fn is(who: &str, rest: &str) -> String {
        format!(r#"{{"type":"host-is","who":"{who}",{rest}}}"#)
    }

    #[test]
    fn everyone_who_speaks_of_it_knows_who_the_host_is() {
        let mut room = Room::default();
        room.rooms.role.home = Some("home".into());
        room.come("bea", 2);
        assert!(room.is_silent("bea"), "nobody is, yet");
        room.come("home", 2);
        let mine = |can| {
            is(
                "home",
                &format!(r#""you":true,"admin":false,"can":[{can}],"asked":null"#),
            )
        };
        let theirs = is("home", r#""you":false,"admin":false"#);
        assert_eq!(room.hears("home"), [mine(r#""bea""#)]);
        assert_eq!(room.hears("bea"), std::slice::from_ref(&theirs));
        room.come("cleo", 2);
        assert_eq!(room.hears("home"), [mine(r#""bea","cleo""#)]);
        assert!(room.is_silent("bea"), "nothing is new for them");
        assert_eq!(room.hears("cleo"), [theirs]);
        // Neither can be asked: they do not know of it.
        room.come("one", 1);
        assert!(room.is_silent("one"));
        assert!(!room.polls("old").contains("host-is"));
        assert!(room.is_silent("home"));
        // Whom would it be?
        room.come("bea-2", 2);
        assert_eq!(room.hears("home"), [mine(r#""cleo""#)]);
    }

    #[test]
    fn it_goes_to_someone_and_on_and_back() {
        let mut room = Room::of(&["home", "bea", "cleo"]);
        room.says("home", r#"{"type":"host-ask","to":"bea"}"#);
        let can = |yes| {
            format!(r#""you":true,"admin":false,"can":["bea","cleo"],"asked":"bea","yes":{yes}"#)
        };
        let asks = |yes| format!(r#""you":false,"admin":false,"asks":true,"yes":{yes}"#);
        assert_eq!(room.hears("home"), [is("home", &can(false))]);
        assert_eq!(room.hears("bea"), [is("home", &asks(false))]);
        assert!(room.is_silent("cleo"), "it is between those two");
        room.says("bea", r#"{"type":"host-answer","yes":true}"#);
        assert_eq!(room.hears("home"), [is("home", &can(true))]);
        assert_eq!(room.hears("bea"), [is("home", &asks(true))]);
        assert_eq!(room.host(), "home", "a yes alone changes nothing");

        room.says("home", r#"{"type":"wait","names":[]}"#);
        room.says(
            "home",
            r#"{"type":"host-pass","to":"bea","kept":{"notWaited":["cleo"],"refused":["tt1"],"hat":1}}"#,
        );
        room.says("home", r#"{"type":"go"}"#);
        room.says("bea", r#"{"type":"go"}"#);
        let bea = |you| format!(r#""you":{you},"admin":false"#);
        let (wait, go) = (
            r#"{"type":"wait","names":[],"from":"home"}"#,
            r#"{"type":"go","from":"bea"}"#,
        );
        let mine = r#","can":["home","cleo"],"asked":null,"kept":{"notWaited":["cleo"],"refused":["tt1"]}"#;
        assert_eq!(
            room.hears("bea"),
            [wait.into(), is("bea", &(bea(true) + mine))]
        );
        assert_eq!(
            room.hears("cleo"),
            [wait.into(), is("bea", &bea(false)), go.into()]
        );
        assert_eq!(room.hears("home"), [is("bea", &bea(false)), go.into()]);

        // On to the next one, and from there to where it began.
        room.says("bea", r#"{"type":"host-ask","to":"cleo"}"#);
        room.says("cleo", r#"{"type":"host-answer","yes":true}"#);
        room.says("bea", r#"{"type":"host-pass","to":"cleo"}"#);
        assert_eq!(room.host(), "cleo");
        room.says("cleo", r#"{"type":"host-ask","to":"home"}"#);
        room.says("home", r#"{"type":"host-answer","yes":true}"#);
        room.says("cleo", r#"{"type":"host-pass","to":"home"}"#);
        assert_eq!(room.host(), "home");
        assert!(!room.rooms.role.is_away());
    }

    #[test]
    fn what_only_the_host_may_do_goes_with_it() {
        let mut room = Room::of(&["home", "bea", "cleo"]);
        let kinds = |room: &mut Room| -> Vec<String> {
            let heard = room.hears("cleo");
            heard
                .iter()
                .map(|text| text.split('"').nth(3).unwrap().to_owned())
                .collect()
        };
        // As in the original, until there is a last host whose words could come late.
        room.says("bea", r#"{"type":"sync"}"#);
        assert_eq!(kinds(&mut room), ["sync"]);
        room.passes_to_bea();
        for kind in [
            "sync",
            "go",
            "admin",
            "roulette-spin",
            "roulette-list",
            "pause",
        ] {
            room.says("home", &format!(r#"{{"type":"{kind}"}}"#));
        }
        assert_eq!(kinds(&mut room), ["roulette-list", "pause"]);
        room.says("bea", r#"{"type":"admin","on":true}"#);
        for id in ["home", "bea"] {
            for kind in ["sync", "pause", "roulette-list-clear"] {
                room.says(id, &format!(r#"{{"type":"{kind}"}}"#));
            }
        }
        let bea = ["admin", "sync", "pause", "roulette-list-clear"];
        assert_eq!(kinds(&mut room), bea);
        // And it is as they left it when they are gone.
        room.hears("home");
        room.lose("bea");
        assert!(room.hears("home")[0].contains(r#""you":true,"admin":true"#));
        room.says("cleo", r#"{"type":"sync"}"#);
        room.says("cleo", r#"{"type":"pause"}"#);
        assert!(room.is_silent("home"));
    }

    /// The relay for calls is at home and stays there.
    #[test]
    fn a_call_does_not_notice() {
        let mut room = Room::of(&["home", "bea", "cleo"]);
        let relay = r#"{"type":"rs-call-relay"}"#;
        for passes in [false, true] {
            if passes {
                room.passes_to_bea();
            }
            for id in ["bea", "home"] {
                room.says(id, relay);
            }
            let from_home = r#"{"type":"rs-call-relay","from":"home"}"#;
            assert_eq!(room.hears("cleo"), [from_home]);
            assert!(room.is_silent("home"));
        }
    }

    #[test]
    fn nobody_takes_it() {
        let mut room = Room::of(&["home", "bea", "cleo"]);
        let yes = r#"{"type":"host-answer","yes":true}"#;
        let tries = [
            r#"{"type":"host-ask","to":"cleo"}"#,
            r#"{"type":"host-pass","to":"cleo"}"#,
            r#"{"type":"host-pass","to":"bea"}"#,
            r#"{"type":"host-pass","to":null}"#,
            r#"{"type":"host-is","who":"cleo","you":true}"#,
            yes,
        ];
        for text in tries {
            room.says("cleo", text);
        }
        room.says("home", r#"{"type":"host-ask","to":"bea"}"#);
        for text in tries {
            room.says("cleo", text);
        }
        // Nor can the host give it to someone who does not want it, or who is asked no longer.
        room.says("home", r#"{"type":"host-pass","to":"bea"}"#);
        room.says("home", r#"{"type":"host-pass","to":"cleo"}"#);
        room.says("bea", yes);
        room.says("home", r#"{"type":"host-pass","to":"cleo"}"#);
        room.says("home", r#"{"type":"host-ask","to":"cleo"}"#);
        room.says("bea", yes);
        room.says("home", r#"{"type":"host-pass","to":"bea"}"#);
        assert_eq!(room.host(), "home");
        assert!(!room.rooms.role.moved);
        for id in ["home", "bea"] {
            let heard = room.hears(id);
            // The one they made up says who it is from, and so is none.
            let made_up = heard.iter().filter(|text| text.contains("from"));
            assert_eq!(made_up.count(), 2, "{heard:?}");
        }
    }

    #[test]
    fn a_question_does_not_wait_for_ever() {
        let ends = [
            r#"{"type":"host-ask"}"#,
            r#"{"type":"host-ask","to":"nobody"}"#,
            r#"{"type":"host-ask","to":"home"}"#,
        ];
        let mut room = Room::of(&["home", "bea", "cleo"]);
        let asked = |room: &mut Room| {
            room.hears("home")
                .last()
                .map(|text| text.contains(r#""asked":"bea""#))
        };
        let ask = |room: &mut Room| {
            room.says("home", r#"{"type":"host-ask","to":"bea"}"#);
            assert_eq!(asked(room), Some(true));
        };
        for end in ends {
            ask(&mut room);
            room.says("home", end);
            assert_eq!(asked(&mut room), Some(false));
        }
        // No, and then no after all.
        for answers in [&["false"][..], &["true", "false"]] {
            ask(&mut room);
            for yes in answers {
                room.says("bea", &format!(r#"{{"type":"host-answer","yes":{yes}}}"#));
            }
            assert_eq!(asked(&mut room), Some(false));
        }
        ask(&mut room);
        room.millis += 60_000;
        room.look();
        assert_eq!(asked(&mut room), None);
        room.millis += 1;
        room.look();
        assert_eq!(asked(&mut room), Some(false));
        // A yes does not get old, but someone else with that name ends it.
        ask(&mut room);
        room.says("bea", r#"{"type":"host-answer","yes":true}"#);
        room.millis += 600_000;
        room.look();
        assert_eq!(asked(&mut room), Some(true));
        room.come("bea-2", 2);
        assert_eq!(asked(&mut room), Some(false));
        room.says("home", r#"{"type":"host-pass","to":"bea"}"#);
        assert_eq!(room.host(), "home");
        room.lose("bea-2");
        ask(&mut room);
        room.lose("bea");
        assert_eq!(asked(&mut room), Some(false));
    }

    #[test]
    fn a_host_who_is_lost_gives_it_back() {
        let mut room = Room::of(&["home", "bea", "cleo"]);
        room.passes_to_bea();
        room.lose("bea");
        assert_eq!(room.host(), "home");
        let back = |can| {
            is(
                "home",
                &format!(r#""you":true,"admin":false,"can":[{can}],"asked":null"#),
            )
        };
        assert_eq!(room.hears("home"), [back(r#""cleo""#)]);
        room.come("bea", 2);
        assert!(room.hears("bea")[0].contains(r#""you":false"#));
        room.hears("home");

        // Someone who asks like the original does not know of it.
        room.passes_to_bea();
        room.places.remove("bea");
        room.polls("bea");
        assert_eq!(room.hears("home"), [back(r#""cleo""#)]);

        // They leave, and say what the others may not know.
        room.come("bea", 2);
        room.passes_to_bea();
        room.says(
            "bea",
            r#"{"type":"host-pass","to":null,"kept":{"refused":["tt1"]}}"#,
        );
        let kept = r#"],"asked":null,"kept":{"notWaited":[],"refused":["tt1"]}}"#;
        assert!(room.hears("home")[0].ends_with(kept));
        assert_eq!(room.host(), "home");
    }

    #[test]
    fn whoever_passes_it_hears_what_came_of_it() {
        let mut room = Room::of(&["home", "bea"]);
        for to in ["\"bea\"", "\"nobody\"", "null", "7"] {
            room.says("home", &format!(r#"{{"type":"host-pass","to":{to}}}"#));
            assert_eq!(room.hears("home").len(), 1);
            assert!(room.is_silent("bea"));
        }
    }

    #[test]
    fn there_is_room_for_it_where_there_is_none_for_more_talk() {
        let mut room = Room::of(&["home", "bea"]);
        room.says("home", r#"{"type":"host-ask","to":"bea"}"#);
        room.says("bea", r#"{"type":"host-answer","yes":true}"#);
        room.hears("bea");
        room.rooms
            .confirm("ROOM", "bea", &room.places["bea"].0, u32::MAX);
        for _ in 0..300 {
            room.says("home", "{}");
        }
        room.says("home", r#"{"type":"host-pass","to":"bea"}"#);
        room.says("home", "{}");
        let heard = room.hears("bea");
        assert_eq!(heard.len(), MAX_QUEUE + 1);
        assert!(heard.last().unwrap().contains(r#""you":true"#));
        // They may not wait there without end either.
        for _ in 0..300 {
            room.says("bea", r#"{"type":"host-ask","to":"home"}"#);
            room.says("bea", r#"{"type":"host-ask"}"#);
        }
        let mut heard = room.hears("home");
        assert!(heard.len() < 2 * MAX_QUEUE);
        room.rooms
            .confirm("ROOM", "home", &room.places["home"].0, u32::MAX);
        // Bea took the last question back. Home knows, if only once there is room again.
        room.look();
        heard.extend(room.hears("home"));
        assert!(!heard.last().unwrap().contains("asks"));
        room.says("bea", r#"{"type":"host-ask","to":"home"}"#);
        assert!(
            room.hears("home")
                .last()
                .unwrap()
                .contains(r#""asks":true"#)
        );
    }

    #[test]
    fn from_someone_who_does_not_know_of_it_it_is_any_message() {
        let mut room = Room::of(&["home", "bea"]);
        room.come("one", 1);
        room.polls("old");
        room.hears("home");
        for id in ["one", "old"] {
            room.says(id, r#"{"type":"host-ask","to":"bea"}"#);
            let same = format!(r#"{{"type":"host-ask","to":"bea","from":"{id}"}}"#);
            assert_eq!(room.hears("home"), [same]);
        }
    }

    #[test]
    fn another_room_has_no_say() {
        let mut room = Room::of(&["home", "bea"]);
        room.passes_to_bea();
        let (now, place) = (room.now(), Place::default());
        for id in ["bea", "eve"] {
            room.rooms.claim("OTHER", id, id, place, now);
        }
        let mut hear = |id: &str, text: &str| {
            let msg = json::parse_msg(text);
            room.rooms.hear("OTHER", id, None, 0, msg, now);
        };
        hear("bea", r#"{"type":"host-ask","to":"eve"}"#);
        hear("eve", r#"{"type":"host-answer","yes":true}"#);
        hear("bea", r#"{"type":"host-pass","to":"eve"}"#);
        hear("bea", r#"{"type":"admin","on":true}"#);
        room.look();
        assert_eq!(room.host(), "bea");
        assert!(!room.rooms.admin);
    }
}
