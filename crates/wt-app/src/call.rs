//! The call of a room: who is in it, and `stremiowt-rs-call`, which carries it.
//!
//! The call runs in a program of its own. What happens to it does not touch the film, and nothing of it runs while
//! nobody calls. Here it is started, told who else is there, and ended. The people find each other through the room, with
//! messages that the original's programs have no use for:
//!
//! - `rs-call-here {id}`: I am in the call, and this is my name there. Said on joining, now and then, and when somebody
//!   is new.
//! - `rs-call-gone`: not any more.
//! - `rs-call-relay`: the host's relay for calls is there. It is behind the room's own address, so no more is needed.

use std::collections::BTreeMap;
use std::io;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until, timeout};
use wt_i18n::Texts;
use wt_protocol::{Msg, Value, json};
use wt_relay::Relay;

use crate::view::{Call, Caller, Joined, Way};

const NAME: &str = "stremiowt-rs-call";

const MISSING: &str = "L'appel ne peut pas démarrer : « {0} » ne se lance pas ({1}).";
const NO_RELAY: &str = "L'appel ne marche pas dans ce salon : l'ordinateur qui l'a ouvert n'a pas stremiowt-rs, ou pas sa partie pour les appels.";
const STOPPED: &str = "L'appel s'est arrêté ({0}). Le film continue.";
const NO_MICROPHONE: &str = "Micro indisponible ({0}).";
const NO_CAMERA: &str = "Caméra indisponible ({0}).";
const NO_WINDOW: &str = "La fenêtre des caméras ne s'ouvre pas ({0}).";
const NO_SPEAKER: &str = "Tu n'entends pas l'appel : le son ne s'ouvre pas ({0}).";

/// How often each says that they are in the call.
const HERE_EVERY: Duration = Duration::from_secs(20);
/// But not more often than this, however many are new.
const HERE_AT_MOST: Duration = Duration::from_secs(1);
/// Somebody who does not say it any more is not in the call.
const FORGOTTEN_AFTER: Duration = Duration::from_secs(70);
/// Somebody who is not in the room any more. Their connection to it may only have been lost for a moment.
const LEFT_AFTER: Duration = Duration::from_secs(10);
/// How long to wait for the host's relay. Without it nobody can be found, and an original program has none.
const PATIENCE: Duration = Duration::from_secs(15);
/// How long to wait before a relay that ended is started again.
const AGAIN_AFTER: Duration = Duration::from_secs(3);
/// How long the program may take to end.
const GOODBYE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Our end of the call.
    Call,
    /// The host's relay, for those who cannot connect directly.
    Relay,
}

/// A part of `stremiowt-rs-call` that runs. The words are in its `wire.rs`: a line of JSON for each thing.
pub struct Program {
    /// Dropping it ends the program.
    pub tell: mpsc::UnboundedSender<String>,
    /// Ends with the program.
    pub says: mpsc::UnboundedReceiver<String>,
}

/// Starts it. [`beside_us`], except in tests.
pub type CallProgram = Arc<dyn Fn(Part) -> io::Result<Program> + Send + Sync>;

/// The one in our own folder.
pub fn beside_us() -> CallProgram {
    Arc::new(|part| {
        let name = format!("{NAME}{}", std::env::consts::EXE_SUFFIX);
        let path = std::env::current_exe()?.with_file_name(name);
        let mut command = tokio::process::Command::new(path);
        command.arg(match part {
            Part::Call => "call",
            Part::Relay => "relay",
        });
        // A Ctrl+C in the terminal is for us, and we end it.
        #[cfg(unix)]
        command.process_group(0);
        // CREATE_NO_WINDOW
        #[cfg(windows)]
        command.creation_flags(0x0800_0000);
        run(command)
    })
}

fn run(mut command: tokio::process::Command) -> io::Result<Program> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = command.kill_on_drop(true).spawn()?;
    let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(io::ErrorKind::BrokenPipe.into());
    };
    let (tell, mut told) = mpsc::unbounded_channel::<String>();
    let (say, says) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let mut lines = BufReader::new(output).lines();
        loop {
            tokio::select! {
                line = told.recv() => {
                    let Some(line) = line else { break };
                    if input.write_all(format!("{line}\n").as_bytes()).await.is_err() {
                        break;
                    }
                }
                line = lines.next_line() => match line {
                    Ok(Some(line)) => {
                        let _ = say.send(line);
                    }
                    _ => break,
                },
            }
        }
        drop(input);
        if timeout(GOODBYE, child.wait()).await.is_err() {
            tracing::warn!("{NAME} does not end by itself");
            let _ = child.kill().await;
        }
    });
    Ok(Program { tell, says })
}

/// What a call in this room needs to know.
pub struct Setup {
    pub program: CallProgram,
    pub texts: Texts,
    /// Where we reach the room's server.
    pub server: String,
    /// The room is for a local network only.
    pub is_lan: bool,
    /// The room's code. Whoever knows it may use the host's relay: they could also come in.
    pub room: String,
    /// The room's relay, if it runs here. Then the one for calls does too.
    pub relay: Option<Arc<Relay>>,
    /// How to connect directly, if that is wanted.
    pub direct: Option<wt_direct::Settings>,
    /// What is written on our own picture.
    pub name: String,
}

pub enum Order {
    Join,
    Leave,
    Mic(bool),
    Camera(bool),
    /// Show the window with the cameras again.
    Cameras,
    /// An `rs-call…` message from the room.
    Heard(Msg),
    /// Who is in the room now, us included. Only when that has changed, or when we are back in it.
    Members(Vec<String>),
}

pub enum CallNews {
    /// For everybody in the room.
    Post(Msg),
    /// For the person to read.
    Say(String),
    Now(Call),
}

/// Until the other end of `orders` is gone. Then the programs end too.
pub async fn follow(
    setup: Setup,
    mut orders: mpsc::UnboundedReceiver<Order>,
    report: impl Fn(CallNews) + Send + Sync + 'static,
) {
    let host = setup.relay.clone().map(|relay| Host {
        relay,
        program: None,
        is_ready: false,
        not_before: Instant::now(),
        say_so_at: None,
    });
    let mut state = State {
        setup,
        report: Box::new(report),
        members: Vec::new(),
        people: BTreeMap::new(),
        mine: None,
        host,
    };
    let mut shown = Call::default();
    loop {
        let next = state.next_time();
        tokio::select! {
            order = orders.recv() => match order {
                Some(order) => state.on_order(order),
                None => return,
            },
            line = says(state.mine.as_mut().map(|mine| &mut mine.program)) => state.on_mine(line),
            line = says(state.host.as_mut().and_then(|host| host.program.as_mut())) => state.on_relay(line),
            () = async {
                match next {
                    Some(next) => sleep_until(next).await,
                    None => std::future::pending().await,
                }
            } => {}
        }
        state.do_what_is_due();
        let now = state.view();
        if now != shown {
            shown = now.clone();
            (state.report)(CallNews::Now(now));
        }
    }
}

/// `None` when it has ended.
async fn says(program: Option<&mut Program>) -> Option<Msg> {
    let Some(program) = program else {
        return std::future::pending().await;
    };
    loop {
        let line = program.says.recv().await?;
        match json::parse_msg(&line) {
            Ok(Some(msg)) => return Some(msg),
            _ => tracing::warn!("{NAME} says something strange"),
        }
    }
}

fn tell(program: &Program, what: &Msg) {
    match json::write_msg(what) {
        // If it has ended, we hear about it.
        Ok(line) => drop(program.tell.send(line)),
        Err(e) => tracing::error!("not told to {NAME}: {e}"),
    }
}

struct State {
    setup: Setup,
    report: Box<dyn Fn(CallNews) + Send + Sync>,
    members: Vec<String>,
    /// Everybody else in the call, by their name in the room. They and nobody else can hear us.
    people: BTreeMap<String, Person>,
    /// Our own end, if we are in the call.
    mine: Option<Mine>,
    host: Option<Host>,
}

struct Person {
    id: String,
    /// Not in the call any more from then on, unless they say something.
    until: Instant,
    way: Way,
    talks: bool,
    camera: bool,
}

struct Mine {
    program: Program,
    id: Option<String>,
    /// The people it knows about: their name in the call, and in the room.
    told: Vec<(String, String)>,
    /// As it says, not as it was told.
    mic: bool,
    camera: bool,
    /// Whether its window with the cameras is there.
    has_window: bool,
    /// Whether it knows the host's relay, and how long we wait for that.
    has_relay: bool,
    patience: Instant,
    said_at: Option<Instant>,
    say_at: Instant,
    /// What it said was wrong.
    error: Option<String>,
}

/// The relay for calls, on the host's computer.
struct Host {
    relay: Arc<Relay>,
    program: Option<Program>,
    is_ready: bool,
    not_before: Instant,
    /// Everybody has to be told, or somebody new.
    say_so_at: Option<Instant>,
}

impl State {
    fn post(&self, msg: Msg) {
        (self.report)(CallNews::Post(msg));
    }

    fn say(&self, text: String) {
        (self.report)(CallNews::Say(text));
    }

    fn on_order(&mut self, order: Order) {
        match order {
            Order::Join => self.join(),
            Order::Leave => self.leave(),
            Order::Mic(on) => self.ask(&Msg::new().with("do", "mic").with("on", on)),
            Order::Camera(on) => self.ask(&Msg::new().with("do", "camera").with("on", on)),
            Order::Cameras => self.ask(&Msg::new().with("do", "pictures")),
            Order::Heard(msg) => self.on_room(&msg),
            Order::Members(members) => {
                let now = Instant::now();
                for (name, person) in &mut self.people {
                    person.until = match members.contains(name) {
                        true => now + FORGOTTEN_AFTER,
                        false => person.until.min(now + LEFT_AFTER),
                    };
                }
                self.members = members;
                // Somebody may be new. Or we were away, and the others have forgotten us.
                self.say_soon();
            }
        }
    }

    /// Something for our own end, if there is one.
    fn ask(&self, what: &Msg) {
        if let Some(mine) = &self.mine {
            tell(&mine.program, what);
        }
    }

    fn join(&mut self) {
        if self.mine.is_some() {
            return;
        }
        let program = match (self.setup.program)(Part::Call) {
            Ok(program) => program,
            Err(e) => {
                tracing::warn!("{NAME}: {e}");
                return self.say(self.setup.texts.f(MISSING, &[NAME, &e.to_string()]));
            }
        };
        let direct = self.setup.direct.as_ref();
        // On a local network, what we look like from the Internet is no use to anybody.
        let finders = direct.filter(|_| !self.setup.is_lan);
        let finders = finders.map_or(&[][..], |direct| &direct.meeting_servers);
        let finders = finders.iter().map(|server| {
            let finder = Msg::new().with("url", server.url());
            Value::Obj(finder.with("udp_port", i64::from(server.udp_port)))
        });
        let mut join = Msg::new()
            .with("do", "join")
            .with("finders", Value::Arr(finders.collect()))
            .with("direct", direct.is_some())
            .with("title", self.setup.texts.t("Caméras"))
            .with("name", &self.setup.name);
        if let Some(ip) = direct.and_then(|direct| direct.listen_on) {
            join.set("listen_on", ip.to_string());
        }
        tell(&program, &join);
        let now = Instant::now();
        self.mine = Some(Mine {
            program,
            id: None,
            told: Vec::new(),
            mic: false,
            camera: false,
            has_window: false,
            has_relay: false,
            patience: now + PATIENCE,
            said_at: None,
            say_at: now,
            error: None,
        });
        if self.host.as_ref().is_some_and(|host| host.is_ready) {
            self.use_relay();
        }
    }

    fn leave(&mut self) {
        if self.mine.take().is_some_and(|mine| mine.id.is_some()) {
            self.post(goodbye());
        }
        for person in self.people.values_mut() {
            (person.way, person.talks, person.camera) = (Way::None, false, false);
        }
    }

    /// The host's relay is there, or is there again.
    fn use_relay(&mut self) {
        let Some(mine) = &mut self.mine else { return };
        mine.has_relay = true;
        let relay = Msg::new()
            .with("do", "relay")
            .with(
                "url",
                format!("{}/call/", self.setup.server.trim_end_matches('/')),
            )
            .with("token", &self.setup.room);
        tell(&mine.program, &relay);
    }

    /// Says again that we are in the call, for somebody who may not know.
    fn say_soon(&mut self) {
        if let Some(mine) = &mut self.mine {
            let earliest = mine.said_at.map(|at| at + HERE_AT_MOST);
            mine.say_at = mine.say_at.min(earliest.unwrap_or(mine.say_at));
        }
    }

    fn on_room(&mut self, msg: &Msg) {
        let (from, id) = (msg.from_name(), msg.str("id"));
        match (msg.kind(), id) {
            (Some("rs-call-here"), Some(id)) => {
                let is_me = self
                    .mine
                    .as_ref()
                    .is_some_and(|mine| mine.id.as_deref() == Some(id));
                let is_known = |(name, person): (&String, &Person)| person.id == id && name != from;
                // Whoever is let into the call has to be somebody whom everybody can see in the room.
                if is_me
                    || !is_id(id)
                    || !self.members.iter().any(|name| name == from)
                    || self.people.iter().any(is_known)
                {
                    return;
                }
                let until = Instant::now() + FORGOTTEN_AFTER;
                match self.people.get_mut(from).filter(|person| person.id == id) {
                    Some(person) => person.until = until,
                    None => {
                        let person = Person {
                            id: id.to_owned(),
                            until,
                            way: Way::None,
                            talks: false,
                            camera: false,
                        };
                        self.people.insert(from.to_owned(), person);
                        self.say_soon();
                        if let Some(host) = &mut self.host {
                            host.say_so_at.get_or_insert_with(Instant::now);
                        }
                    }
                }
            }
            (Some("rs-call-gone"), _) => drop(self.people.remove(from)),
            (Some("rs-call-relay"), _) if self.host.is_none() => self.use_relay(),
            _ => {}
        }
    }

    /// Something from our own end.
    fn on_mine(&mut self, msg: Option<Msg>) {
        let Some(mine) = &mut self.mine else { return };
        let Some(msg) = msg else {
            let why = mine.error.take().unwrap_or_else(|| NAME.to_owned());
            tracing::warn!("the call ended by itself: {why}");
            self.leave();
            return self.say(self.setup.texts.f(STOPPED, &[&why]));
        };
        let error = msg.str("error").map(str::to_owned);
        match msg.str("is") {
            Some("ready") => mine.id = msg.str("id").map(str::to_owned),
            Some("person") => {
                let id = msg.str("id");
                if let Some(person) = self.people.values_mut().find(|p| Some(&*p.id) == id) {
                    person.talks = msg.flag("talks");
                    person.camera = msg.flag("camera");
                    person.way = match msg.str("way") {
                        Some("direct") => Way::Direct,
                        Some("relay") => Way::Relay,
                        _ => Way::None,
                    };
                }
            }
            Some("mic") => {
                mine.mic = msg.flag("on");
                if let Some(why) = error {
                    self.say(self.setup.texts.f(NO_MICROPHONE, &[&why]));
                }
            }
            Some("camera") => {
                mine.camera = msg.flag("on");
                if let Some(why) = error {
                    self.say(self.setup.texts.f(NO_CAMERA, &[&why]));
                }
            }
            Some("pictures") => {
                mine.has_window = msg.flag("shown");
                if let Some(why) = error {
                    self.say(self.setup.texts.f(NO_WINDOW, &[&why]));
                }
            }
            Some("speaker") => {
                if let Some(why) = error {
                    self.say(self.setup.texts.f(NO_SPEAKER, &[&why]));
                }
            }
            Some("error") => mine.error = msg.str("what").map(str::to_owned),
            _ => {}
        }
    }

    /// Something from the relay for calls.
    fn on_relay(&mut self, msg: Option<Msg>) {
        let Some(host) = &mut self.host else { return };
        let Some(msg) = msg else {
            tracing::warn!("the relay for calls ended by itself");
            host.stop();
            host.not_before = Instant::now() + AGAIN_AFTER;
            return;
        };
        match (msg.str("is"), msg.get("port")) {
            (Some("relay"), Some(Value::Int(port))) => {
                host.relay.set_call_relay(u16::try_from(*port).ok());
                host.is_ready = true;
                host.say_so_at = Some(Instant::now());
                self.use_relay();
            }
            (Some("error"), _) => {
                tracing::warn!("the relay for calls: {}", msg.str("what").unwrap_or("?"));
            }
            _ => {}
        }
    }

    /// The next time at which something is due. Never, while nobody calls.
    fn next_time(&self) -> Option<Instant> {
        let mut times: Vec<Instant> = self.people.values().map(|person| person.until).collect();
        if let Some(mine) = &self.mine {
            times.extend(mine.id.is_some().then_some(mine.say_at));
            times.extend((!mine.has_relay).then_some(mine.patience));
        }
        if let Some(host) = &self.host {
            times.extend((host.program.is_none() && self.is_on()).then_some(host.not_before));
            times.extend(host.say_so_at.filter(|_| host.is_ready));
        }
        times.into_iter().min()
    }

    /// Whether anybody is in the call.
    fn is_on(&self) -> bool {
        self.mine.is_some() || !self.people.is_empty()
    }

    fn do_what_is_due(&mut self) {
        let now = Instant::now();
        self.people.retain(|_, person| person.until > now);
        if self
            .mine
            .as_ref()
            .is_some_and(|m| !m.has_relay && m.patience <= now)
        {
            self.leave();
            self.say(self.setup.texts.t(NO_RELAY));
        }
        let is_on = self.is_on();
        let mut posts = Vec::new();
        if let Some(host) = &mut self.host {
            if !is_on {
                host.stop();
            } else if host.program.is_none() && host.not_before <= now {
                match (self.setup.program)(Part::Relay) {
                    Ok(program) => {
                        tell(&program, &Msg::new().with("token", &self.setup.room));
                        host.program = Some(program);
                    }
                    Err(e) => {
                        tracing::warn!("no relay for calls: {e}");
                        host.not_before = now + AGAIN_AFTER;
                    }
                }
            }
            if host.is_ready && host.say_so_at.is_some_and(|at| at <= now) {
                host.say_so_at = None;
                posts.push(Msg::typed("rs-call-relay"));
            }
        }
        if let Some(mine) = &mut self.mine
            && let Some(id) = &mine.id
        {
            if mine.say_at <= now {
                (mine.said_at, mine.say_at) = (Some(now), now + HERE_EVERY);
                posts.push(Msg::typed("rs-call-here").with("id", id));
            }
            let people = self.people.iter();
            let people: Vec<_> = people
                .map(|(name, p)| (p.id.clone(), name.clone()))
                .collect();
            if people != mine.told {
                let list = people
                    .iter()
                    .map(|(id, name)| Value::Obj(Msg::new().with("id", id).with("name", name)));
                let list = Msg::new()
                    .with("do", "people")
                    .with("list", Value::Arr(list.collect()));
                tell(&mine.program, &list);
                mine.told = people;
            }
        }
        for msg in posts {
            self.post(msg);
        }
    }

    fn view(&self) -> Call {
        let people = self.people.iter().map(|(name, person)| Caller {
            name: name.clone(),
            way: person.way,
            talks: person.talks,
            camera: person.camera,
        });
        Call {
            joined: match &self.mine {
                None => Joined::No,
                Some(mine) if mine.has_relay && mine.id.is_some() => Joined::Yes,
                Some(_) => Joined::Joining,
            },
            mic: self.mine.as_ref().is_some_and(|mine| mine.mic),
            camera: self.mine.as_ref().is_some_and(|mine| mine.camera),
            has_window: self.mine.as_ref().is_some_and(|mine| mine.has_window),
            shows_address: self.setup.direct.is_some() && !self.setup.is_lan,
            people: people.collect(),
        }
    }
}

impl Host {
    fn stop(&mut self) {
        self.program = None;
        self.say_so_at = None;
        if std::mem::take(&mut self.is_ready) {
            self.relay.set_call_relay(None);
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What the others are told when we leave the call.
pub fn goodbye() -> Msg {
    Msg::typed("rs-call-gone")
}

/// Somebody's name in the call: a public key.
fn is_id(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A part of the program, played by the test.
    struct Fake {
        told: mpsc::UnboundedReceiver<String>,
        says: mpsc::UnboundedSender<String>,
    }

    impl Fake {
        fn says(&self, line: &str) {
            self.says.send(line.to_owned()).unwrap();
        }

        async fn is_told(&mut self, what: &str) {
            assert_eq!(self.told.recv().await.as_deref(), Some(what));
        }

        async fn ends(&mut self) {
            assert_eq!(self.told.recv().await, None);
        }
    }

    /// Bea, a guest. No time passes unless there is nothing else to do.
    struct Bea {
        orders: mpsc::UnboundedSender<Order>,
        news: mpsc::UnboundedReceiver<CallNews>,
        started: mpsc::UnboundedReceiver<(Part, Fake)>,
    }

    fn id(letter: char) -> String {
        letter.to_string().repeat(64)
    }

    fn bea(change: impl FnOnce(&mut Setup)) -> Bea {
        let (start, started) = mpsc::unbounded_channel();
        let mut setup = Setup {
            program: Arc::new(move |part| {
                let (tell, told) = mpsc::unbounded_channel();
                let (say, says) = mpsc::unbounded_channel();
                let _ = start.send((part, Fake { told, says: say }));
                Ok(Program { tell, says })
            }),
            texts: Texts::new("en"),
            server: "https://a.example/".to_owned(),
            is_lan: false,
            room: "A1B2C3".to_owned(),
            relay: None,
            direct: None,
            name: "Bea".to_owned(),
        };
        change(&mut setup);
        let (orders, to_do) = mpsc::unbounded_channel();
        let (report, news) = mpsc::unbounded_channel();
        tokio::spawn(follow(setup, to_do, move |news| {
            let _ = report.send(news);
        }));
        let bea = Bea {
            orders,
            news,
            started,
        };
        bea.members(&["Ana", "Bea", "Carla"]);
        bea
    }

    impl Bea {
        fn order(&self, order: Order) {
            self.orders.send(order).ok().unwrap();
        }

        fn members(&self, names: &[&str]) {
            self.order(Order::Members(
                names.iter().map(|&n| n.to_owned()).collect(),
            ));
        }

        fn hears(&self, from: &str, msg: Msg) {
            self.order(Order::Heard(msg.with("from", from)));
        }

        fn hears_id(&self, from: &str, id: String) {
            self.hears(from, Msg::typed("rs-call-here").with("id", id));
        }

        async fn starts(&mut self) -> Fake {
            let (part, fake) = self.started.recv().await.unwrap();
            assert_eq!(part, Part::Call);
            fake
        }

        /// In the call, with the host's relay, and Ana is too.
        async fn joins(&mut self) -> Fake {
            self.order(Order::Join);
            let mut call = self.starts().await;
            call.told.recv().await.unwrap();
            call.says(&format!(r#"{{"is":"ready","id":"{}"}}"#, id('b')));
            self.posts("rs-call-here").await;
            self.hears("Ana", Msg::typed("rs-call-relay"));
            call.told.recv().await.unwrap();
            self.hears_id("Ana", id('a'));
            call.is_told(&people(&[("Ana", 'a')])).await;
            self.posts("rs-call-here").await;
            call
        }

        async fn posts(&mut self, kind: &str) {
            loop {
                match self.news.recv().await.unwrap() {
                    CallNews::Post(msg) => {
                        assert_eq!(msg.kind(), Some(kind));
                        assert!(kind != "rs-call-here" || msg.str("id") == Some(&id('b')));
                        return;
                    }
                    CallNews::Now(_) => {}
                    CallNews::Say(text) => panic!("{text}"),
                }
            }
        }

        async fn reads(&mut self, what: &str) {
            loop {
                if let CallNews::Say(text) = self.news.recv().await.unwrap() {
                    assert!(text.contains(what), "{text}");
                    return;
                }
            }
        }

        async fn sees(&mut self, is_so: impl Fn(&Call) -> bool) -> Call {
            loop {
                if let CallNews::Now(call) = self.news.recv().await.unwrap()
                    && is_so(&call)
                {
                    return call;
                }
            }
        }
    }

    fn people(list: &[(&str, char)]) -> String {
        let person = |(name, letter): &(&str, char)| {
            format!(r#"{{"id":"{}","name":"{name}"}}"#, id(*letter))
        };
        let list: Vec<String> = list.iter().map(person).collect();
        format!(r#"{{"do":"people","list":[{}]}}"#, list.join(","))
    }

    #[tokio::test(start_paused = true)]
    async fn into_the_call_and_out_again() {
        let mut bea = bea(|_| {});
        bea.order(Order::Mic(true));
        bea.order(Order::Join);
        let mut call = bea.starts().await;
        let join = r#"{"do":"join","finders":[],"direct":false,"title":"Cameras","name":"Bea"}"#;
        call.is_told(join).await;
        assert_eq!(bea.sees(|_| true).await.joined, Joined::Joining);
        call.says(&format!(r#"{{"is":"ready","id":"{}"}}"#, id('b')));
        bea.posts("rs-call-here").await;

        bea.hears("Ana", Msg::typed("rs-call-relay"));
        call.is_told(r#"{"do":"relay","url":"https://a.example/call/","token":"A1B2C3"}"#)
            .await;
        let now = bea.sees(|call| call.joined == Joined::Yes).await;
        assert!(!now.mic && !now.camera && !now.shows_address && now.people.is_empty());

        // Ana may not have heard us, so we say it again, but not all the time.
        let start = Instant::now();
        bea.hears_id("Ana", id('a'));
        call.is_told(&people(&[("Ana", 'a')])).await;
        bea.posts("rs-call-here").await;
        assert_eq!(start.elapsed(), HERE_AT_MOST);
        bea.hears_id("Ana", id('a'));
        bea.posts("rs-call-here").await;
        assert_eq!(start.elapsed(), HERE_AT_MOST + HERE_EVERY);

        bea.order(Order::Mic(true));
        call.is_told(r#"{"do":"mic","on":true}"#).await;
        call.says(r#"{"is":"mic","on":true,"error":null}"#);
        bea.sees(|call| call.mic).await;
        call.says(&format!(
            r#"{{"is":"person","id":"{}","way":"direct","talks":true}}"#,
            id('a')
        ));
        let now = bea.sees(|call| call.people.iter().any(|p| p.talks)).await;
        assert_eq!(
            (&*now.people[0].name, now.people[0].way),
            ("Ana", Way::Direct)
        );

        bea.order(Order::Leave);
        call.ends().await;
        bea.posts("rs-call-gone").await;
        let now = bea.sees(|call| call.joined == Joined::No).await;
        assert!(!now.mic && !now.people[0].talks && now.people[0].way == Way::None);
        bea.hears("Ana", goodbye());
        assert!(bea.sees(|_| true).await.people.is_empty());
    }

    /// Whoever is in that list can hear us.
    #[tokio::test(start_paused = true)]
    async fn only_people_in_the_room_get_in() {
        let mut bea = bea(|_| {});
        let mut call = bea.joins().await;
        bea.hears_id("Dora", id('d'));
        bea.hears_id("Carla", "c".to_owned());
        bea.hears_id("Carla", id('C'));
        // Of somebody else, and our own.
        bea.hears_id("Carla", id('a'));
        bea.hears_id("Carla", id('b'));
        bea.hears("Carla", goodbye());
        bea.hears_id("Carla", id('c'));
        call.is_told(&people(&[("Ana", 'a'), ("Carla", 'c')])).await;
        // Carla started the program again.
        bea.hears_id("Carla", id('e'));
        call.is_told(&people(&[("Ana", 'a'), ("Carla", 'e')])).await;
        bea.hears("Carla", goodbye());
        call.is_told(&people(&[("Ana", 'a')])).await;
    }

    #[tokio::test(start_paused = true)]
    async fn who_is_not_there_any_more() {
        let mut bea = bea(|_| {});
        let mut call = bea.joins().await;
        let start = Instant::now();
        bea.hears_id("Carla", id('c'));
        call.is_told(&people(&[("Ana", 'a'), ("Carla", 'c')])).await;
        // Carla's connection was gone for a moment.
        bea.members(&["Ana", "Bea"]);
        bea.members(&["Ana", "Bea", "Carla"]);
        tokio::time::sleep(LEFT_AFTER * 2).await;
        assert!(call.told.is_empty());
        bea.members(&["Ana", "Bea"]);
        call.is_told(&people(&[("Ana", 'a')])).await;
        assert_eq!(start.elapsed(), LEFT_AFTER * 3);
        // Ana's program ended without a word.
        call.is_told(&people(&[])).await;
        assert_eq!(start.elapsed(), LEFT_AFTER * 2 + FORGOTTEN_AFTER);
    }

    #[tokio::test(start_paused = true)]
    async fn cameras() {
        let mut bea = bea(|_| {});
        let mut call = bea.joins().await;
        // Somebody else's camera only shows that it is on.
        call.says(&format!(
            r#"{{"is":"person","id":"{}","way":"direct","talks":false,"camera":true}}"#,
            id('a')
        ));
        let now = bea.sees(|call| call.people.iter().any(|p| p.camera)).await;
        assert!(!now.camera && !now.has_window);
        bea.order(Order::Cameras);
        call.is_told(r#"{"do":"pictures"}"#).await;
        call.says(r#"{"is":"pictures","shown":true,"error":null}"#);
        assert!(!bea.sees(|call| call.has_window).await.camera);
        bea.order(Order::Camera(true));
        call.is_told(r#"{"do":"camera","on":true}"#).await;
        call.says(r#"{"is":"camera","on":false,"error":"in use"}"#);
        bea.reads("No camera (in use)").await;
        call.says(r#"{"is":"camera","on":true,"error":null}"#);
        bea.sees(|call| call.camera).await;
        call.says(r#"{"is":"pictures","shown":false,"error":"no screen"}"#);
        bea.reads("does not open (no screen)").await;
        bea.order(Order::Leave);
        let now = bea.sees(|call| call.joined == Joined::No).await;
        assert!(!now.camera && !now.has_window && !now.people[0].camera);
    }

    #[tokio::test(start_paused = true)]
    async fn nobody_has_a_relay() {
        let mut bea = bea(|_| {});
        bea.order(Order::Join);
        let mut call = bea.starts().await;
        let start = Instant::now();
        call.told.recv().await.unwrap();
        call.says(&format!(r#"{{"is":"ready","id":"{}"}}"#, id('b')));
        bea.posts("rs-call-here").await;
        bea.posts("rs-call-gone").await;
        bea.reads("does not work in this room").await;
        assert_eq!(start.elapsed(), PATIENCE);
        call.ends().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_program_that_does_not_run() {
        let mut bea = bea(|_| {});
        let call = bea.joins().await;
        call.says(r#"{"is":"speaker","on":false,"error":"no device"}"#);
        bea.reads("(no device)").await;
        call.says(r#"{"is":"mic","on":false,"error":"in use"}"#);
        bea.reads("No microphone (in use)").await;
        call.says(r#"{"is":"error","what":"too much"}"#);
        drop(call);
        bea.posts("rs-call-gone").await;
        bea.reads("The call stopped (too much). The film goes on.")
            .await;
        assert_eq!(bea.sees(|_| true).await.joined, Joined::No);
    }

    #[tokio::test(start_paused = true)]
    async fn a_program_that_is_not_there() {
        let mut bea = bea(|setup| {
            setup.program = Arc::new(|_| Err(io::ErrorKind::NotFound.into()));
        });
        bea.order(Order::Join);
        bea.reads("“stremiowt-rs-call” does not run").await;
    }

    #[tokio::test(start_paused = true)]
    async fn direct_connections() {
        for is_lan in [false, true] {
            let mut bea = bea(|setup| {
                setup.is_lan = is_lan;
                setup.direct = Some(wt_direct::Settings {
                    listen_on: Some(std::net::Ipv4Addr::LOCALHOST.into()),
                    ..Default::default()
                });
            });
            bea.order(Order::Join);
            let mut call = bea.starts().await;
            let told = json::parse_msg(&call.told.recv().await.unwrap());
            let told = told.unwrap().unwrap();
            assert!(told.flag("direct"));
            assert_eq!(told.str("listen_on"), Some("127.0.0.1"));
            // On a local network nobody asks the Internet anything, and everybody knows the addresses there.
            assert_eq!(told.arr("finders").unwrap().is_empty(), is_lan);
            assert_eq!(bea.sees(|_| true).await.shows_address, !is_lan);
        }
    }
}
