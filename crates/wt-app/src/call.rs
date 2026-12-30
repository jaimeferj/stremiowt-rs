//! The call of a room: who is in it, and `stremiowt-rs-call`, which carries it.
//!
//! The call runs in a program of its own. What happens to it does not touch the film, and nothing of it runs while
//! nobody calls. Here it is started, told who else is there, and ended. The people find each other through the room, with
//! messages that the original's programs have no use for:
//!
//! - `rs-call-here {id, asks}`: I am in the call, and this is my name there. Said on joining, now and then, and when
//!   somebody is new. `asks` if I have not heard of the relay yet.
//! - `rs-call-gone {id}`: not any more.
//! - `rs-call-relay`: the host's relay for calls is there. It is behind the room's own address, so no more is needed.
//!
//! The host here is the computer that opened the room. It stays that when its person passes the role to somebody else.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until, timeout};
use wt_i18n::Texts;
use wt_install::CALL;
use wt_ports::Page;
use wt_protocol::{Msg, Value, json};
use wt_relay::Relay;

use crate::codec::Codec;
use crate::command::Talk;
use crate::numbers::{self, Known};
use crate::pictures::Pictures;
use crate::settings::CallLimits;
use crate::view::{
    self, Call, Caller, DEFAULT_MIC, Input, Joined, LOST_MIC, Microphones, Way, one_line,
};

const MISSING: &str = "L'appel ne peut pas démarrer : « {0} » ne se lance pas ({1}).";
const NO_RELAY: &str = "L'appel ne marche pas dans ce salon : l'ordinateur qui l'a ouvert n'a pas stremiowt-rs, ou pas sa partie pour les appels.";
const STOPPED: &str = "L'appel s'est arrêté ({0}). Le film continue.";
const NO_MICROPHONE: &str = "Micro indisponible ({0}).";
const CANCELLED: &str = "Changement de micro annulé.";
const NO_CAMERA: &str = "Caméra indisponible ({0}).";
const BUSY: &str = "un autre programme l'utilise";
const NOT_FOUND: &str = "introuvable";
const NO_ANSWER: &str = "pas de réponse";
const BLOCKED: &str = "accès bloqué dans les paramètres de confidentialité de Windows";
/// Our camera is only on while Stremio shows its picture.
const UNSEEN: &str = "Ta caméra est coupée. Son image s'affiche dans Stremio : ouvre d'abord sa fenêtre, puis active la caméra.";
const PAUSED: &str = "Caméra en pause : Stremio n'affiche pas ton image. Elle revient toute seule si Stremio l'affiche de nouveau d'ici une minute.";
const FULL: &str = "Caméra en pause : ta connexion est trop chargée, même pour la plus petite image. Elle revient toute seule quand la connexion est plus libre. Tu peux toujours parler.";
const NO_ENCODER: &str = "pas d'encodeur H.264 disponible, tu peux toujours parler";
const NO_DECODER: &str = "Les caméras des autres ne peuvent pas s'afficher ici : pas de décodeur H.264 disponible. Tu peux toujours parler.";
const NEEDS_CODEC: &str = "Les caméras ont besoin d'un codec vidéo : tu peux le télécharger dans le panneau, sous « Appel vocal ». Tu peux toujours parler.";
const HAS_CODEC: &str =
    "Le codec vidéo est là : tu peux activer ta caméra ou voir celles des autres.";
const NO_CODEC: &str = "Le codec vidéo n'a pas pu être téléchargé ({0}). Tu peux toujours parler.";
const WRONG_CODEC: &str = "ce n'est pas le fichier attendu";
const NO_COPY: &str = "Les caméras des autres ne peuvent pas s'afficher ici : la carte graphique ne donne pas leurs images. Tu peux toujours parler.";
const NO_WINDOW: &str = "La fenêtre des caméras ne s'ouvre pas ({0}).";
const NO_SPEAKER: &str = "Tu n'entends pas l'appel : le son ne s'ouvre pas ({0}).";
pub const NOT_IN_CALL: &str = "Tu n'es pas dans l'appel.";
const VOLUME: &str = "Volume de {0}";
const WHO: &str = "« {0} » n'est pas dans l'appel.";
const WHICH: &str =
    "Plusieurs personnes dans l'appel s'appellent « {0} ». Règle leur volume dans le panneau.";
const NO_VOLUMES: &str =
    "Le volume de chacun ne se règle pas ici : {0} est trop ancien. Mets-le à jour.";

/// As loud as they come, in percent.
pub const LOUDEST: u8 = 100;

/// How often each says that they are in the call.
const HERE_EVERY: Duration = Duration::from_secs(20);
/// And as long as they have not heard of the host's relay.
const ASK_EVERY: Duration = Duration::from_secs(5);
/// But not more often than this, however many are new or ask.
const HERE_AT_MOST: Duration = Duration::from_secs(1);
/// Somebody who does not say it any more is not in the call.
const FORGOTTEN_AFTER: Duration = Duration::from_secs(70);
/// Somebody who is not in the room any more. Their connection to it may only have been lost for a moment.
const LEFT_AFTER: Duration = Duration::from_secs(10);
/// How long to wait for the host's relay. Without it nobody can be found, and an original program has none.
const PATIENCE: Duration = Duration::from_secs(15);
/// How long the program may take to end.
const GOODBYE: Duration = Duration::from_secs(5);
/// How long to wait before a relay that ended is started again. The last one may take as long to end, and somebody who
/// joins and leaves all the time must not fill the host's computer with them.
const AGAIN_AFTER: Duration = GOODBYE;
/// How long opening the microphone or the camera may take.
const OPEN_AFTER: Duration = Duration::from_secs(10);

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

/// The one in our own folder, or why there is none.
pub fn beside_us() -> Result<CallProgram, String> {
    let name = format!("{CALL}{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::current_exe().map(|us| us.with_file_name(name));
    let path = path.and_then(|path| path.metadata().map(|_| path));
    let path = path.map_err(|e| e.to_string())?;
    Ok(Arc::new(move |part| {
        let mut command = tokio::process::Command::new(&path);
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
    }))
}

pub fn missing(texts: &Texts, why: &str) -> String {
    texts.f(MISSING, &[CALL, why])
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
                    let line = format!("{line}\n");
                    // One that hangs does not read, and must not keep us from ending it.
                    let told = timeout(GOODBYE, input.write_all(line.as_bytes())).await;
                    if !matches!(told, Ok(Ok(()))) {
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
            tracing::warn!("{CALL} does not end by itself");
            let _ = child.kill().await;
        }
    });
    Ok(Program { tell, says })
}

/// What a call in this room needs to know.
pub struct Setup {
    /// Shows the cameras.
    pub page: Arc<dyn Page>,
    /// Or they have windows of their own, which keep their places in this file.
    pub windows: Option<PathBuf>,
    /// Cisco's, where it is of use.
    pub codec: Option<Codec>,
    pub program: CallProgram,
    pub texts: Texts,
    /// Where we reach the room's server.
    pub server: String,
    /// The room is for a local network only.
    pub is_lan: bool,
    /// The room's code. The host's relay wants to hear it, and to have been told who is in the call.
    pub room: String,
    /// The room's relay, if it runs here. Then the one for calls does too.
    pub relay: Option<Arc<Relay>>,
    /// How to connect directly, if that is wanted.
    pub direct: Option<wt_direct::Settings>,
    pub limits: CallLimits,
    /// What is written on our own picture.
    pub name: String,
    pub microphone: Option<Input>,
    /// Whether we see ourselves when our camera is on.
    pub preview: bool,
}

/// What each turns on for themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    Mic,
    Camera,
}

pub enum Order {
    Join,
    Leave,
    /// And who waits to hear whether it worked.
    Turn(Own, bool, Talk),
    Microphones(Talk),
    UseMic(Option<String>, Talk),
    /// Show the cameras that were closed again.
    Cameras(Talk),
    Quality(CallLimits),
    /// Do not show this one any more, by its number on the page.
    CloseCamera(i64),
    /// How loud we hear somebody, by their number on the page.
    Volume(i64, u8),
    /// The same, by their name.
    VolumeOf(String, u8, Talk),
    Preview(bool, Talk),
    /// The page wants to know what is measured now.
    Numbers,
    /// Download it, or do without it.
    Codec(bool, Talk),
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
    Keep(Option<Input>),
    KeepPreview(bool),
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
        told: Vec::new(),
        not_before: Instant::now(),
        say_so_at: None,
        said_at: None,
    });
    let has_codec = setup.codec.as_ref().is_some_and(Codec::is_there);
    let mut state = State {
        pictures: Pictures::new(setup.page.clone()),
        codec: match has_codec {
            true => view::Codec::Here,
            false => view::Codec::Quiet,
        },
        download: None,
        setup,
        report: Box::new(report),
        members: Vec::new(),
        people: BTreeMap::new(),
        met: 0,
        volumes: BTreeMap::new(),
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
            drawn = state.pictures.answer() => if let Some(mine) = &state.mine {
                tell(&mine.program, &drawn);
            },
            result = async {
                match &mut state.download {
                    Some(download) => download.await,
                    None => std::future::pending().await,
                }
            } => state.on_codec(result),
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
            _ => tracing::warn!("{CALL} says something strange"),
        }
    }
}

fn tell(program: &Program, what: &Msg) {
    match json::write_msg(what) {
        // If it has ended, we hear about it.
        Ok(line) => drop(program.tell.send(line)),
        Err(e) => tracing::error!("not told to {CALL}: {e}"),
    }
}

struct State {
    setup: Setup,
    report: Box<dyn Fn(CallNews) + Send + Sync>,
    members: Vec<String>,
    /// Everybody else in the call, by their name there: two people in a room may have the same one. They and nobody
    /// else can hear us.
    people: BTreeMap<String, Person>,
    /// How many there have been.
    met: i64,
    /// How loud we hear whom, by their name in the call. Only those we turned down. It outlives a lost connection.
    volumes: BTreeMap<String, u8>,
    /// Our own end, if we are in the call.
    mine: Option<Mine>,
    pictures: Pictures,
    host: Option<Host>,
    codec: view::Codec,
    download: Option<Download>,
}

type Download = Pin<Box<dyn Future<Output = io::Result<()>> + Send>>;

struct Person {
    /// On the page, which has no use for their name in the call.
    n: i64,
    /// In the room.
    name: String,
    /// Not in the call any more from then on, unless they say something.
    until: Instant,
    way: Way,
    talks: bool,
    camera: bool,
    paused: bool,
}

struct Mine {
    program: Program,
    id: Option<String>,
    /// The people it knows about: their name in the call and in the room, and how loud we hear them.
    told: Vec<(String, String, u8)>,
    mic: Switch,
    switching_mic: bool,
    microphones: Microphones,
    listed: bool,
    camera: Switch,
    supports_limits: bool,
    supports_volumes: bool,
    supports_numbers: bool,
    sending: Option<String>,
    camera_hint: Option<&'static str>,
    preview: bool,
    /// Whether all the other cameras are shown.
    has_window: bool,
    /// What it was told and has not done yet.
    asked: Vec<Asked>,
    /// Whether it knows the host's relay, and how long we wait for that.
    has_relay: bool,
    patience: Instant,
    said_at: Option<Instant>,
    say_at: Instant,
    /// What it said was wrong.
    error: Option<String>,
}

/// Our microphone, or our camera.
#[derive(Default, PartialEq)]
struct Switch {
    /// As the program says.
    is_on: bool,
    /// As it was told last.
    wanted: bool,
}

/// Somebody waits to hear that it is on, or off.
struct Asked {
    own: Own,
    on: bool,
    until: Instant,
    talk: Talk,
}

/// The relay for calls, on the host's computer.
struct Host {
    relay: Arc<Relay>,
    program: Option<Program>,
    is_ready: bool,
    /// The people it knows about. It lets in nobody else.
    told: Vec<String>,
    not_before: Instant,
    /// Everybody has to be told, or somebody new.
    say_so_at: Option<Instant>,
    said_at: Option<Instant>,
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
            Order::Quality(limits) => {
                self.setup.limits = limits;
                if let Some(mine) = &self.mine
                    && mine.supports_limits
                {
                    tell(&mine.program, &limits.message().with("do", "quality"));
                }
            }
            Order::Microphones(talk) => {
                let Some(mine) = &self.mine else {
                    return talk.done(Err(self.setup.texts.t(NOT_IN_CALL)));
                };
                let mics = &mine.microphones;
                let texts = &self.setup.texts;
                for (i, name) in mics.names(texts).iter().enumerate() {
                    let mark = if mics.selected() == Some(i) { "*" } else { " " };
                    talk.say(format!("{mark} {name}"));
                }
                if let Some(why) = mics.missing(texts) {
                    talk.say(why);
                }
                talk.done(Ok(()));
            }
            Order::UseMic(name, talk) => self.choose(name.as_deref(), talk),
            Order::Turn(own, on, talk) => {
                let Some(mine) = &mut self.mine else {
                    return talk.done(Err(self.setup.texts.t(NOT_IN_CALL)));
                };
                if !(own == Own::Mic && mine.switching_mic)
                    && *mine.switch(own)
                        == (Switch {
                            is_on: on,
                            wanted: on,
                        })
                {
                    return confirm(&talk, self.setup.texts.t(own.is(on)));
                }
                mine.turn(own, on);
                let until = Instant::now() + OPEN_AFTER;
                mine.asked.push(Asked {
                    own,
                    on,
                    until,
                    talk,
                });
            }
            Order::Cameras(talk) => talk.done(match &self.mine {
                Some(mine) => {
                    tell(&mine.program, &Msg::new().with("do", "pictures"));
                    Ok(())
                }
                None => Err(self.setup.texts.t(NOT_IN_CALL)),
            }),
            Order::CloseCamera(n) => {
                if let Some(mine) = &self.mine {
                    tell(&mine.program, &Msg::new().with("do", "close").with("of", n));
                }
            }
            Order::Numbers => {
                if let Some(mine) = &self.mine
                    && mine.supports_numbers
                {
                    tell(&mine.program, &Msg::new().with("do", "numbers"));
                }
            }
            Order::Volume(n, volume) => {
                let who = self.people.iter().find(|(_, person)| person.n == n);
                if let Some((id, _)) = who
                    && self.hears_volumes()
                {
                    self.set_volume(id.clone(), volume);
                }
            }
            Order::VolumeOf(who, volume, talk) => self.turn_down(&who, volume, &talk),
            Order::Preview(on, talk) => talk.done(match &self.mine {
                Some(mine) => {
                    tell(
                        &mine.program,
                        &Msg::new().with("do", "preview").with("shown", on),
                    );
                    Ok(())
                }
                None => Err(self.setup.texts.t(NOT_IN_CALL)),
            }),
            Order::Codec(on, talk) => {
                self.use_codec(on);
                talk.done(Ok(()));
            }
            Order::Heard(msg) => self.on_room(&msg),
            Order::Members(members) => {
                // The room says when somebody in the call is gone. But we may have been away then.
                let soon = Instant::now() + LEFT_AFTER;
                for person in self.people.values_mut() {
                    if !members.contains(&person.name) {
                        person.until = person.until.min(soon);
                    }
                }
                self.members = members;
                // Somebody may be new. Or we were away, and the others have forgotten us.
                self.say_soon();
            }
        }
    }

    /// Whether our own end can hear one person less loud than another.
    fn hears_volumes(&self) -> bool {
        self.mine.as_ref().is_some_and(|mine| mine.supports_volumes)
    }

    fn set_volume(&mut self, id: String, volume: u8) {
        // Anybody can come back under a new name again and again. Only what we chose takes space.
        match volume {
            LOUDEST.. => self.volumes.remove(&id),
            _ => self.volumes.insert(id, volume),
        };
    }

    fn turn_down(&mut self, who: &str, volume: u8, talk: &Talk) {
        let texts = &self.setup.texts;
        if self.mine.as_ref().is_none_or(|mine| mine.id.is_none()) {
            return talk.done(Err(texts.t(NOT_IN_CALL)));
        }
        if !self.hears_volumes() {
            return talk.done(Err(texts.f(NO_VOLUMES, &[CALL])));
        }
        let is_meant = |name: &str| one_line(name).to_lowercase() == who.to_lowercase();
        let mut found = self.people.iter().filter(|(_, p)| is_meant(&p.name));
        let (id, name) = match (found.next(), found.next()) {
            (Some((id, person)), None) => (id.clone(), one_line(&person.name)),
            (None, _) => return talk.done(Err(texts.f(WHO, &[who]))),
            _ => return talk.done(Err(texts.f(WHICH, &[who]))),
        };
        let label = texts.f(VOLUME, &[&name]);
        self.set_volume(id, volume);
        confirm(talk, format!("{label}: {volume} %"));
    }

    fn use_codec(&mut self, on: bool) {
        let Some(codec) = self.setup.codec.clone() else {
            return;
        };
        if on {
            if self.download.is_none() {
                self.codec = view::Codec::Loading;
                self.download = Some(Box::pin(async move { codec.get().await }));
            }
            return;
        }
        self.download = None;
        // Else saying no to the offer.
        if self.codec == view::Codec::Here
            && let Err(e) = codec.remove()
        {
            return tracing::warn!("Cisco's codec stays: {e}");
        }
        self.codec = view::Codec::Quiet;
        // The cameras that failed can be asked for again, and then the offer comes back.
        if let Some(mine) = &self.mine {
            tell(&mine.program, &Msg::new().with("do", "codec"));
        }
    }

    /// Its download has ended.
    fn on_codec(&mut self, result: io::Result<()>) {
        self.download = None;
        let texts = &self.setup.texts;
        let text = match result {
            Ok(()) => {
                self.codec = view::Codec::Here;
                if let Some(mine) = &self.mine {
                    tell(&mine.program, &Msg::new().with("do", "codec"));
                }
                texts.t(HAS_CODEC)
            }
            Err(e) => {
                tracing::warn!("no codec: {e}");
                self.codec = view::Codec::Offered;
                let why = match e.kind() {
                    io::ErrorKind::InvalidData => texts.t(WRONG_CODEC),
                    _ => e.to_string(),
                };
                texts.f(NO_CODEC, &[&why])
            }
        };
        self.say(text);
    }

    /// Nothing here could do H.264. Whether Cisco's file may help, which the panel offers from now on.
    fn needs_codec(&mut self) -> bool {
        match &self.setup.codec {
            Some(codec) if self.download.is_some() || !codec.is_there() => {}
            _ => return false,
        }
        if self.download.is_none() {
            self.codec = view::Codec::Offered;
        }
        true
    }

    fn choose(&mut self, name: Option<&str>, talk: Talk) {
        let texts = &self.setup.texts;
        let Some(mine) = &mut self.mine else {
            return talk.done(Err(texts.t(NOT_IN_CALL)));
        };
        let choice = match name {
            None => None,
            Some(name) => {
                let Some(device) = mine
                    .microphones
                    .list
                    .iter()
                    .find(|d| d.name.to_lowercase() == name.to_lowercase())
                else {
                    let why = texts.f(NO_MICROPHONE, &[&texts.t(NOT_FOUND)]);
                    if talk.is_nobody() {
                        self.say(why.clone());
                    }
                    return talk.done(Err(why));
                };
                Some(device.clone())
            }
        };
        let changed =
            mine.microphones.chosen.as_ref().map(|d| &d.id) != choice.as_ref().map(|d| &d.id);
        let label = choice
            .as_ref()
            .map_or_else(|| texts.t(DEFAULT_MIC), |d| d.name.clone());
        mine.microphones.chosen.clone_from(&choice);
        self.setup.microphone.clone_from(&choice);
        (self.report)(CallNews::Keep(choice));
        if changed {
            for old in mine.asked.extract_if(.., |a| a.own == Own::Mic && a.on) {
                old.talk.done(Err(texts.t(CANCELLED)));
            }
        }
        if !mine.mic.wanted || !changed {
            return confirm(&talk, label);
        }
        // The previous input may still be live. Keep the mute button until the program answers.
        mine.switching_mic = true;
        mine.turn(Own::Mic, true);
        mine.asked.push(Asked {
            own: Own::Mic,
            on: true,
            until: Instant::now() + OPEN_AFTER,
            talk,
        });
    }

    fn join(&mut self) {
        if self.mine.is_some() {
            return;
        }
        let program = match (self.setup.program)(Part::Call) {
            Ok(program) => program,
            Err(e) => {
                tracing::warn!("{CALL}: {e}");
                return self.say(missing(&self.setup.texts, &e.to_string()));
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
            .with("name", &self.setup.name)
            .with("preview", self.setup.preview);
        if let Some(places) = &self.setup.windows {
            let texts = &self.setup.texts;
            let hide = "Masquer mon image. Les autres me voient toujours.";
            let windows = Msg::new()
                .with("title", texts.t("Caméras"))
                .with("filming", texts.t("caméra activée"))
                .with("hide", texts.t(hide))
                .with("places", places.to_str());
            join.set("windows", windows);
        }
        join.set("quality", self.setup.limits.message());
        if let Some(path) = self
            .setup
            .codec
            .as_ref()
            .and_then(|codec| codec.file.to_str())
        {
            join.set("codec", path.to_owned());
        }
        if let Some(ip) = direct.and_then(|direct| direct.listen_on) {
            join.set("listen_on", ip.to_string());
        }
        tell(&program, &join);
        let now = Instant::now();
        self.mine = Some(Mine {
            program,
            id: None,
            told: Vec::new(),
            mic: Switch::default(),
            switching_mic: false,
            microphones: Microphones {
                chosen: self.setup.microphone.clone(),
                list: Vec::new(),
            },
            listed: false,
            camera: Switch::default(),
            supports_limits: false,
            supports_volumes: false,
            supports_numbers: false,
            sending: None,
            camera_hint: None,
            has_window: false,
            preview: self.setup.preview,
            asked: Vec::new(),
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
        let Some(mine) = self.mine.take() else { return };
        self.pictures.end();
        for asked in &mine.asked {
            asked.talk.done(Err(self.setup.texts.t(NOT_IN_CALL)));
        }
        if let Some(id) = &mine.id {
            self.post(goodbye(id));
        }
        for person in self.people.values_mut() {
            (person.way, person.talks, person.camera) = (Way::None, false, false);
            person.paused = false;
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
        let from = msg.from_name();
        match (msg.kind(), msg.str("id")) {
            (Some("rs-call-here"), Some(id)) => self.on_here(from, id, msg.flag("asks")),
            (Some("rs-call-gone"), Some(id)) => {
                self.people
                    .retain(|theirs, person| theirs != id || person.name != from);
            }
            (Some("rs-call-relay"), _) if self.host.is_none() => self.use_relay(),
            _ => {}
        }
    }

    fn on_here(&mut self, from: &str, id: &str, asks: bool) {
        let is_me = (self.mine.as_ref()).is_some_and(|mine| mine.id.as_deref() == Some(id));
        let is_known = self.people.get(id).map(|person| person.name == from);
        // Whoever is let into the call has to be somebody whom everybody can see in the room.
        let is_member = self.members.iter().any(|member| member == from);
        if is_me || !is_id(id) || !is_member || is_known == Some(false) {
            return;
        }
        let person = self.people.entry(id.to_owned()).or_insert_with(|| {
            self.met += 1;
            Person {
                n: self.met,
                name: from.to_owned(),
                until: Instant::now(),
                way: Way::None,
                talks: false,
                camera: false,
                paused: false,
            }
        });
        person.until = Instant::now() + FORGOTTEN_AFTER;
        let is_new = is_known.is_none();
        if is_new {
            self.say_soon();
        }
        if let Some(host) = self.host.as_mut().filter(|_| is_new || asks) {
            let earliest = host.said_at.map(|at| at + HERE_AT_MOST);
            host.say_so_at
                .get_or_insert(earliest.unwrap_or_else(Instant::now));
        }
    }

    /// Something from our own end.
    fn on_mine(&mut self, msg: Option<Msg>) {
        let Some(mine) = &mut self.mine else { return };
        let Some(msg) = msg else {
            let why = mine.error.take().unwrap_or_else(|| CALL.to_owned());
            tracing::warn!("the call ended by itself: {why}");
            self.leave();
            return self.say(self.setup.texts.f(STOPPED, &[&why]));
        };
        let error = msg.str("error").map(str::to_owned);
        match msg.str("is") {
            Some("ready") => {
                mine.id = msg.str("id").map(str::to_owned);
                mine.supports_limits = msg.flag("quality");
                mine.supports_volumes = msg.flag("volumes");
                mine.supports_numbers = msg.flag("numbers");
            }
            Some("person") => {
                let id = msg.str("id").unwrap_or_default();
                if let Some(person) = self.people.get_mut(id) {
                    person.talks = msg.flag("talks");
                    person.camera = msg.flag("camera");
                    person.paused = msg.flag("paused");
                    person.way = match msg.str("way") {
                        Some("direct") => Way::Direct,
                        Some("relay") => Way::Relay,
                        _ => Way::None,
                    };
                }
            }
            Some("devices") if msg.str("what") == Some("mic") => {
                let Some(list) = msg.arr("list") else { return };
                mine.listed = true;
                mine.microphones.list = list
                    .iter()
                    .filter_map(Value::as_obj)
                    .filter_map(Input::read)
                    .collect();
            }
            Some("mic") => {
                let on = msg.flag("on");
                let chosen = mine.microphones.chosen.as_ref().map(|d| d.id.as_str());
                if (on || error.is_some()) && msg.str("id") != chosen {
                    return;
                }
                mine.switching_mic = false;
                self.on_turned(Own::Mic, on, error);
            }
            Some("camera") => {
                let (on, paused) = (msg.flag("on"), msg.flag("paused"));
                if !on || paused {
                    mine.sending = None;
                }
                mine.camera_hint = match error.as_deref() {
                    Some("full") if paused => Some(FULL),
                    _ if paused => Some(PAUSED),
                    Some("unseen") => Some(UNSEEN),
                    _ => None,
                };
                // A pause can come many times. The panel shows it as long as it lasts, and that is enough.
                self.on_turned(Own::Camera, on, error.filter(|_| !paused));
            }
            Some("sending") => {
                mine.sending = msg
                    .str("profile")
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned);
            }
            Some("preview") => {
                mine.preview = msg.flag("shown");
                self.setup.preview = mine.preview;
                (self.report)(CallNews::KeepPreview(mine.preview));
            }
            Some("picture") => self.pictures.show(&msg),
            Some("no-picture") => self.pictures.hide(&msg),
            Some("numbers") => {
                let camera = mine.camera.is_on;
                let mut people: Vec<_> = self.people.iter().collect();
                people.sort_by(|(_, a), (_, b)| a.name.cmp(&b.name));
                let people = people.into_iter().map(|(id, person)| Known {
                    id,
                    name: &person.name,
                    way: person.way,
                    camera: person.camera,
                });
                let Some(js) = numbers::for_page(&msg, camera, people) else {
                    return;
                };
                let page = self.setup.page.clone();
                // If this is lost, the next one comes in a second.
                tokio::spawn(async move { page.eval(&js).await });
            }
            Some("pictures") => {
                mine.has_window = msg.flag("shown");
                let text = match error.as_deref() {
                    None => return,
                    Some("no-decoder") if self.needs_codec() => self.setup.texts.t(NEEDS_CODEC),
                    Some("no-decoder") => self.setup.texts.t(NO_DECODER),
                    Some("no-copy") => self.setup.texts.t(NO_COPY),
                    Some(why) => self.setup.texts.f(NO_WINDOW, &[why]),
                };
                self.say(text);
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

    /// It is on or off now, or could not be opened.
    fn on_turned(&mut self, own: Own, on: bool, error: Option<String>) {
        let needs_codec = error.as_deref() == Some("no-encoder") && self.needs_codec();
        let Some(mine) = &mut self.mine else { return };
        mine.switch(own).is_on = on;
        let texts = &self.setup.texts;
        let failed = error.map(|why| {
            tracing::warn!("{CALL}: {own:?}: {}", for_the_log(&why));
            if own == Own::Mic
                && !matches!(why.as_str(), "busy" | "blocked")
                && let Some(device) = &mine.microphones.chosen
            {
                return texts.f(LOST_MIC, &[&device.name]);
            }
            if needs_codec {
                return texts.t(NEEDS_CODEC);
            }
            let why = match why.as_str() {
                "unseen" => return texts.t(UNSEEN),
                "busy" => texts.t(BUSY),
                "missing" => texts.t(NOT_FOUND),
                "blocked" => texts.t(BLOCKED),
                "no-encoder" => texts.t(NO_ENCODER),
                "budget" => texts.t("caméra désactivée ou débit d'envoi insuffisant"),
                _ => why,
            };
            own.unavailable(texts, &why)
        });
        // Something else may have been asked for meanwhile. The answer to that is still to come.
        let is_answered = |asked: &mut Asked| {
            asked.own == own && (asked.on == on || (asked.on && failed.is_some()))
        };
        for asked in mine.asked.extract_if(.., is_answered) {
            match &failed {
                Some(why) if asked.on => asked.talk.done(Err(why.clone())),
                _ => confirm(&asked.talk, self.setup.texts.t(own.is(on))),
            }
        }
        if let Some(why) = failed {
            self.say(why);
        }
    }

    /// Something from the relay for calls.
    fn on_relay(&mut self, msg: Option<Msg>) {
        let Some(host) = &mut self.host else { return };
        let Some(msg) = msg else {
            tracing::warn!("the relay for calls ended by itself");
            host.stop();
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
            times.extend(mine.asked.iter().map(|asked| asked.until));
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
        let mut silent = Vec::new();
        if let Some(mine) = &mut self.mine {
            let texts = &self.setup.texts;
            let is_late = |asked: &mut Asked| asked.until <= now;
            for asked in mine.asked.extract_if(.., is_late).collect::<Vec<_>>() {
                let changing = asked.own == Own::Mic && mine.switching_mic;
                let Switch { is_on, wanted } = *mine.switch(asked.own);
                let is_silent = asked.on && wanted && (!is_on || changing);
                if is_silent {
                    silent.push(asked.own);
                }
                let so = texts.t(asked.own.is(is_on));
                if asked.on && changing {
                    asked.talk.done(Err(texts.t(CANCELLED)));
                } else if is_on == asked.on {
                    confirm(&asked.talk, so);
                } else if is_silent {
                    let why = asked.own.unavailable(texts, &texts.t(NO_ANSWER));
                    asked.talk.done(Err(why));
                } else {
                    asked.talk.done(Err(so));
                }
            }
            // They were told that it is off, so it must not open after all.
            for own in [Own::Mic, Own::Camera] {
                let is_asked = mine.asked.iter().any(|asked| asked.own == own);
                let changing = own == Own::Mic && mine.switching_mic;
                let switch = mine.switch(own);
                if switch.wanted && (!switch.is_on || changing) && !is_asked {
                    mine.turn(own, false);
                } else {
                    silent.retain(|late| *late != own);
                }
            }
        }
        silent.dedup();
        for own in silent {
            tracing::warn!("{CALL}: {own:?}: no answer in {OPEN_AFTER:?}");
            let texts = &self.setup.texts;
            self.say(own.unavailable(texts, &texts.t(NO_ANSWER)));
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
                        host.told = Vec::new();
                    }
                    Err(e) => {
                        tracing::warn!("no relay for calls: {e}");
                        host.not_before = now + AGAIN_AFTER;
                    }
                }
            }
            let me = self.mine.as_ref().and_then(|mine| mine.id.as_ref());
            let callers: Vec<String> = self.people.keys().chain(me).cloned().collect();
            if let Some(program) = host.program.as_ref().filter(|_| callers != host.told) {
                tell(program, &people(&callers));
                host.told = callers;
            }
            if host.is_ready && host.say_so_at.is_some_and(|at| at <= now) {
                (host.said_at, host.say_so_at) = (Some(now), None);
                posts.push(Msg::typed("rs-call-relay"));
            }
        }
        if let Some(mine) = &mut self.mine
            && let Some(id) = &mine.id
        {
            if mine.say_at <= now {
                let mut here = Msg::typed("rs-call-here").with("id", id);
                let next = match mine.has_relay {
                    true => HERE_EVERY,
                    false => {
                        here.set("asks", true);
                        ASK_EVERY
                    }
                };
                (mine.said_at, mine.say_at) = (Some(now), now + next);
                posts.push(here);
            }
            let others = self.people.iter().map(|(id, person)| {
                let volume = self.volumes.get(id).copied().unwrap_or(LOUDEST);
                (id.clone(), one_line(&person.name), volume)
            });
            let others: Vec<_> = others.collect();
            if others != mine.told {
                let ids: Vec<_> = others.iter().map(|(id, ..)| id.clone()).collect();
                let names: Vec<_> = others.iter().map(|(_, name, _)| name.clone()).collect();
                let mut now = people(&ids).with("names", names.as_slice());
                if mine.supports_volumes {
                    let volumes = others.iter().map(|(.., v)| Value::Int(i64::from(*v)));
                    now.set("volumes", Value::Arr(volumes.collect()));
                }
                tell(&mine.program, &now);
                mine.told = others;
            }
        }
        for msg in posts {
            self.post(msg);
        }
    }

    fn view(&self) -> Call {
        let has_volumes = self.hears_volumes();
        let people = self.people.iter().map(|(id, person)| Caller {
            n: person.n,
            volume: has_volumes.then(|| self.volumes.get(id).copied().unwrap_or(LOUDEST)),
            name: person.name.clone(),
            way: person.way,
            talks: person.talks,
            camera: person.camera,
        });
        let mut people: Vec<Caller> = people.collect();
        people.sort_by(|a, b| a.name.cmp(&b.name));
        Call {
            id: self.mine.as_ref().and_then(|mine| mine.id.clone()),
            joined: match &self.mine {
                None => Joined::No,
                Some(mine) if mine.has_relay && mine.id.is_some() => Joined::Yes,
                Some(_) => Joined::Joining,
            },
            mic: self.mine.as_ref().is_some_and(|mine| mine.mic.is_on),
            microphones: self
                .mine
                .as_ref()
                .filter(|mine| mine.listed)
                .map(|mine| Box::new(mine.microphones.clone())),
            camera: self.mine.as_ref().is_some_and(|mine| mine.camera.is_on),
            camera_hint: self.mine.as_ref().and_then(|mine| mine.camera_hint),
            quality: self
                .mine
                .as_ref()
                .filter(|mine| mine.supports_limits)
                .map(|mine| {
                    let mut panel = self.setup.limits.panel(
                        self.people.len(),
                        self.people.values().any(|person| person.paused),
                    );
                    if let Some(profile) = &mine.sending {
                        panel.set("sending", profile);
                    }
                    panel
                }),
            preview: self.mine.as_ref().is_some_and(|mine| mine.preview),
            has_window: self.mine.as_ref().is_some_and(|mine| mine.has_window),
            has_numbers: self.mine.as_ref().is_some_and(|m| m.supports_numbers),
            shows_address: self.setup.direct.is_some() && !self.setup.is_lan,
            codec: self.codec,
            people,
        }
    }
}

impl Host {
    fn stop(&mut self) {
        if self.program.take().is_some() {
            self.not_before = Instant::now() + AGAIN_AFTER;
        }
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
pub fn goodbye(id: &str) -> Msg {
    Msg::typed("rs-call-gone").with("id", id)
}

/// Who is in the call, for a part of the program.
fn people(ids: &[String]) -> Msg {
    Msg::new().with("do", "people").with("list", ids)
}

fn confirm(talk: &Talk, what: String) {
    talk.say(what);
    talk.done(Ok(()));
}

impl Own {
    fn is(self, on: bool) -> &'static str {
        match (self, on) {
            (Self::Mic, true) => "Micro activé.",
            (Self::Mic, false) => "Micro coupé.",
            (Self::Camera, true) => "Caméra activée.",
            (Self::Camera, false) => "Caméra coupée.",
        }
    }

    fn unavailable(self, texts: &Texts, why: &str) -> String {
        match self {
            Self::Mic => texts.f(NO_MICROPHONE, &[why]),
            Self::Camera => texts.f(NO_CAMERA, &[why]),
        }
    }
}

/// Our own words for a reason, or the number of the error. Any other text may name a microphone or a camera.
fn for_the_log(why: &str) -> String {
    if why.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
        return why.to_owned();
    }
    let number = |sign: &str| {
        let (_, rest) = why.rsplit_once(sign)?;
        let is_other = |c: char| c != '-' && !c.is_ascii_hexdigit();
        let number = rest.split(is_other).next()?;
        (!number.is_empty()).then(|| format!("{sign}{number}"))
    };
    let number = number("os error ").or_else(|| number("0x"));
    number.unwrap_or_else(|| "an error without a number".into())
}

impl Mine {
    fn switch(&mut self, own: Own) -> &mut Switch {
        match own {
            Own::Mic => &mut self.mic,
            Own::Camera => &mut self.camera,
        }
    }

    fn turn(&mut self, own: Own, on: bool) {
        self.switch(own).wanted = on;
        if on
            && own == Own::Mic
            && let Some(device) = &self.microphones.chosen
        {
            return tell(
                &self.program,
                &Msg::new()
                    .with("do", "use")
                    .with("what", "mic")
                    .with("id", &device.id),
            );
        }
        let what = match own {
            Own::Mic => "mic",
            Own::Camera => "camera",
        };
        tell(&self.program, &Msg::new().with("do", what).with("on", on));
    }
}

/// Somebody's name in the call: a public key.
fn is_id(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::tests::codec;
    use crate::command::Line;
    use wt_ports::PageError;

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

    struct NoPage;

    #[async_trait::async_trait]
    impl Page for NoPage {
        async fn eval(&self, _: &str) -> Result<Value, PageError> {
            Err(PageError::Detached)
        }
    }

    /// Everything is seen, 426 pixels wide.
    struct OnPage(mpsc::UnboundedSender<String>);

    #[async_trait::async_trait]
    impl Page for OnPage {
        async fn eval(&self, js: &str) -> Result<Value, PageError> {
            let (_, what) = js.split_once(" ? window.__wt.").unwrap();
            let what = what.strip_suffix(" : 0").unwrap();
            let what = what.strip_prefix("cameras.").unwrap_or(what);
            let _ = self.0.send(what.to_owned());
            Ok(match what.starts_with("off") {
                true => Value::Null,
                false => Value::Int(426),
            })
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
            page: Arc::new(NoPage),
            windows: None,
            codec: None,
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
            limits: CallLimits::default(),
            name: "Bea".to_owned(),
            microphone: None,
            preview: true,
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

        async fn starts(&mut self, wanted: Part) -> Fake {
            let (part, fake) = self.started.recv().await.unwrap();
            assert_eq!(part, wanted);
            fake
        }

        /// The answer to come.
        fn mic(&self, on: bool) -> impl Future<Output = Result<String, String>> + use<> {
            self.turns(Own::Mic, on)
        }

        /// The answer to come.
        fn turns(
            &self,
            own: Own,
            on: bool,
        ) -> impl Future<Output = Result<String, String>> + use<> {
            self.asks(move |talk| Order::Turn(own, on, talk))
        }

        /// The answer to come.
        fn asks<F: FnOnce(Talk) -> Order>(
            &self,
            order: F,
        ) -> impl Future<Output = Result<String, String>> + use<F> {
            let (talk, mut lines) = Talk::client();
            self.order(order(talk));
            async move {
                let mut said = String::new();
                loop {
                    match lines.recv().await.unwrap() {
                        Line::Say(text) => said += &text,
                        Line::Done(result) => return result.map(|()| said),
                    }
                }
            }
        }

        /// In the call, with the host's relay, and Ana is too.
        async fn joins(&mut self) -> Fake {
            self.order(Order::Join);
            let mut call = self.starts(Part::Call).await;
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
                    CallNews::Now(_) | CallNews::Keep(_) | CallNews::KeepPreview(_) => {}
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
        let ids: Vec<_> = list
            .iter()
            .map(|(_, c)| format!(r#""{}""#, id(*c)))
            .collect();
        let names: Vec<_> = list
            .iter()
            .map(|(name, _)| format!(r#""{name}""#))
            .collect();
        format!(
            r#"{{"do":"people","list":[{}],"names":[{}]}}"#,
            ids.join(","),
            names.join(",")
        )
    }

    #[tokio::test(start_paused = true)]
    async fn into_the_call_and_out_again() {
        let mut bea = bea(|_| {});
        let answer = bea.mic(true).await;
        assert_eq!(answer.unwrap_err(), "You are not in the call.");
        bea.order(Order::Join);
        let mut call = bea.starts(Part::Call).await;
        let join = r#"{"do":"join","finders":[],"direct":false,"name":"Bea","preview":true,"quality":{"upload":256,"download":256,"height":240,"fps":15,"bitrate":0,"hevc":false,"adaptive":true,"receive":true}}"#;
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

        let answer = bea.mic(true);
        call.is_told(r#"{"do":"mic","on":true}"#).await;
        call.says(r#"{"is":"mic","on":true,"error":null}"#);
        bea.sees(|call| call.mic).await;
        assert_eq!(answer.await.unwrap(), "Microphone on.");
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
        bea.hears("Ana", goodbye(&id('a')));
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
        bea.hears("Carla", goodbye(&id('a')));
        bea.hears_id("Carla", id('c'));
        call.is_told(&people(&[("Ana", 'a'), ("Carla", 'c')])).await;
        bea.hears("Carla", goodbye(&id('c')));
        call.is_told(&people(&[("Ana", 'a')])).await;
    }

    /// The room does not mind that, and neither may keep the other out of the call.
    #[tokio::test(start_paused = true)]
    async fn two_with_the_same_name() {
        let mut bea = bea(|_| {});
        let mut call = bea.joins().await;
        bea.members(&["Ana", "Ana", "Bea"]);
        bea.hears_id("Ana", id('c'));
        call.is_told(&people(&[("Ana", 'a'), ("Ana", 'c')])).await;
        bea.members(&["Ana", "Bea"]);
        bea.hears("Ana", goodbye(&id('a')));
        call.is_told(&people(&[("Ana", 'c')])).await;
    }

    #[tokio::test(start_paused = true)]
    async fn who_is_not_there_any_more() {
        let mut bea = bea(|_| {});
        let mut call = bea.joins().await;
        let start = Instant::now();
        bea.hears_id("Ana", id('a'));
        bea.hears_id("Carla", id('c'));
        call.is_told(&people(&[("Ana", 'a'), ("Carla", 'c')])).await;
        // Carla's connection was gone for a moment.
        bea.members(&["Ana", "Bea"]);
        bea.members(&["Ana", "Bea", "Carla"]);
        bea.hears_id("Carla", id('c'));
        tokio::time::sleep(LEFT_AFTER * 2).await;
        assert!(call.told.is_empty());
        bea.members(&["Ana", "Bea"]);
        call.is_told(&people(&[("Ana", 'a')])).await;
        assert_eq!(start.elapsed(), LEFT_AFTER * 3);
        // Ana's program ended without a word, whatever the others do.
        call.is_told(&people(&[])).await;
        assert_eq!(start.elapsed(), FORGOTTEN_AFTER);
    }

    const READY: &str = r#"{"is":"ready","id":"{}","volumes":true}"#;

    /// `people`, and how loud we hear them.
    fn heard_at(list: &[(&str, char, u8)]) -> String {
        let who: Vec<_> = list.iter().map(|(name, c, _)| (*name, *c)).collect();
        let volumes: Vec<_> = list.iter().map(|(.., v)| v.to_string()).collect();
        let people = people(&who);
        let start = people.strip_suffix('}').unwrap();
        format!(r#"{start},"volumes":[{}]}}"#, volumes.join(","))
    }

    #[tokio::test(start_paused = true)]
    async fn each_has_a_volume_that_outlives_a_lost_connection() {
        let mut bea = bea(|_| {});
        let mut call = bea.joins().await;
        call.says(&READY.replace("{}", &id('b')));
        bea.sees(|call| call.people[0].volume == Some(100)).await;
        bea.hears_id("Carla", id('c'));
        call.is_told(&heard_at(&[("Ana", 'a', 100), ("Carla", 'c', 100)]))
            .await;
        let now = bea.sees(|call| call.people.len() == 2).await;
        assert!(now.people.iter().all(|p| p.volume == Some(100)));
        let carla = now.people[1].n;
        assert_ne!(now.people[0].n, carla);

        bea.order(Order::Volume(carla, 40));
        call.is_told(&heard_at(&[("Ana", 'a', 100), ("Carla", 'c', 40)]))
            .await;
        let now = bea.sees(|call| call.people[1].volume != Some(100)).await;
        let volumes = now.people.iter().map(|p| p.volume);
        assert!(volumes.eq([Some(100), Some(40)]));
        // Nobody has this number.
        bea.order(Order::Volume(carla + 1, 0));

        // Silent, and still seen to talk.
        bea.order(Order::Volume(carla, 0));
        call.is_told(&heard_at(&[("Ana", 'a', 100), ("Carla", 'c', 0)]))
            .await;
        call.says(&format!(
            r#"{{"is":"person","id":"{}","way":"direct","talks":true}}"#,
            id('c')
        ));
        let now = bea.sees(|call| call.people[1].talks).await;
        assert_eq!(now.people[1].volume, Some(0));

        // Carla is away for so long that they are forgotten.
        bea.hears("Carla", goodbye(&id('c')));
        call.is_told(&heard_at(&[("Ana", 'a', 100)])).await;
        bea.hears_id("Carla", id('c'));
        call.is_told(&heard_at(&[("Ana", 'a', 100), ("Carla", 'c', 0)]))
            .await;

        // Then we are.
        bea.order(Order::Leave);
        call.ends().await;
        let now = bea.sees(|call| call.joined == Joined::No).await;
        assert!(now.people.iter().all(|p| p.volume.is_none()));
        bea.order(Order::Join);
        let mut call = bea.starts(Part::Call).await;
        call.told.recv().await.unwrap();
        call.says(&READY.replace("{}", &id('d')));
        call.is_told(&heard_at(&[("Ana", 'a', 100), ("Carla", 'c', 0)]))
            .await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_volume_by_name() {
        let mut bea = bea(|_| {});
        let set =
            |who: &'static str, volume| move |talk| Order::VolumeOf(who.to_owned(), volume, talk);
        let why = bea.asks(set("Ana", 40)).await.unwrap_err();
        assert_eq!(why, "You are not in the call.");
        let mut call = bea.joins().await;
        // An older one does not know about it, and is not told.
        let why = bea.asks(set("Ana", 40)).await.unwrap_err();
        assert!(why.contains("stremiowt-rs-call is too old"), "{why}");
        bea.order(Order::Volume(1, 40));
        bea.hears_id("Carla", id('c'));
        call.is_told(&people(&[("Ana", 'a'), ("Carla", 'c')])).await;
        let now = bea.sees(|call| call.people.len() == 2).await;
        assert!(now.people.iter().all(|p| p.volume.is_none()));

        call.says(&READY.replace("{}", &id('b')));
        bea.sees(|call| call.people[0].volume == Some(100)).await;
        let said = bea.asks(set("ana", 40)).await.unwrap();
        assert_eq!(said, "Volume of Ana: 40 %");
        call.is_told(&heard_at(&[("Ana", 'a', 40), ("Carla", 'c', 100)]))
            .await;
        let why = bea.asks(set("Dora", 40)).await.unwrap_err();
        assert_eq!(why, "“Dora” is not in the call.");
        bea.members(&["Ana", "Ana", "Bea", "Carla"]);
        bea.hears_id("Ana", id('e'));
        call.is_told(&heard_at(&[
            ("Ana", 'a', 40),
            ("Carla", 'c', 100),
            ("Ana", 'e', 100),
        ]))
        .await;
        let why = bea.asks(set("Ana", 0)).await.unwrap_err();
        assert!(why.contains("in the panel"), "{why}");
        bea.asks(set("Carla", 0)).await.unwrap();
        call.is_told(&heard_at(&[
            ("Ana", 'a', 40),
            ("Carla", 'c', 0),
            ("Ana", 'e', 100),
        ]))
        .await;
    }

    const INPUTS: &str = r#"{"is":"devices","what":"mic","list":[{"id":"desk","name":"Desk Mic"},{"id":"usb","name":"Headset"}]}"#;
    const NO_INPUTS: &str = r#"{"is":"devices","what":"mic","list":[]}"#;

    #[tokio::test(start_paused = true)]
    async fn choosing_is_not_unmuting_and_switching_is_not_leaving() {
        let mut bea = bea(|_| {});
        let mut call = bea.joins().await;
        call.says(INPUTS);
        bea.sees(|c| c.microphones.is_some()).await;
        bea.asks(|t| Order::UseMic(Some("desk mic".into()), t))
            .await
            .unwrap();
        assert!(
            bea.asks(Order::Microphones)
                .await
                .unwrap()
                .contains("* Desk Mic")
        );
        assert!(call.told.try_recv().is_err());
        let on = bea.mic(true);
        call.is_told(r#"{"do":"use","what":"mic","id":"desk"}"#)
            .await;
        call.says(r#"{"is":"mic","on":true,"id":"desk"}"#);
        assert_eq!(on.await.unwrap(), "Microphone on.");

        let first = bea.asks(|t| Order::UseMic(None, t));
        call.is_told(r#"{"do":"mic","on":true}"#).await;
        let switch = bea.asks(|t| Order::UseMic(Some("Headset".into()), t));
        call.is_told(r#"{"do":"use","what":"mic","id":"usb"}"#)
            .await;
        assert_eq!(first.await.unwrap_err(), "Microphone change cancelled.");
        let pending = bea
            .sees(|c| {
                c.microphones
                    .as_ref()
                    .is_some_and(|m| m.selected() == Some(2))
            })
            .await;
        assert!(pending.mic);
        call.says(r#"{"is":"mic","on":false,"id":"desk","error":"missing"}"#);
        call.says(r#"{"is":"mic","on":true,"id":"usb"}"#);
        assert_eq!(switch.await.unwrap(), "Microphone on.");
        call.says(r#"{"is":"mic","on":false,"id":"usb","error":"missing"}"#);
        bea.reads("Headset").await;
        call.is_told(r#"{"do":"mic","on":false}"#).await;
        call.says(NO_INPUTS);
        bea.sees(|c| c.microphones.as_ref().is_some_and(|m| m.list.is_empty()))
            .await;
        call.says(INPUTS);
        let now = bea
            .sees(|c| {
                c.microphones
                    .as_ref()
                    .is_some_and(|m| m.selected() == Some(2))
            })
            .await;
        assert!(!now.mic);
        assert!(call.told.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_missing_saved_microphone_is_not_the_system_default() {
        let mut bea = bea(|setup| {
            setup.microphone = Some(Input {
                id: "old".into(),
                name: "Desk Mic".into(),
            })
        });
        let mut call = bea.joins().await;
        call.says(INPUTS);
        bea.sees(|c| c.microphones.is_some()).await;
        let list = bea.asks(Order::Microphones).await.unwrap();
        assert!(
            list.contains("Desk Mic") && list.contains("unavailable") && !list.contains('*'),
            "{list}"
        );
        let on = bea.mic(true);
        call.is_told(r#"{"do":"use","what":"mic","id":"old"}"#)
            .await;
        call.says(r#"{"is":"mic","on":false,"id":"old","error":"missing"}"#);
        assert!(on.await.unwrap_err().contains("microphone is off"));
        call.is_told(r#"{"do":"mic","on":false}"#).await;
        bea.asks(|t| Order::UseMic(None, t)).await.unwrap();
        let on = bea.mic(true);
        call.is_told(r#"{"do":"mic","on":true}"#).await;
        call.says(r#"{"is":"mic","on":true}"#);
        on.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn the_microphone_is_on_when_it_says_so() {
        let (on_line, off_line) = (r#"{"do":"mic","on":true}"#, r#"{"do":"mic","on":false}"#);
        let bea = &mut bea(|_| {});
        let mut call = bea.joins().await;
        assert_eq!(bea.mic(false).await.unwrap(), "Microphone off.");
        let answer = bea.mic(true);
        call.is_told(on_line).await;
        call.says(r#"{"is":"mic","on":false,"error":"in use"}"#);
        assert_eq!(answer.await.unwrap_err(), "No microphone (in use).");
        bea.reads("No microphone (in use)").await;
        call.is_told(off_line).await;

        // Off again before it was open.
        let start = Instant::now();
        let (on, off) = (bea.mic(true), bea.mic(false));
        call.is_told(on_line).await;
        call.is_told(off_line).await;
        call.says(r#"{"is":"mic","on":false,"error":null}"#);
        assert_eq!(off.await.unwrap(), "Microphone off.");
        assert_eq!(on.await.unwrap_err(), "Microphone off.");
        assert_eq!(start.elapsed(), OPEN_AFTER);

        // It takes too long, and then it must not open any more.
        let answer = bea.mic(true);
        call.is_told(on_line).await;
        assert_eq!(answer.await.unwrap_err(), "No microphone (no answer).");
        bea.reads("No microphone (no answer)").await;
        call.is_told(off_line).await;
        // It was open for a moment.
        call.says(r#"{"is":"mic","on":true,"error":null}"#);
        bea.sees(|call| call.mic).await;
        let answer = bea.mic(false);
        call.is_told(off_line).await;
        call.says(r#"{"is":"mic","on":false,"error":null}"#);
        assert_eq!(answer.await.unwrap(), "Microphone off.");

        let answer = bea.mic(true);
        bea.order(Order::Leave);
        assert_eq!(answer.await.unwrap_err(), "You are not in the call.");
    }

    #[test]
    fn the_log_does_not_name_a_device() {
        for (why, logged) in [
            ("no-encoder", "no-encoder"),
            ("device failed: Desk Cam: (os error 32)", "os error 32"),
            (
                "audio: Desk Mic (os error -2004287478)",
                "os error -2004287478",
            ),
            ("activate Desk Cam: 0xC00D36B4", "0xC00D36B4"),
            ("device failed: Desk Cam", "an error without a number"),
        ] {
            assert_eq!(for_the_log(why), logged);
        }
    }

    /// Ana's computer opened the room. She is not in the call herself.
    #[tokio::test(start_paused = true)]
    async fn the_relay_of_the_host() {
        let config = wt_relay::RelayConfig {
            port: 0,
            ..Default::default()
        };
        let ours = Arc::new(Relay::start(config).await.unwrap());
        let mut ana = bea(|setup| setup.relay = Some(ours));
        ana.hears_id("Carla", id('c'));
        let mut relay = ana.starts(Part::Relay).await;
        relay.is_told(r#"{"token":"A1B2C3"}"#).await;
        relay
            .is_told(&format!(r#"{{"do":"people","list":["{}"]}}"#, id('c')))
            .await;
        relay.says(r#"{"is":"relay","port":1}"#);
        ana.posts("rs-call-relay").await;

        // Carla did not hear that, and asks. However often, it is not said all the time.
        let start = Instant::now();
        let here = Msg::typed("rs-call-here").with("id", id('c'));
        for _ in 0..5 {
            ana.hears("Carla", here.clone().with("asks", true));
        }
        ana.posts("rs-call-relay").await;
        assert_eq!(start.elapsed(), HERE_AT_MOST);

        // Carla comes and goes. One relay may still be ending, but there are never more.
        for _ in 0..3 {
            ana.hears("Carla", goodbye(&id('c')));
            relay.ends().await;
            let start = Instant::now();
            ana.hears_id("Carla", id('c'));
            relay = ana.starts(Part::Relay).await;
            assert_eq!(start.elapsed(), AGAIN_AFTER);
            relay.told.recv().await.unwrap();
            relay
                .is_told(&format!(r#"{{"do":"people","list":["{}"]}}"#, id('c')))
                .await;
        }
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
        let answer = bea.asks(Order::Cameras);
        call.is_told(r#"{"do":"pictures"}"#).await;
        call.says(r#"{"is":"pictures","shown":true,"error":null}"#);
        assert!(!bea.sees(|call| call.has_window).await.camera);
        assert_eq!(answer.await.unwrap(), "");
        // The microphone has nothing to do with it.
        let mic = bea.mic(true);
        call.is_told(r#"{"do":"mic","on":true}"#).await;
        let answer = bea.turns(Own::Camera, true);
        call.is_told(r#"{"do":"camera","on":true}"#).await;
        call.says(r#"{"is":"camera","on":false,"error":"busy"}"#);
        assert_eq!(
            answer.await.unwrap_err(),
            "No camera (another program is using it)."
        );
        bea.reads("No camera (another program").await;
        call.is_told(r#"{"do":"camera","on":false}"#).await;
        let answer = bea.turns(Own::Camera, true);
        call.is_told(r#"{"do":"camera","on":true}"#).await;
        call.says(r#"{"is":"camera","on":true,"error":null}"#);
        bea.sees(|call| call.camera).await;
        assert_eq!(answer.await.unwrap(), "Camera on.");
        // It goes off by itself when the limits are set too low for any picture.
        call.says(r#"{"is":"camera","on":false,"error":"budget"}"#);
        bea.reads("upload target too low").await;
        call.is_told(r#"{"do":"camera","on":false}"#).await;
        let answer = bea.turns(Own::Camera, true);
        call.is_told(r#"{"do":"camera","on":true}"#).await;
        call.says(r#"{"is":"camera","on":true,"error":null}"#);
        bea.sees(|call| call.camera).await;
        assert_eq!(answer.await.unwrap(), "Camera on.");
        let answer = bea.asks(|talk| Order::Preview(false, talk));
        call.is_told(r#"{"do":"preview","shown":false}"#).await;
        call.says(r#"{"is":"preview","shown":false}"#);
        assert!(bea.sees(|call| !call.preview).await.camera);
        answer.await.unwrap();
        assert_eq!(mic.await.unwrap_err(), "No microphone (no answer).");
        bea.reads("No microphone (no answer)").await;
        call.is_told(r#"{"do":"mic","on":false}"#).await;
        // Nor may the camera fail in silence.
        let answer = bea.turns(Own::Camera, false);
        call.is_told(r#"{"do":"camera","on":false}"#).await;
        call.says(r#"{"is":"camera","on":false,"error":null}"#);
        assert_eq!(answer.await.unwrap(), "Camera off.");
        let answer = bea.turns(Own::Camera, true);
        call.is_told(r#"{"do":"camera","on":true}"#).await;
        assert_eq!(answer.await.unwrap_err(), "No camera (no answer).");
        bea.reads("No camera (no answer)").await;
        call.is_told(r#"{"do":"camera","on":false}"#).await;
        let answer = bea.turns(Own::Camera, true);
        call.is_told(r#"{"do":"camera","on":true}"#).await;
        call.says(r#"{"is":"camera","on":false,"error":"unseen"}"#);
        let why = "Your camera is off. Its picture is shown in Stremio, so open Stremio's window first, and then turn the camera on.";
        assert_eq!(answer.await.unwrap_err(), why);
        bea.reads(why).await;
        // The panel says it for as long as it is so.
        bea.sees(|call| call.camera_hint == Some(UNSEEN)).await;
        call.is_told(r#"{"do":"camera","on":false}"#).await;
        let answer = bea.turns(Own::Camera, true);
        call.is_told(r#"{"do":"camera","on":true}"#).await;
        call.says(r#"{"is":"camera","on":true,"error":null}"#);
        assert!(bea.sees(|call| call.camera).await.camera_hint.is_none());
        assert_eq!(answer.await.unwrap(), "Camera on.");
        // It waits for the connection, and comes back by itself.
        call.says(r#"{"is":"camera","on":true,"paused":true,"error":"full"}"#);
        assert!(bea.sees(|call| call.camera_hint == Some(FULL)).await.camera);
        call.says(r#"{"is":"camera","on":true,"error":null}"#);
        assert!(bea.sees(|call| call.camera_hint.is_none()).await.camera);
        // It waits for Stremio, and it can be turned off meanwhile.
        call.says(r#"{"is":"camera","on":true,"paused":true,"error":null}"#);
        assert!(
            bea.sees(|call| call.camera_hint == Some(PAUSED))
                .await
                .camera
        );
        let answer = bea.turns(Own::Camera, false);
        call.is_told(r#"{"do":"camera","on":false}"#).await;
        call.says(r#"{"is":"camera","on":false,"error":null}"#);
        assert!(bea.sees(|call| !call.camera).await.camera_hint.is_none());
        assert_eq!(answer.await.unwrap(), "Camera off.");
        call.says(r#"{"is":"pictures","shown":false,"error":"no-decoder"}"#);
        bea.reads("no H.264 decoder available").await;
        call.says(r#"{"is":"pictures","shown":false,"error":"no-copy"}"#);
        bea.reads("the graphics card does not hand over").await;
        bea.order(Order::Leave);
        let now = bea.sees(|call| call.joined == Joined::No).await;
        assert!(!now.camera && !now.has_window && !now.people[0].camera);
    }

    /// Whatever happens to the codec, the call goes on.
    #[tokio::test]
    async fn cameras_with_ciscos_codec() {
        const NO_ENCODER: &str = r#"{"is":"camera","on":false,"error":"no-encoder"}"#;
        const NO_DECODER: &str = r#"{"is":"pictures","shown":false,"error":"no-decoder"}"#;
        let folder = tempfile::tempdir().unwrap();
        let wrong = codec(folder.path(), "another codec").await;
        let file = wrong.file.clone();
        let mut bea = bea(|setup| setup.codec = Some(wrong));
        let mut call = bea.joins().await;
        let says = |bea: &Bea, on| bea.order(Order::Codec(on, Talk::nobody()));

        // Somebody asks to see the others, and then does not want to download anything.
        call.says(NO_DECODER);
        bea.reads("need a video codec").await;
        bea.sees(|call| call.codec == view::Codec::Offered).await;
        says(&bea, false);
        bea.sees(|call| call.codec == view::Codec::Quiet).await;
        call.is_told(r#"{"do":"codec"}"#).await;

        let answer = bea.turns(Own::Camera, true);
        call.is_told(r#"{"do":"camera","on":true}"#).await;
        call.says(NO_ENCODER);
        assert!(answer.await.unwrap_err().contains("need a video codec"));
        call.is_told(r#"{"do":"camera","on":false}"#).await;
        says(&bea, true);
        bea.sees(|call| call.codec == view::Codec::Loading).await;
        bea.reads("not the expected file").await;
        bea.sees(|call| call.codec == view::Codec::Offered).await;
        // Nobody answers there any more.
        says(&bea, true);
        bea.reads("could not be downloaded").await;
        assert!(!file.exists() && call.told.is_empty());

        // The next time it is there.
        let right = codec(folder.path(), "a codec").await;
        let mut bea = self::bea(|setup| setup.codec = Some(right));
        let mut call = bea.joins().await;
        says(&bea, true);
        call.is_told(r#"{"do":"codec"}"#).await;
        bea.reads("video codec is here").await;
        bea.sees(|call| call.codec == view::Codec::Here).await;
        // It does not help here, so it is not offered again.
        call.says(NO_DECODER);
        bea.reads("no H.264 decoder available").await;
        says(&bea, false);
        bea.sees(|call| call.codec == view::Codec::Quiet).await;
        assert!(!file.exists());
    }

    /// Only when the page asks, and without anybody's name in the call.
    #[tokio::test(start_paused = true)]
    async fn numbers_go_to_the_page() {
        let (send, mut page) = mpsc::unbounded_channel();
        let mut bea = bea(|setup| setup.page = Arc::new(OnPage(send)));
        let mut call = bea.joins().await;
        // An older one is not asked: the next it hears is something else.
        bea.order(Order::Numbers);
        bea.order(Order::CloseCamera(1));
        call.is_told(r#"{"do":"close","of":1}"#).await;

        let ready = READY
            .replace("{}", &id('b'))
            .replace('}', r#","numbers":true}"#);
        call.says(&ready);
        bea.sees(|call| call.has_numbers).await;
        call.says(&format!(
            r#"{{"is":"person","id":"{}","way":"direct","talks":false,"camera":true}}"#,
            id('a')
        ));
        bea.sees(|call| call.people[0].camera).await;
        bea.order(Order::Numbers);
        call.is_told(r#"{"do":"numbers"}"#).await;
        let picture = r#"{"width":430,"height":242,"fps":15,"hevc":false}"#;
        call.says(&format!(
            r#"{{"is":"numbers","up":118,"down":null,"camera":[],"people":[{{"id":"{}","down":95,"rtt":23,"picture":{picture}}}]}}"#,
            id('a')
        ));
        assert_eq!(
            page.recv().await.unwrap(),
            format!(
                r#"stats.show({{"on":false,"people":[{{"name":"Ana","way":"direct","camera":true,"down":95,"rtt":23,"picture":{picture}}}],"up":118,"down":null,"camera":[]}})"#
            )
        );
        // Somebody who came after it was measured.
        call.says(r#"{"is":"numbers","up":118,"down":95,"camera":[],"people":[]}"#);
        let said = page.recv().await.unwrap();
        assert!(said.contains(r#""camera":true,"down":null,"rtt":null,"picture":null}"#));
    }

    #[tokio::test(start_paused = true)]
    async fn pictures_go_to_the_page() {
        let (send, mut page) = mpsc::unbounded_channel();
        let mut bea = bea(|setup| (setup.page, setup.preview) = (Arc::new(OnPage(send)), false));
        let mut call = bea.joins().await;
        call.says(r#"{"is":"picture","id":7,"of":1,"name":"A\"na","jpeg":"/9j="}"#);
        assert_eq!(page.recv().await.unwrap(), r#"draw(1,"A\u0022na","/9j=")"#);
        call.is_told(r#"{"do":"drawn","id":7,"width":426}"#).await;
        call.says(r#"{"is":"picture","id":8,"of":0,"name":"Bea"}"#);
        assert_eq!(page.recv().await.unwrap(), "hidden()");
        call.is_told(r#"{"do":"drawn","id":8,"width":426}"#).await;
        bea.order(Order::CloseCamera(1));
        call.is_told(r#"{"do":"close","of":1}"#).await;
        call.says(r#"{"is":"no-picture","of":1}"#);
        assert_eq!(page.recv().await.unwrap(), "off(1)");
        bea.order(Order::Leave);
        bea.posts("rs-call-gone").await;
        assert_eq!(page.recv().await.unwrap(), "off()");

        // And when the room is left with the call in it. Ana is still there.
        bea.order(Order::Join);
        let call = bea.starts(Part::Call).await;
        call.says(r#"{"is":"picture","id":1,"of":1,"name":"Ana","jpeg":"/9j="}"#);
        assert!(page.recv().await.unwrap().starts_with("draw(1"));
        drop(bea);
        assert_eq!(page.recv().await.unwrap(), "off()");
    }

    #[tokio::test(start_paused = true)]
    async fn the_way_back_to_windows() {
        let mut bea = bea(|setup| setup.windows = Some("places.json".into()));
        bea.order(Order::Join);
        let mut call = bea.starts(Part::Call).await;
        let join = call.told.recv().await.unwrap();
        assert!(
            join.contains(r#""windows":{"title":"Cameras","filming":"#),
            "{join}"
        );
        assert!(join.contains(r#""places":"places.json"}"#), "{join}");
        call.says(r#"{"is":"pictures","shown":false,"error":"no screen"}"#);
        bea.reads("(no screen)").await;
    }

    #[tokio::test(start_paused = true)]
    async fn nobody_has_a_relay() {
        let mut bea = bea(|_| {});
        bea.order(Order::Join);
        let mut call = bea.starts(Part::Call).await;
        let start = Instant::now();
        call.told.recv().await.unwrap();
        call.says(&format!(r#"{{"is":"ready","id":"{}"}}"#, id('b')));
        // Bea asks for it, now and then.
        for _ in 0..3 {
            bea.posts("rs-call-here").await;
        }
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
            let mut call = bea.starts(Part::Call).await;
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
