//! People in a room: real sessions and a real relay, with made-up Stremios.

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::mpsc;
use tokio::time::Instant;
use wt_i18n::Texts;
use wt_interop::script::{Script, Shell, message_in};
use wt_ports::{BoxStream, Page, PageError, PageEvent, RelayControl, RoomPort, RoulettePort};
use wt_protocol::{Msg, Value, json};
use wt_relay::{Relay, RelayConfig, Timings};
use wt_session::{Session, SessionConfig};

use crate::clock::{TICK, World, unix_ms};
use crate::wire::Link;

/// One way between a guest and the host. Good home connections in one country have less, a tunnel often more.
pub const DELAY: Duration = Duration::from_millis(40);

/// A torrent as Stremio 5 links to it: the source and two add-ons, then what it is.
pub const FILM: &str = "#/player/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/https%3A%2F%2Ftorrentio.strem.fun%2Fsort%3Dqualitysize%7Cqualityfilter%3D480p%2Cscr%2Ccam%2Fmanifest.json/https%3A%2F%2Fv3-cinemeta.strem.io%2Fmanifest.json/movie/tt0111161/tt0111161";
pub const NEXT_FILM: &str = "#/player/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/https%3A%2F%2Ftorrentio.strem.fun%2Fsort%3Dqualitysize%7Cqualityfilter%3D480p%2Cscr%2Ccam%2Fmanifest.json/https%3A%2F%2Fv3-cinemeta.strem.io%2Fmanifest.json/movie/tt0068646/tt0068646";

pub const NAMES: [&str; 20] = [
    "Ana", "Beatriz", "Carlos", "Diego", "Elena", "Fernando", "Gloria", "Hugo", "Irene", "Javi",
    "Karla", "Luis", "Marta", "Nico", "Olga", "Pablo", "Quim", "Rosa", "Sergio", "Teresa",
];

/// What everyone in the room speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    /// Between our own programs.
    Fast,
    /// With an original in the other place.
    Old,
}

impl Protocol {
    pub const ALL: [Self; 2] = [Self::Fast, Self::Old];

    pub fn id(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Old => "3.6",
        }
    }
}

/// The [`Script`] on the made-up clock.
pub struct FakePage {
    script: Mutex<Script>,
    born: Instant,
    events: mpsc::UnboundedSender<PageEvent>,
}

impl FakePage {
    fn new() -> (Arc<Self>, mpsc::UnboundedReceiver<PageEvent>) {
        let (events, received) = mpsc::unbounded_channel();
        let mut script = Script::new(Shell::Five, 0);
        script.install_plain("wt-bench");
        let _ = events.send(PageEvent::Attached);
        let page = Self {
            script: Mutex::new(script),
            born: Instant::now(),
            events,
        };
        let page = Arc::new(page);
        tokio::spawn(Self::live(Arc::downgrade(&page)));
        (page, received)
    }

    /// Stremio goes on by itself, whether or not someone looks at it.
    async fn live(page: Weak<Self>) {
        let mut every = tokio::time::interval(TICK);
        loop {
            every.tick().await;
            let Some(page) = page.upgrade() else { return };
            page.with(|_, _| ());
        }
    }

    pub fn with<T>(&self, act: impl FnOnce(&mut Script, i64) -> T) -> T {
        let mut script = self.script.lock().unwrap();
        let now = self.born.elapsed().as_millis() as i64;
        script.run(now);
        let result = act(&mut script, now);
        for text in script.take_said() {
            if let Ok(Some(msg)) = json::parse_msg(&text) {
                let _ = self.events.send(PageEvent::Message(msg));
            }
        }
        result
    }
}

#[async_trait]
impl Page for FakePage {
    async fn eval(&self, js: &str) -> Result<Value, PageError> {
        let js = match message_in(js).map(json::parse_msg) {
            Some(Ok(Some(msg))) => self.with(|_, now| on_this_clock(msg, now)),
            _ => js.to_owned(),
        };
        Ok(self.with(|script, now| script.eval(now, &js)).into())
    }
}

/// The session dates messages by the world's clock, the page by its own.
fn on_this_clock(msg: Msg, now: i64) -> String {
    let received = msg.get("receivedAt").and_then(|at| at.to_f64().ok());
    let msg = match received {
        Some(at) => {
            let age = unix_ms() - at as i64;
            msg.with("receivedAt", now - age)
        }
        None => msg,
    };
    wt_protocol::page::deliver(&msg).unwrap_or_default()
}

/// Nobody plays the roulette here; its way into the room is used to send what it would.
struct NoRoulette;

impl RoulettePort for NoRoulette {
    fn on_room(&self, _: &str, _: Msg) {}
    fn on_page(&self, _: &str, _: Msg) {}
    fn on_watched(&self, _: &str) {}
    fn hand_over(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }
    fn take_over(&self, _: &[String]) {}
}

/// How a session reaches the relay.
pub enum Way {
    Address(String),
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Stream(BoxStream),
}

/// One person's session, and the way by which the roulette posts. `relay` makes them the host.
pub fn sit_down(
    index: usize,
    way: Way,
    relay: Option<Arc<dyn RelayControl>>,
    page: Arc<dyn Page>,
    events: mpsc::UnboundedReceiver<PageEvent>,
) -> (Session, Arc<dyn RoomPort>) {
    let (server, streams) = match way {
        Way::Address(url) => (Some(url), None),
        Way::Stream(stream) => {
            let (streams, received) = mpsc::unbounded_channel();
            let _ = streams.send(stream);
            (None, Some(received))
        }
    };
    let config = SessionConfig {
        server,
        streams,
        room: "K7QX2M".to_owned(),
        name: NAMES[index].to_owned(),
        relay,
        client_id: Some(format!("{index:012x}4000")),
        texts: Texts::new("fr"),
        gif_server: None,
        // Nothing listens there: the bench must not ask the real one.
        streaming_server: "http://127.0.0.1:9".to_owned(),
    };
    let (port_out, port_in) = std::sync::mpsc::channel();
    let roulette = Box::new(move |port| {
        let _ = port_out.send(port);
        Arc::new(NoRoulette) as Arc<dyn RoulettePort>
    });
    let (session, _) = Session::start(config, page, events, roulette);
    let port = port_in
        .recv()
        .expect("the session makes the roulette when it starts");
    (session, port)
}

pub struct Person {
    pub name: &'static str,
    pub page: Arc<FakePage>,
    pub link: Link,
    /// Leaves the room when it is dropped.
    _session: Session,
    port: Arc<dyn RoomPort>,
    /// How far the player was from the host's, each time someone looked.
    pub distances: Mutex<Vec<f64>>,
}

impl Person {
    pub fn post(&self, msg: Msg) {
        self.port.post(msg);
    }

    pub fn act(&self, act: impl FnOnce(&mut Script, i64)) {
        self.page.with(act);
    }

    pub fn watching(&self, film: &str) -> bool {
        self.page
            .with(|s, _| s.location() == film && s.is_playing_something() && !s.paused())
    }

    pub fn paused(&self) -> bool {
        self.page.with(|s, _| s.paused())
    }

    pub fn time(&self) -> f64 {
        self.page.with(|s, _| s.time())
    }
}

pub struct Room {
    pub world: World,
    pub people: Vec<Person>,
    /// How far the two who were the furthest from each other were, each time someone looked.
    pub widest: Mutex<Vec<f64>>,
    relay: Arc<Relay>,
    protocol: Protocol,
}

impl Room {
    /// Only the host is in it.
    pub async fn new(protocol: Protocol) -> std::io::Result<Self> {
        let world = World::new();
        let config = RelayConfig {
            port: 0,
            lan: false,
            timings: Timings::default(),
        };
        let relay = Arc::new(Relay::start(config).await?);
        let mut room = Self {
            world,
            people: Vec::new(),
            widest: Mutex::default(),
            relay,
            protocol,
        };
        room.join().await?;
        Ok(room)
    }

    /// The next person comes in. The first one is the host, on the same computer as the relay.
    pub async fn join(&mut self) -> std::io::Result<()> {
        let index = self.people.len();
        let name = NAMES[index];
        let delay = if index == 0 { Duration::ZERO } else { DELAY };
        let traffic = self.world.traffic.clone();
        let link = Link::start(
            traffic,
            self.relay.port(),
            delay,
            self.protocol == Protocol::Old,
        )
        .await?;
        let (page, events) = FakePage::new();
        let relay = (index == 0).then(|| self.relay.clone() as Arc<dyn RelayControl>);
        let way = Way::Address(link.url.clone());
        let (session, port) = sit_down(index, way, relay, page.clone(), events);
        self.people.push(Person {
            name,
            page,
            link,
            _session: session,
            port,
            distances: Mutex::default(),
        });
        Ok(())
    }

    pub fn host(&self) -> &Person {
        &self.people[0]
    }

    pub fn guests(&self) -> &[Person] {
        &self.people[1..]
    }

    pub async fn pass(&self, seconds: f64) {
        self.world.pass(Duration::from_secs_f64(seconds)).await;
    }

    /// How long until it is so for everyone, in ms.
    pub async fn until_all(&self, what: &str, so: impl Fn(&Person) -> bool) -> Result<f64, String> {
        let patience = Duration::from_secs(60);
        let there = || self.people.iter().all(&so);
        match self.world.until(patience, there).await {
            Some(time) => Ok(time.as_secs_f64() * 1000.0),
            None => {
                let missing: Vec<_> = self
                    .people
                    .iter()
                    .filter(|p| !so(p))
                    .map(|p| p.name)
                    .collect();
                Err(format!("{what}: not for {}", missing.join(", ")))
            }
        }
    }

    pub fn reset(&self) {
        for person in &self.people {
            person.link.reset();
            person.distances.lock().unwrap().clear();
        }
        self.widest.lock().unwrap().clear();
    }

    /// Notes how far apart everyone is.
    pub fn look(&self) {
        let host = self.host().time();
        for guest in self.guests() {
            guest.distances.lock().unwrap().push(guest.time() - host);
        }
        let times = self.people.iter().map(Person::time);
        let (first, last) = times.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), t| {
            (a.min(t), b.max(t))
        });
        self.widest.lock().unwrap().push(last - first);
    }
}
