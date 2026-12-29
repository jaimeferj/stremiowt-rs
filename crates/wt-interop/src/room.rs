//! One scenario's room: its people, the servers around it, and what happened.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::time::sleep;

use crate::http::exchange;
use crate::log::{Book, Outcome};
use crate::mocks::Mocks;
use crate::person::{Person, Place, Side, Tools, Who};
use crate::raw::RawStream;

/// A .NET program starting while others do the same, and then its way into the room.
pub const PATIENCE: Duration = Duration::from_secs(40);

pub struct Room {
    pub place: Place,
    pub mocks: Mocks,
    /// Whose program each person runs, host first. The last one stands for everyone after.
    mix: Vec<Side>,
    people: Mutex<Vec<Arc<Person>>>,
}

impl Room {
    pub async fn new(tools: &Tools, scenario: &str, mix: &[Side]) -> Outcome<Arc<Self>> {
        let mut book = Book::new();
        book.clock = mix.iter().all(|side| *side == Side::Rs);
        let book = Arc::new(book);
        let mocks = Mocks::start(&book).await?;
        let place = Place {
            book,
            room: "WTTEST".to_owned(),
            dir: tools.dir.join(scenario),
            mocks: mocks.port,
            tools: tools.clone(),
        };
        Ok(Arc::new(Self {
            place,
            mocks,
            mix: mix.to_vec(),
            people: Mutex::default(),
        }))
    }

    /// Says what happens next. Expectations only look at what comes after it.
    pub fn step(&self, what: &str) {
        self.place.book.step(what);
    }

    /// Everyone comes in, the host first, and the room settles.
    pub async fn gather<const N: usize>(
        &self,
        who: [impl Into<Who>; N],
    ) -> Outcome<[Arc<Person>; N]> {
        let mut all = Vec::new();
        for who in who {
            all.push(self.enter(who).await?);
        }
        all.try_into().map_err(|_| unreachable!())
    }

    /// One more person comes in. Returns once everyone has settled.
    pub async fn enter(&self, who: impl Into<Who>) -> Outcome<Arc<Person>> {
        let person = self.prepare(who).await?;
        self.join(&person).await?;
        Ok(person)
    }

    /// Someone who was ready comes in, and everyone's page knows.
    pub async fn join(&self, person: &Person) -> Outcome {
        person.join(&self.place);
        for someone in self.people().iter().filter(|p| p.is_inside()) {
            // The first `status` of all says that nobody is there yet.
            while !someone
                .page
                .heard()
                .gets_within(PATIENCE, r#"{"type":"status","room":*,"connected":true,…"#)
                .await?
                .arr("members")
                .is_some_and(|all| all.iter().any(|m| m.as_str() == Some(&person.name)))
            {
            }
        }
        // Whoever arrives says which Stremio they use, and asks for the state 300 ms after.
        sleep(Duration::from_millis(900)).await;
        self.step(&format!("{} is in", person.name));
        Ok(())
    }

    /// Someone with their program open, who has not entered the room.
    pub async fn prepare(&self, who: impl Into<Who>) -> Outcome<Arc<Person>> {
        let who = who.into();
        let people = self.people();
        let side = self.mix.get(people.len()).or(self.mix.last()).copied();
        self.step(&format!("{} comes", who.name));
        let host = people.first().map(|host| (host.side, host.relay));
        let person = Person::start(&self.place, who, side.unwrap_or(Side::Cs), host).await?;
        self.people.lock().unwrap().push(person.clone());
        Ok(person)
    }

    pub fn people(&self) -> Vec<Arc<Person>> {
        self.people.lock().unwrap().clone()
    }

    /// Time for something to happen that should not.
    pub async fn wait(&self, ms: u64) {
        sleep(Duration::from_millis(ms)).await;
    }

    /// Sends the relay a request, byte by byte, and gives back its whole answer.
    pub async fn raw(&self, request: &str) -> Outcome<String> {
        self.exchange(request, false).await
    }

    /// The same, then says that nothing else will come.
    pub async fn raw_and_no_more(&self, request: &str) -> Outcome<String> {
        self.exchange(request, true).await
    }

    async fn exchange(&self, request: &str, whole: bool) -> Outcome<String> {
        let relay = self.people().first().map_or(0, |host| host.relay);
        self.place.book.write(&format!("raw -> {request:?}"));
        let answer = exchange(relay, request.as_bytes(), whole).await;
        self.place.book.write(&format!("raw <- {answer:?}"));
        answer.map_err(|e| e.to_string())
    }

    pub async fn raw_poll(&self, id: &str, name: &str) -> Outcome<String> {
        let room = &self.place.room;
        self.raw(&format!(
            "GET /r/{room}/poll?id={id}&name={name}&v=3.6 HTTP/1.1\r\nHost: x\r\n\r\n"
        ))
        .await
    }

    pub async fn raw_send(&self, id: &str, body: &str) -> Outcome<String> {
        let room = &self.place.room;
        self.raw(&format!(
            "POST /r/{room}/send?id={id} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ))
        .await
    }

    /// Someone who speaks the fast protocol by their own means, new in the room.
    pub async fn raw_stream(&self, id: &str, name: &str) -> Outcome<RawStream> {
        let relay = self.people().first().map_or(0, |host| host.relay);
        self.place.book.write(&format!("raw stream of {name}"));
        let stream = RawStream::open(relay, &self.place.room, id, name).await;
        stream.map_err(|e| format!("{name}'s stream: {e}"))
    }

    /// Everyone goes, whatever happened.
    pub async fn empty(&self) {
        for person in self.people() {
            person.leave().await;
        }
    }

    /// What must not happen in any scenario.
    pub fn check(&self) -> Outcome {
        let mut faults = Vec::new();
        for person in self.people() {
            faults.extend(person.faults());
        }
        // The original author's counters.
        for path in ["ping*", "report*", "stats*"] {
            let pattern = format!(r#"{{"method":*,"path":"/worker/{path}",…"#);
            faults.extend(self.mocks.asked().ever(&pattern));
            let pattern = format!(r#"{{"method":*,"path":"/worker/{path}"}}"#);
            faults.extend(self.mocks.asked().ever(&pattern));
        }
        if faults.is_empty() {
            Ok(())
        } else {
            Err(faults.join("\n    "))
        }
    }
}
