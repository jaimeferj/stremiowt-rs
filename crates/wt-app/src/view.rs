//! What there is to see at one moment. The panel, the tray and `status` are drawn from this and nothing else.
//!
//! Two questions are kept apart although today they have the same answer (`docs/VERTICALS.md`): the host's rights come
//! from [`RoomState::is_host`], and the invite and the tunnel's news from [`Hosted`], which is there when the room's
//! relay runs here and we have joined it.

use wt_i18n::Texts;
use wt_invite::lookup;
use wt_ports::RoomState;
use wt_protocol::{Msg, Value};

use crate::call::LOUDEST;

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub name: String,
    /// No direct connections, from the next room on.
    pub always_tunnel: bool,
    pub stremio: StremioIs,
    pub place: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StremioIs {
    /// The one from last time is still open, and ours starts once it is closed.
    Waiting,
    Starting,
    Open,
    Closed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// In no room.
    Start(Start),
    /// A room is being opened or looked up. What it is busy with.
    Opening(String),
    Room(Box<Room>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Start {
    /// Why the last room did not work out.
    pub error: Option<String>,
    /// Put into the field for the code, so that trying again is one click.
    pub invite: String,
    /// A link was clicked, and this is the question whether to join the room of `invite`. Anybody can make a link. Each
    /// question has another number, never 0, and the panel opens for each once.
    pub asks: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub state: RoomState,
    pub hosted: Option<Hosted>,
    /// Whether the relay and its guests can connect directly, and then see each other's IP address.
    pub direct: bool,
    /// `None` if this room can have no call.
    pub call: Option<Call>,
}

/// The call of the people in the room. `call.rs` says what is in here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Call {
    /// Whether we are in it.
    pub joined: Joined,
    /// Our name there, once the others may know it.
    pub id: Option<String>,
    /// Whether the others can hear us.
    pub mic: bool,
    pub microphones: Option<Box<Microphones>>,
    /// Whether the others can see us.
    pub camera: bool,
    /// Why they cannot, if it is because of Stremio.
    pub camera_hint: Option<&'static str>,
    pub quality: Option<Msg>,
    /// Whether we see ourselves when the camera is on.
    pub preview: bool,
    /// Whether all the other cameras are shown.
    pub has_window: bool,
    /// Whether everybody in the call can see each other's IP address.
    pub shows_address: bool,
    /// Whether our end of it can say what is measured.
    pub has_numbers: bool,
    pub codec: Codec,
    /// Everybody else in it.
    pub people: Vec<Caller>,
}

/// Cisco's codec, on Linux. What the panel shows of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Codec {
    /// Nobody needed it, or they said no.
    #[default]
    Quiet,
    /// The cameras need it. Nothing is downloaded before the person says yes.
    Offered,
    Loading,
    /// The person can remove it.
    Here,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Joined {
    #[default]
    No,
    /// On our way in.
    Joining,
    Yes,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Caller {
    /// Which one on the page. Two may have the same name.
    pub n: i64,
    /// How loud we hear them, in percent. `None` if that cannot be changed.
    pub volume: Option<u8>,
    pub name: String,
    pub way: Way,
    pub talks: bool,
    pub camera: bool,
}

/// How we are connected to somebody in the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Not yet, or not at the moment.
    None,
    Direct,
    /// Through the computer that opened the room.
    Relay,
}

impl Way {
    pub fn word(self) -> Option<&'static str> {
        match self {
            Way::None => None,
            Way::Direct => Some("direct"),
            Way::Relay => Some("relay"),
        }
    }
}

/// The room's relay runs here, so the invite is ours to give.
#[derive(Clone, Debug, PartialEq)]
pub struct Hosted {
    /// `WT-…`
    pub invite: String,
    pub short: Short,
    /// A page that explains everything to a friend, if one is configured, with the invite in it.
    pub page: Option<String>,
    pub lan: bool,
    pub friends: Friends,
}

/// The characters that stand for the invite.
#[derive(Clone, Debug, PartialEq)]
pub enum Short {
    /// There are none, and none are awaited.
    None,
    /// The lookup has not answered yet, or somebody else has taken our place there.
    NotYet,
    /// They lead to this room.
    Code(String),
    /// From a server like the original's, which only knows the address.
    ForTheAddress(String),
}

/// Whether friends can get in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Friends {
    NotYet,
    Welcome,
    /// The tunnel is gone.
    Lost,
    /// There never was a tunnel, so the invite has no address, and only our own program can use it.
    OnlyDirect,
}

impl Friends {
    pub fn text(self, direct: bool) -> &'static str {
        match (self, direct) {
            (Friends::NotYet, false) => NOT_YET,
            (Friends::NotYet, true) => NOT_YET_FOR_ALL,
            (Friends::Welcome, _) => WELCOME,
            (Friends::Lost, false) => LOST,
            (Friends::Lost, true) => LOST_FOR_SOME,
            (Friends::OnlyDirect, _) => ONLY_DIRECT,
        }
    }
}

impl Hosted {
    /// The one to give to a friend.
    pub fn code(&self) -> &str {
        self.short().unwrap_or(&self.invite)
    }

    pub fn short(&self) -> Option<&str> {
        match &self.short {
            Short::Code(code) => Some(code),
            // Worth nothing once the address leads nowhere.
            Short::ForTheAddress(code) if self.friends != Friends::Lost => Some(code),
            _ => None,
        }
    }

    pub fn link(&self) -> String {
        match (&self.page, &self.short) {
            (Some(page), _) => page.clone(),
            (None, Short::Code(code)) => lookup::link(code),
            // The others need the same server.
            (None, _) => lookup::link(&self.invite),
        }
    }

    /// The link, unless it only says the long code again.
    pub fn short_link(&self) -> Option<String> {
        let is_long = self.page.is_none() && !matches!(self.short, Short::Code(_));
        (!is_long).then(|| self.link())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub id: String,
    pub name: String,
}

impl Input {
    pub fn read(msg: &Msg) -> Option<Self> {
        let id = msg.str("id")?.to_owned();
        let name = one_line(msg.str("name")?.trim());
        (!id.is_empty() && !name.is_empty()).then_some(Self { id, name })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Microphones {
    pub list: Vec<Input>,
    pub chosen: Option<Input>,
}

pub const DEFAULT_MIC: &str = "Micro par défaut du système";
pub const LOST_MIC: &str = "« {0} » est indisponible. Le micro est coupé. Vérifie le branchement ou choisis un autre micro.";

impl Microphones {
    pub fn selected(&self) -> Option<usize> {
        match &self.chosen {
            None => Some(0),
            Some(mic) => self.list.iter().position(|d| d.id == mic.id).map(|i| i + 1),
        }
    }

    pub fn names(&self, texts: &Texts) -> Vec<String> {
        std::iter::once(texts.t(DEFAULT_MIC))
            .chain(self.list.iter().map(|d| d.name.clone()))
            .collect()
    }

    pub fn missing(&self, texts: &Texts) -> Option<String> {
        self.chosen
            .as_ref()
            .filter(|_| self.selected().is_none())
            .map(|d| texts.f(LOST_MIC, &[&d.name]))
    }
}

impl Call {
    /// What somebody should know before they join.
    pub fn hints(&self, texts: &Texts) -> Vec<String> {
        let address = self
            .shows_address
            .then(|| texts.f(CALL_ADDRESSES, &[&texts.t(ALWAYS_TUNNEL)]));
        let mut hints = vec![texts.t(CALL_MIC_IS_OFF), texts.t(CALL_HEADPHONES)];
        hints.extend(address);
        hints
    }

    /// Whether there is something to see that is not shown.
    pub fn has_hidden_cameras(&self) -> bool {
        self.quality
            .as_ref()
            .is_none_or(|quality| quality.flag("receive"))
            && (!self.has_window
                || self
                    .quality
                    .as_ref()
                    .is_some_and(|quality| quality.flag("paused")))
            && self.people.iter().any(|who| who.camera)
    }

    fn panel(&self, texts: &Texts) -> Msg {
        let people = self.people.iter().map(|who| {
            let person = Msg::new().with("name", &who.name);
            // Whoever is not in the call is connected to nobody.
            let is_lost = self.joined == Joined::Yes && who.way == Way::None;
            let person = person.with("lost", is_lost).with("talks", who.talks);
            let mut person = person.with("camera", who.camera);
            if let Some(volume) = who.volume {
                person.set("n", who.n);
                person.set("volume", i64::from(volume));
            }
            Value::Obj(person)
        });
        let mut call = Msg::new()
            .with("joined", self.joined.word())
            .with("mic", self.mic)
            .with("preview", self.preview)
            .with("camera", self.camera)
            .with("cameraHint", self.camera_hint.map(|hint| texts.t(hint)))
            .with("hiddenCameras", self.has_hidden_cameras())
            .with("people", Value::Arr(people.collect()));
        if let Some(quality) = &self.quality {
            call.set("quality", quality.clone());
        }
        if self.has_numbers {
            call.set("numbers", true);
        }
        if let Some(codec) = self.codec.word() {
            call.set("codec", codec);
        }
        if let Some(mics) = &self.microphones {
            // Names only. A device identifier may contain a serial number, which the page does not need.
            call.set("microphones", mics.names(texts).as_slice());
            call.set("selectedMic", mics.selected());
            call.set("missingMic", mics.missing(texts));
        }
        match self.joined {
            Joined::No => call.with("hint", self.hints(texts).join(" ")),
            _ => call,
        }
    }

    /// For a person at a terminal. Nothing while nobody calls.
    fn status(&self, texts: &Texts) -> Option<String> {
        let mut people: Vec<String> = (self.people.iter())
            .map(|who| match who.volume {
                Some(volume) if volume < LOUDEST => format!("{} ({volume} %)", one_line(&who.name)),
                _ => one_line(&who.name),
            })
            .collect();
        let me = match (self.joined, self.mic) {
            (Joined::No, _) if people.is_empty() => return None,
            (Joined::No, _) => texts.t("tu n'y es pas"),
            (Joined::Joining, _) => texts.t("toi, en cours de connexion"),
            (Joined::Yes, true) => texts.t("toi, micro activé"),
            (Joined::Yes, false) => texts.t("toi, micro coupé"),
        };
        people.push(me);
        let is_on = self.camera && self.camera_hint.is_none();
        people.extend(is_on.then(|| texts.t("caméra activée")));
        Some(format!("{}: {}", texts.t("Appel vocal"), people.join(", ")))
    }
}

impl Codec {
    fn word(self) -> Option<&'static str> {
        match self {
            Self::Quiet => None,
            Self::Offered => Some("offered"),
            Self::Loading => Some("loading"),
            Self::Here => Some("here"),
        }
    }
}

impl Joined {
    fn word(self) -> &'static str {
        match self {
            Joined::No => "no",
            Joined::Joining => "joining",
            Joined::Yes => "yes",
        }
    }
}

impl Room {
    /// Whether friends can get in. `None` if the invite is not ours to give.
    fn friends(&self, texts: &Texts) -> Option<String> {
        let hosted = self.hosted.as_ref()?;
        Some(texts.t(match hosted.friends {
            Friends::Welcome if hosted.lan => "Mode réseau local uniquement.",
            friends => friends.text(self.direct),
        }))
    }

    /// Who sees whose IP address.
    fn addresses(&self, texts: &Texts) -> Option<String> {
        (self.direct).then(|| texts.f(ADDRESSES, &[&texts.t(ALWAYS_TUNNEL)]))
    }

    /// What the panel says about the room. That friends can get in needs no words there.
    fn notice(&self, texts: &Texts) -> Option<String> {
        let all_is_well = |hosted: &Hosted| hosted.friends == Friends::Welcome && !hosted.lan;
        let friends = match &self.hosted {
            Some(hosted) if !all_is_well(hosted) => self.friends(texts),
            _ => None,
        };
        let stays = self.stays_here().map(|notice| texts.t(notice));
        let all = [stays, friends, self.addresses(texts)];
        let all: Vec<String> = all.into_iter().flatten().collect();
        (!all.is_empty()).then(|| all.join(" "))
    }

    /// The invite, if it is ours to give, and what is to be known about the room.
    pub fn lines(&self, texts: &Texts) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(hosted) = &self.hosted {
            let name = texts.t("Code d'invitation");
            if let Some(short) = hosted.short() {
                lines.push(format!("{name}: {short}"));
            }
            lines.push(format!("{name}: {}", hosted.invite));
            lines.extend(hosted.short_link());
        }
        lines.extend(self.friends(texts));
        lines.extend(self.addresses(texts));
        lines
    }
}

impl Room {
    /// The role can move to someone else, and the room stays with us.
    fn stays_here(&self) -> Option<&'static str> {
        (self.hosted.is_some() && !self.state.is_host).then_some(STAYS_HERE)
    }

    /// Who the host is unless it is us, and whether that is about to change.
    fn role(&self, texts: &Texts) -> Vec<String> {
        let Some(role) = &self.state.role else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        if !self.state.is_host {
            lines.push(texts.f(IS_HOST, &[&one_line(&role.host)]));
        }
        if role.asks_me && role.yes {
            lines.push(texts.t(SOON_HOST));
        } else if role.asks_me {
            lines.push(texts.f(ASKS_YOU, &[&one_line(&role.host)]));
        }
        if let Some(asked) = &role.asked {
            let text = if role.yes { SAID_YES } else { NO_ANSWER_YET };
            lines.push(texts.f(text, &[&one_line(asked)]));
        }
        lines
    }
}

/// For whoever is not looking at the panel.
pub const ANSWER_THERE: &str =
    "Un lien demande à rejoindre un salon : réponds dans le panneau Watch Together de Stremio.";
pub const NO_SHORT_CODE: &str =
    "Pas encore de code court. En attendant, le lien et le code long marchent aussi.";
pub const NOT_YET: &str = "Tes amis ne peuvent pas encore entrer : l'adresse du salon se met en place. Ça peut prendre quelques minutes.";
pub const WELCOME: &str = "Tes amis peuvent entrer.";
/// For whoever opened the room, while someone else is the host.
pub const STAYS_HERE: &str =
    "Le salon s'arrête si tu le quittes, même si quelqu'un d'autre est l'hôte.";
pub const LOST: &str = "L'accès Internet du salon s'est arrêté : plus personne ne peut entrer. Quitte le salon et ouvres-en un autre.";

// With direct connections it matters which program a friend has: ours is stremiowt-rs, and the original StremioWT. They
// are not promised to work: some networks allow none.
pub const NOT_YET_FOR_ALL: &str = "Tes amis qui ont stremiowt-rs peuvent déjà essayer d'entrer. Pour ceux qui ont StremioWT, l'adresse du salon se met en place : ça peut prendre quelques minutes.";
pub const LOST_FOR_SOME: &str = "L'accès Internet du salon s'est arrêté : seuls tes amis qui ont stremiowt-rs peuvent encore essayer d'entrer. Pour les autres, quitte le salon et ouvres-en un autre.";
pub const ONLY_DIRECT: &str = "L'accès Internet du salon n'a pas pu s'ouvrir : cette invitation ne marche que pour tes amis qui ont stremiowt-rs, pas StremioWT. Pour les autres, quitte le salon et ouvres-en un autre.";

/// `{0}` is [`ALWAYS_TUNNEL`].
pub const ADDRESSES: &str = "Les connexions directes sont activées : celui qui a ouvert le salon et chacun de ses amis peuvent voir l'adresse IP l'un de l'autre. Pour cacher la tienne quand tu ouvres un salon, coche d'abord « {0} » dans le menu de l'icône.";
const CALL_ADDRESSES: &str = "Les personnes dans l'appel peuvent voir l'adresse IP l'une de l'autre. Pour cacher la tienne, coche « {0} » dans le menu de l'icône avant d'entrer dans un salon.";
const CALL_MIC_IS_OFF: &str =
    "Ton micro et ta caméra restent coupés jusqu'à ce que tu les actives.";
const CALL_HEADPHONES: &str = "Avec un casque, les autres n'entendent pas ton film.";
pub const ALWAYS_TUNNEL: &str = "Toujours passer par le tunnel";

// Passing the host. `{0}` is a name.
pub const IS_HOST: &str = "{0} est l'hôte maintenant.";
pub const ASKS_YOU: &str = "{0} te propose de devenir l'hôte.";
pub const SOON_HOST: &str = "Tu deviens l'hôte dès que plus rien d'autre n'est en cours.";
pub const NO_ANSWER_YET: &str = "En attente de la réponse de {0}…";
pub const SAID_YES: &str =
    "{0} a dit oui : le changement se fait dès que plus rien d'autre n'est en cours.";
pub const WHO_CAN: &str =
    "Pour devenir l'hôte, il faut avoir stremiowt-rs, et un nom que personne d'autre n'a ici.";

impl View {
    pub fn room(&self) -> Option<&Room> {
        match &self.place {
            Place::Room(room) => Some(room),
            _ => None,
        }
    }

    /// For `window.__wt.panel`, without `open`.
    pub fn panel(&self, texts: &Texts) -> Msg {
        let state = Msg::new().with("name", &self.name);
        match &self.place {
            Place::Start(start) => state
                .with("mode", "idle")
                .with("message", start.error.as_deref().unwrap_or(""))
                .with("error", start.error.is_some())
                .with("invite", &start.invite)
                .with("asks", start.asks.is_some()),
            Place::Opening(message) => state
                .with("mode", "busy")
                .with("message", message)
                .with("error", false),
            Place::Room(room) => {
                let members: Vec<String> = room
                    .state
                    .members
                    .iter()
                    .map(|who| who.clone() + &shell_note(&room.state, who))
                    .collect();
                let mut state = state
                    .with("mode", "room")
                    .with("room", &room.state.room)
                    .with("host", room.state.is_host)
                    .with("connected", room.state.connected)
                    .with("admin", room.state.admin)
                    .with("members", members)
                    // As they are, unlike in `members`.
                    .with("loading", room.state.loading.as_slice())
                    .with("notWaited", room.state.not_waited.as_slice())
                    .with("names", room.state.members.as_slice());
                if let Some(role) = &room.state.role {
                    state = state
                        .with("hostName", role.host.as_str())
                        .with("asksMe", role.asks_me)
                        .with("canHost", role.can.as_slice())
                        .with("asked", role.asked.clone())
                        .with("yes", role.yes);
                }
                if let Some(hosted) = &room.hosted {
                    state.set("code", hosted.code());
                    state.set("longCode", hosted.invite.as_str());
                    state.set("link", hosted.link());
                    state.set("hasPage", hosted.page.is_some());
                    if hosted.short == Short::NotYet {
                        state.set("codeNote", texts.t(NO_SHORT_CODE));
                    }
                }
                if let Some(notice) = room.notice(texts) {
                    state.set("notice", notice);
                }
                if let Some(call) = &room.call {
                    state.set("call", call.panel(texts));
                }
                state
            }
        }
    }

    /// For a person at a terminal.
    pub fn status(&self, texts: &Texts) -> Vec<String> {
        let mut lines = Vec::new();
        match &self.place {
            Place::Start(start) => {
                lines.push(texts.t("Aucun salon en cours."));
                lines.extend(start.error.clone());
                lines.extend(start.asks.map(|_| texts.t(ANSWER_THERE)));
            }
            Place::Opening(message) => lines.push(message.clone()),
            Place::Room(room) => {
                let state = &room.state;
                lines.push(room_line(room, texts));
                lines.extend(room.role(texts));
                let people: Vec<String> = state
                    .members
                    .iter()
                    .map(|who| {
                        let shown = one_line(who);
                        // Texts of the original for a list, with blanks in front.
                        let note = if state.not_waited.contains(who) {
                            texts.t("   ⏩ on ne l'attend pas")
                        } else if state.loading.contains(who) {
                            texts.t("   ⏳ chargement…")
                        } else {
                            return shown;
                        };
                        format!("{shown} ({})", note.trim())
                    })
                    .collect();
                lines.push(format!(
                    "{}: {}",
                    texts.t("Participants"),
                    people.join(", ")
                ));
                let on = texts.t(if state.admin { "Oui" } else { "Non" });
                lines.push(format!("{}: {on}", texts.t("Hébergeur admin")));
                lines.extend(room.call.as_ref().and_then(|call| call.status(texts)));
                let hint = room.call.as_ref().and_then(|call| call.camera_hint);
                lines.extend(hint.map(|hint| texts.t(hint)));
                lines.extend(room.lines(texts));
                if room
                    .hosted
                    .as_ref()
                    .is_some_and(|it| it.short == Short::NotYet)
                {
                    lines.push(texts.t(NO_SHORT_CODE));
                }
                lines.extend(room.stays_here().map(|notice| texts.t(notice)));
            }
        }
        match self.stremio {
            StremioIs::Waiting => lines.push(texts.t(WAITING)),
            StremioIs::Starting => lines.push(texts.t(STARTING)),
            StremioIs::Open | StremioIs::Closed => {}
        }
        lines
    }

    /// For programs: every key is always there, `null` when it means nothing now.
    pub fn status_json(&self) -> Msg {
        let state = self.room().map(|room| &room.state);
        let hosted = self.room().and_then(|room| room.hosted.as_ref());
        let role = state.and_then(|state| state.role.as_ref());
        let call = self.room().and_then(|room| room.call.as_ref());
        let callers = call.iter().flat_map(|call| &call.people);
        let callers = callers.map(|who| {
            let person = Msg::new()
                .with("name", &who.name)
                .with("way", who.way.word());
            let person = person.with("talks", who.talks).with("camera", who.camera);
            Value::Obj(person.with("volume", who.volume.map(i64::from)))
        });
        let names = |list: fn(&RoomState) -> &Vec<String>| match state {
            Some(state) => Value::from(list(state).as_slice()),
            None => Value::Arr(Vec::new()),
        };
        Msg::new()
            .with("running", true)
            .with(
                "stremio",
                match self.stremio {
                    StremioIs::Waiting => "waiting",
                    StremioIs::Starting => "starting",
                    StremioIs::Open => "open",
                    StremioIs::Closed => "closed",
                },
            )
            .with(
                "place",
                match &self.place {
                    Place::Start(_) => "start",
                    Place::Opening(_) => "opening",
                    Place::Room(_) => "room",
                },
            )
            .with(
                "message",
                match &self.place {
                    Place::Start(start) => start.error.clone(),
                    Place::Opening(message) => Some(message.clone()),
                    Place::Room(_) => None,
                },
            )
            .with("room", state.map(|s| s.room.clone()))
            .with("host", state.map(|s| s.is_host))
            .with("hostName", role.map(|role| role.host.clone()))
            .with("asksMe", role.map(|role| role.asks_me))
            .with("asked", role.and_then(|role| role.asked.clone()))
            .with("saidYes", role.map(|role| role.yes))
            .with("canHost", role.map_or(&[][..], |role| role.can.as_slice()))
            .with("connected", state.map(|s| s.connected))
            .with("controls", state.map(|s| s.admin))
            .with("people", names(|s| &s.members))
            .with("loading", names(|s| &s.loading))
            .with("notWaited", names(|s| &s.not_waited))
            .with("invite", hosted.map(|h| h.invite.clone()))
            .with("shortCode", hosted.and_then(Hosted::short))
            .with("link", hosted.map(Hosted::link))
            .with(
                "friendsCanJoin",
                hosted.map(|h| h.friends == Friends::Welcome),
            )
            .with("call", call.map(|call| call.joined.word()))
            .with("microphone", call.map(|call| call.mic))
            .with("camera", call.map(|call| call.camera))
            .with("callers", Value::Arr(callers.collect()))
            .with("direct", self.room().map(|room| room.direct))
    }
}

pub const STARTING: &str = "Lancement de Stremio en mode Watch Together…";
pub const WAITING: &str = "Le Stremio de la dernière fois est encore ouvert. La suite se fait toute seule dès qu'il est fermé.";

/// "Room 4F21AB · you are hosting", and so on.
pub fn room_line(room: &Room, texts: &Texts) -> String {
    let state = &room.state;
    let text = match (state.stremio_down, state.connected, state.is_host) {
        (true, ..) => "Salon {0} · Stremio fermé",
        (_, false, _) => "Salon {0} · connexion…",
        (.., true) => "Salon {0} · tu héberges",
        (.., false) => "Salon {0} · connecté",
    };
    texts.f(text, &[&one_line(&state.room)])
}

/// What comes from other people must not look like a line of ours.
pub fn one_line(text: &str) -> String {
    text.replace(char::is_control, "\u{FFFD}")
}

/// Which Stremio someone has, with a warning if theirs cannot open what ours opens.
fn shell_note(state: &RoomState, who: &str) -> String {
    let Some(theirs) = state.shells.get(who) else {
        return String::new();
    };
    let label = match theirs.as_str() {
        "web" => "Web",
        version => version,
    };
    let is_old = |shell: &String| shell == "4";
    let ours = state.shells.get(&state.name);
    let warning = match ours.is_some_and(|ours| is_old(ours) != is_old(theirs)) {
        true => " ⚠",
        false => "",
    };
    format!("  · Stremio {label}{warning}")
}

#[cfg(test)]
mod tests {
    use wt_ports::Role;
    use wt_protocol::json;

    use super::*;

    fn hosting() -> Room {
        Room {
            state: RoomState {
                room: "4F21AB".into(),
                name: "Ana".into(),
                is_host: true,
                connected: true,
                members: vec!["Ana".into(), "Bea".into(), "Carla".into()],
                shells: [("Ana", "5"), ("Bea", "4"), ("Carla", "web")]
                    .map(|(who, shell)| (who.to_owned(), shell.to_owned()))
                    .into(),
                ..RoomState::default()
            },
            hosted: Some(Hosted {
                invite: "WT-longlonglong".into(),
                short: Short::None,
                page: None,
                lan: false,
                friends: Friends::Welcome,
            }),
            direct: false,
            call: None,
        }
    }

    fn in_room(room: Room) -> View {
        View {
            name: "Ana".into(),
            stremio: StremioIs::Open,
            always_tunnel: false,
            place: Place::Room(Box::new(room)),
        }
    }

    fn panel(view: &View) -> String {
        json::write_msg(&view.panel(&Texts::new("en"))).unwrap()
    }

    #[test]
    fn the_panel_at_the_start() {
        let mut view = View {
            name: "Ana".into(),
            stremio: StremioIs::Open,
            always_tunnel: false,
            place: Place::Start(Start::default()),
        };
        assert_eq!(
            panel(&view),
            r#"{"name":"Ana","mode":"idle","message":"","error":false,"invite":"","asks":false}"#
        );
        view.place = Place::Start(Start {
            error: Some("No".into()),
            invite: "WT-x".into(),
            asks: None,
        });
        assert_eq!(
            panel(&view),
            r#"{"name":"Ana","mode":"idle","message":"No","error":true,"invite":"WT-x","asks":false}"#
        );
        view.place = Place::Opening("Wait".into());
        assert_eq!(
            panel(&view),
            r#"{"name":"Ana","mode":"busy","message":"Wait","error":false}"#
        );
    }

    #[test]
    fn the_panel_in_a_room() {
        let mut room = hosting();
        room.state.loading = vec!["Bea".into()];
        room.state.not_waited = vec!["Carla".into()];
        let told = in_room(room.clone()).panel(&Texts::new("en"));
        assert_eq!(told.str("mode"), Some("room"));
        assert_eq!(told.str("code"), Some("WT-longlonglong"));
        assert_eq!(
            told.str("link"),
            Some("stremiowt-rs://join/WT-longlonglong")
        );
        assert!(!told.contains("codeNote") && !told.contains("notice"));
        // What the original's Linux version sends to keep the switch on.
        assert!(!told.contains("adminLocked") && !told.contains("adminHint"));
        assert_eq!(told.arr("names").unwrap()[1].as_str(), Some("Bea"));
        assert_eq!(told.arr("loading").unwrap()[0].as_str(), Some("Bea"));
        assert_eq!(told.arr("notWaited").unwrap()[0].as_str(), Some("Carla"));
        let members: Vec<_> = told.arr("members").unwrap().iter().collect();
        assert_eq!(
            members
                .iter()
                .filter_map(|m| m.as_str())
                .collect::<Vec<_>>(),
            [
                "Ana  · Stremio 5",
                "Bea  · Stremio 4 ⚠",
                "Carla  · Stremio Web"
            ]
        );

        let hosted = room.hosted.as_mut().unwrap();
        hosted.short = Short::ForTheAddress("K7MQ2X9F".into());
        hosted.page = Some("https://page.example#WT-longlonglong".into());
        hosted.friends = Friends::NotYet;
        let told = in_room(room.clone()).panel(&Texts::new("fr"));
        assert_eq!(told.str("code"), Some("K7MQ2X9F"));
        assert!(told.str("link").unwrap().ends_with("#WT-longlonglong"));
        assert_eq!(told.str("notice"), Some(NOT_YET));

        // The short code is for the tunnel, and only the invite knows the other way.
        room.direct = true;
        room.hosted.as_mut().unwrap().friends = Friends::Lost;
        let view = in_room(room);
        let told = view.panel(&Texts::new("fr"));
        assert_eq!(told.str("code"), Some("WT-longlonglong"));
        assert_eq!(told.str("longCode"), Some("WT-longlonglong"));
        assert_eq!(view.status_json().str("shortCode"), None);
        assert!(!view.status(&Texts::new("fr")).join("").contains("K7MQ"));
        let notice = told.str("notice").unwrap();
        assert!(notice.starts_with(LOST_FOR_SOME) && notice.contains("adresse IP"));
    }

    #[test]
    fn a_code_from_the_lookup() {
        let mut room = hosting();
        let hosted = room.hosted.as_mut().unwrap();
        hosted.short = Short::NotYet;
        let view = in_room(room.clone());
        let told = view.panel(&Texts::new("fr"));
        assert_eq!(told.str("code"), Some("WT-longlonglong"));
        assert_eq!(told.str("codeNote"), Some(NO_SHORT_CODE));
        assert!(
            view.status(&Texts::new("fr"))
                .contains(&NO_SHORT_CODE.to_owned())
        );

        // It leads to the whole invite, so it is still good without the tunnel.
        let hosted = room.hosted.as_mut().unwrap();
        hosted.short = Short::Code("K7MQ2-X9F01".into());
        hosted.friends = Friends::Lost;
        let view = in_room(room);
        let told = view.panel(&Texts::new("fr"));
        assert_eq!(told.str("code"), Some("K7MQ2-X9F01"));
        assert_eq!(told.str("longCode"), Some("WT-longlonglong"));
        assert_eq!(told.str("link"), Some("stremiowt-rs://join/K7MQ2-X9F01"));
        assert!(!told.contains("codeNote"));
        assert_eq!(view.status_json().str("shortCode"), Some("K7MQ2-X9F01"));
    }

    /// Issue #7: the role can move to someone else while the relay stays.
    #[test]
    fn being_the_host_and_having_the_relay_are_two_things() {
        let mut gave_it_away = hosting();
        gave_it_away.state.is_host = false;
        let view = in_room(gave_it_away);
        let told = view.panel(&Texts::new("fr"));
        assert!(!told.flag("host") && told.contains("code"));
        assert_eq!(told.str("notice"), Some(STAYS_HERE));
        assert!(
            view.status(&Texts::new("fr"))
                .contains(&STAYS_HERE.to_owned())
        );

        let mut was_given_it = hosting();
        was_given_it.hosted = None;
        let told = in_room(was_given_it).panel(&Texts::new("en"));
        assert!(told.flag("host") && !told.contains("code") && !told.contains("notice"));
    }

    #[test]
    fn who_the_host_is_and_who_will_be() {
        let lines = |is_host: bool, role: Role| {
            let mut room = hosting();
            room.state.is_host = is_host;
            room.state.role = Some(role);
            let mut lines = in_room(room).status(&Texts::new("en"));
            let end = lines.iter().position(|l| l.starts_with("Participants"));
            lines.drain(1..end.unwrap()).collect::<Vec<_>>()
        };
        let role = Role {
            host: "Ana".into(),
            can: vec!["Bea".into()],
            ..Role::default()
        };
        assert!(lines(true, role.clone()).is_empty());
        let asked = Role {
            asked: Some("Bea".into()),
            ..role.clone()
        };
        assert_eq!(lines(true, asked.clone()), ["Waiting for Bea to answer…"]);
        let yes = Role { yes: true, ..asked };
        assert_eq!(
            lines(true, yes),
            ["Bea said yes: the change happens as soon as nothing else is going on."]
        );
        let bea = Role {
            host: "Bea\u{1b}[2J".into(),
            asks_me: true,
            ..Role::default()
        };
        assert_eq!(
            lines(false, bea.clone()),
            [
                "Bea\u{FFFD}[2J is the host now.",
                "Bea\u{FFFD}[2J asks you to be the host."
            ]
        );
        assert_eq!(
            lines(false, Role { yes: true, ..bea })[1],
            "You become the host as soon as nothing else is going on."
        );

        let mut room = hosting();
        room.state.role = Some(role);
        let view = in_room(room);
        assert!(panel(&view).contains(
            r#""names":["Ana","Bea","Carla"],"hostName":"Ana","asksMe":false,"canHost":["Bea"],"asked":null,"yes":false"#
        ));
        assert!(json::write_msg(&view.status_json()).unwrap().contains(
            r#""hostName":"Ana","asksMe":false,"asked":null,"saidYes":false,"canHost":["Bea"]"#
        ));
    }

    #[test]
    fn status_says_it_all() {
        let mut room = hosting();
        room.state.loading = vec!["Bea".into()];
        room.state.not_waited = vec!["Carla".into()];
        let view = in_room(room);
        assert_eq!(
            view.status(&Texts::new("en")),
            [
                "Room 4F21AB · you are hosting",
                "Participants: Ana, Bea (⏳ loading…), Carla (⏩ not waited for)",
                "Host controls: No",
                "Invite code: WT-longlonglong",
                "Your friends can get in.",
            ]
        );
        assert_eq!(
            json::write_msg(&view.status_json()).unwrap(),
            r#"{"running":true,"stremio":"open","place":"room","message":null,"room":"4F21AB","host":true,"hostName":null,"asksMe":null,"asked":null,"saidYes":null,"canHost":[],"connected":true,"controls":false,"people":["Ana","Bea","Carla"],"loading":["Bea"],"notWaited":["Carla"],"invite":"WT-longlonglong","shortCode":null,"link":"stremiowt-rs://join/WT-longlonglong","friendsCanJoin":true,"call":null,"microphone":null,"camera":null,"callers":[],"direct":false}"#
        );
        let mut room = hosting();
        room.state.members = vec!["Bea\nYour friends can get in.\u{1b}[2J".into()];
        assert_eq!(
            in_room(room).status(&Texts::new("en"))[1],
            "Participants: Bea\u{FFFD}Your friends can get in.\u{FFFD}[2J"
        );
        let start = View {
            place: Place::Start(Start::default()),
            ..view
        };
        assert_eq!(
            json::write_msg(&start.status_json()).unwrap(),
            r#"{"running":true,"stremio":"open","place":"start","message":null,"room":null,"host":null,"hostName":null,"asksMe":null,"asked":null,"saidYes":null,"canHost":[],"connected":null,"controls":null,"people":[],"loading":[],"notWaited":[],"invite":null,"shortCode":null,"link":null,"friendsCanJoin":null,"call":null,"microphone":null,"camera":null,"callers":[],"direct":null}"#
        );
    }

    #[test]
    fn the_call() {
        let caller = |name: &str, way, talks| Caller {
            n: 1,
            volume: None,
            name: name.into(),
            way,
            talks,
            camera: false,
        };
        let mut call = Call {
            shows_address: true,
            ..Call::default()
        };
        let texts = Texts::new("en");
        let shown = |call: &Call| {
            let call = Some(call.clone());
            in_room(Room { call, ..hosting() })
        };
        let panel = |call: &Call| {
            let told = shown(call).panel(&Texts::new("en"));
            json::write_msg(told.obj("call").unwrap()).unwrap()
        };
        let says = |call: &Call, text: &str| shown(call).status(&texts).iter().any(|l| l == text);
        let start = r#"{"joined":"no","mic":false,"preview":false,"camera":false,"cameraHint":null,"hiddenCameras":false,"people":[],"hint":"Your microphone"#;
        assert!(panel(&call).starts_with(start), "{}", panel(&call));
        assert!(panel(&call).contains("IP address"));
        call.shows_address = false;
        assert!(!panel(&call).contains("IP address"));
        assert!(!shown(&call).status(&texts).join("").contains("call"));

        // Nobody is connected to somebody whose call they are not in.
        call.people = vec![caller("Bea", Way::None, false)];
        let bea = r#""people":[{"name":"Bea","lost":false,"talks":false,"camera":false}]"#;
        assert!(panel(&call).contains(bea), "{}", panel(&call));
        assert!(says(&call, "Voice call: Bea, you are not in it"));
        let mut other = call.clone();
        other.people[0].name = "Bea\nYour friends can get in.".into();
        let line = "Voice call: Bea\u{FFFD}Your friends can get in., you are not in it";
        assert!(says(&other, line));

        call.joined = Joined::Yes;
        call.people.push(caller("Carla", Way::Relay, true));
        assert_eq!(
            panel(&call),
            r#"{"joined":"yes","mic":false,"preview":false,"camera":false,"cameraHint":null,"hiddenCameras":false,"people":[{"name":"Bea","lost":true,"talks":false,"camera":false},{"name":"Carla","lost":false,"talks":true,"camera":false}]}"#
        );
        assert!(says(&call, "Voice call: Bea, Carla, you, microphone off"));
        let status = json::write_msg(&shown(&call).status_json()).unwrap();
        assert!(status.contains(
            r#""call":"yes","microphone":false,"camera":false,"callers":[{"name":"Bea","way":null,"talks":false,"camera":false,"volume":null},{"name":"Carla","way":"relay","talks":true,"camera":false,"volume":null}]"#
        ));

        (call.people[1].n, call.people[1].volume) = (7, Some(40));
        let carla =
            r#"{"name":"Carla","lost":false,"talks":true,"camera":false,"n":7,"volume":40}"#;
        assert!(panel(&call).contains(carla), "{}", panel(&call));
        let line = "Voice call: Bea, Carla (40 %), you, microphone off";
        assert!(says(&call, line));
        let status = json::write_msg(&shown(&call).status_json()).unwrap();
        assert!(status.contains(r#""talks":true,"camera":false,"volume":40}"#));
        call.people[1].volume = Some(LOUDEST);
        assert!(says(&call, "Voice call: Bea, Carla, you, microphone off"));

        call.has_numbers = true;
        assert!(panel(&call).contains(r#""numbers":true"#));
        call.people[1].camera = true;
        assert!(panel(&call).contains(r#""cameraHint":null,"hiddenCameras":true"#));
        (call.camera, call.has_window) = (true, true);
        assert!(panel(&call).contains(r#""camera":true,"cameraHint":null,"hiddenCameras":false"#));
        call.quality = Some(Msg::new().with("receive", true).with("paused", true));
        assert!(call.has_hidden_cameras());
        call.quality = Some(Msg::new().with("receive", false).with("paused", true));
        assert!(!call.has_hidden_cameras());
        assert!(says(
            &call,
            "Voice call: Bea, Carla, you, microphone off, camera on"
        ));
    }
}
