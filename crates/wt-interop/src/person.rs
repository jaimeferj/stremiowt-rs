//! Someone in a room: a page, a line to the relay, and between them the original's program or ours.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio::time::sleep;
use wt_i18n::Texts;
use wt_ports::{Fatal, RelayControl, Role, SessionEvent};
use wt_protocol::{Msg, Value};
use wt_relay::{Relay, RelayConfig};
use wt_roulette::{Roulette, RouletteConfig};
use wt_session::{Session, SessionConfig};

use crate::devtools::DevTools;
use crate::direct::DirectPage;
use crate::log::{Book, Log, Outcome};
use crate::page::FakePage;
use crate::room::PATIENCE;
use crate::script::Shell;
use crate::tap::Tap;
use crate::text::js;

/// Whose program someone runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The original.
    Cs,
    /// Ours.
    Rs,
    /// Ours, where no WebSocket gets through.
    Rp,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Side::Cs => "cs",
            Side::Rs => "rs",
            Side::Rp => "rp",
        }
    }
}

/// Someone about to come in.
#[derive(Clone)]
pub struct Who {
    pub name: String,
    shell: Shell,
    history: String,
    files: Vec<(&'static str, String)>,
}

impl From<&str> for Who {
    fn from(name: &str) -> Self {
        Self::new(name)
    }
}

impl Who {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            shell: Shell::Four,
            history: "[]".to_owned(),
            files: Vec::new(),
        }
    }

    pub fn on(mut self, shell: Shell) -> Self {
        self.shell = shell;
        self
    }

    /// What their Stremio says they watched, as the original's history script returns it.
    pub fn history(mut self, json: String) -> Self {
        self.history = json;
        self
    }

    /// A file already in the program's data directory.
    pub fn file(mut self, name: &'static str, text: String) -> Self {
        self.files.push((name, text));
        self
    }
}

/// What the scenarios find on this machine.
#[derive(Clone)]
pub struct Tools {
    pub dotnet: PathBuf,
    /// `session.dll`, the original's `Session` as a program.
    pub program: PathBuf,
    /// Holds an `xdg-open` that only notes the address, in `$HOME/opened`.
    pub bin: PathBuf,
    /// Where scenarios write, one directory each.
    pub dir: PathBuf,
}

impl Tools {
    /// The original opens trailers in a browser. In a room it only writes down which.
    pub fn xdg_open(bin: &std::path::Path) -> std::io::Result<()> {
        fs::create_dir_all(bin)?;
        let path = bin.join("xdg-open");
        fs::write(&path, "#!/bin/sh\necho \"$1\" >> \"$HOME/opened\"\n")?;
        #[cfg(unix)]
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        Ok(())
    }
}

/// What everyone in one scenario shares.
pub struct Place {
    pub book: Arc<Book>,
    pub room: String,
    pub dir: PathBuf,
    pub mocks: u16,
    pub tools: Tools,
}

pub struct Person {
    pub name: String,
    pub side: Side,
    /// They and the relay run our program, so what they say and hear has numbers, whichever way it goes.
    pub fast: bool,
    pub page: Arc<FakePage>,
    pub tap: Tap,
    /// What their window shows, in the words of `interop/dotnet/session`.
    pub app: Arc<Log>,
    pub relay: u16,
    data: PathBuf,
    inside: AtomicBool,
    hands: Mutex<Hands>,
}

enum Hands {
    Cs {
        orders: mpsc::UnboundedSender<String>,
        child: Box<Child>,
        _front: DevTools,
    },
    Rs {
        session: Option<Arc<Session>>,
        /// It holds the host's relay, too.
        config: Box<SessionConfig>,
    },
    Gone,
}

impl Person {
    /// `host`: whose program the relay is, and its port; `None` for the host, who starts it.
    pub async fn start(
        place: &Place,
        who: Who,
        side: Side,
        host: Option<(Side, u16)>,
    ) -> Outcome<Arc<Self>> {
        let relay = host.map(|(_, port)| port);
        let ours = |side| side != Side::Cs;
        let data = place.dir.join(&who.name);
        fs::create_dir_all(data.join("StremioWT")).map_err(|e| e.to_string())?;
        for (name, text) in &who.files {
            fs::write(data.join("StremioWT").join(name), text).map_err(|e| e.to_string())?;
        }
        let page = FakePage::new(&place.book, &who.name, who.shell);
        page.script(|s| s.history = who.history);
        let app = Arc::new(Log::new(&place.book, format!("{} app", who.name)));
        let (hands, relay) = match side {
            Side::Cs => start_original(place, &who.name, &page, &app, &data, relay).await?,
            Side::Rs | Side::Rp => start_ours(place, &who.name, relay).await?,
        };
        let tap = Tap::start(&place.book, &who.name, relay).await?;
        if side == Side::Rp {
            tap.only_requests();
        }
        Ok(Arc::new(Self {
            name: who.name,
            side,
            fast: ours(side) && host.is_none_or(|(program, _)| ours(program)),
            page,
            tap,
            app,
            relay,
            data,
            inside: AtomicBool::new(false),
            hands: Mutex::new(hands),
        }))
    }

    /// Enters the room.
    pub fn join(&self, place: &Place) {
        self.inside.store(true, Ordering::SeqCst);
        let server = format!("http://127.0.0.1:{}", self.tap.port);
        // Not under the lock: what is not written yet panics, and they must still be able to leave.
        let mut hands = std::mem::replace(&mut *self.hands.lock().unwrap(), Hands::Gone);
        match &mut hands {
            Hands::Gone => {}
            Hands::Cs { orders, .. } => {
                let order = Msg::new().with("do", "join").with("server", server);
                let _ = orders.send(js(&order.into()));
            }
            Hands::Rs {
                session, config, ..
            } => {
                config.server = Some(server);
                *session = Some(self.join_ours(place, config));
            }
        }
        *self.hands.lock().unwrap() = hands;
    }

    pub fn is_inside(&self) -> bool {
        self.inside.load(Ordering::SeqCst)
    }

    fn join_ours(&self, place: &Place, config: &SessionConfig) -> Arc<Session> {
        let opened = self.data.join("opened");
        let roulette = Roulette::factory(RouletteConfig {
            data_dir: self.data.join("StremioWT"),
            catalog: format!("http://127.0.0.1:{}/catalog", place.mocks),
            texts: config.texts.clone(),
            open_url: Arc::new(move |url| {
                let file = fs::File::options().create(true).append(true).open(&opened);
                let _ = file.and_then(|mut f| writeln!(f, "{url}"));
            }),
        });
        let config = SessionConfig {
            server: config.server.clone(),
            streams: None,
            room: config.room.clone(),
            name: config.name.clone(),
            relay: config.relay.clone(),
            client_id: None,
            texts: config.texts.clone(),
            gif_server: config.gif_server.clone(),
            streaming_server: config.streaming_server.clone(),
        };
        let (page, page_events) = DirectPage::start(self.page.clone());
        let me = config.name.clone();
        let (session, mut events) = Session::start(config, page, page_events, roulette);
        let session = Arc::new(session);
        let (app, state) = (self.app.clone(), Arc::downgrade(&session));
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                let Some(session) = state.upgrade() else {
                    return;
                };
                app.add(&js(&told_by_ours(event, &session, &me).into()));
            }
        });
        session
    }

    fn order(&self, msg: Msg) {
        if let Hands::Cs { orders, .. } = &*self.hands.lock().unwrap() {
            let _ = orders.send(js(&msg.into()));
        }
    }

    fn ours(&self) -> Option<Arc<Session>> {
        match &*self.hands.lock().unwrap() {
            Hands::Rs { session, .. } => session.clone(),
            _ => None,
        }
    }

    // What others can tell. Each waits for something since the step began and finds it once.

    /// Their page is told.
    pub async fn sees(&self, pattern: &str) -> Outcome<Msg> {
        self.page.heard().gets(pattern).await
    }

    /// Their window shows.
    pub async fn shows(&self, pattern: &str) -> Outcome<Msg> {
        self.app.gets(pattern).await
    }

    /// They post to the relay.
    pub async fn posts(&self, pattern: &str) -> Outcome<Msg> {
        self.tap.posts().gets(pattern).await
    }

    /// The relay tells them.
    pub async fn hears(&self, pattern: &str) -> Outcome<Msg> {
        self.tap.told().gets(pattern).await
    }

    // What they do in the app's window.

    /// Writes in the chat. The app then notes `{"ev":"sent","ok":…}`.
    pub fn chat(&self, text: &str, gif: Option<&str>) {
        if let Some(session) = self.ours() {
            let ok = session.send_chat(text, gif);
            let sent = Msg::new().with("ev", "sent").with("ok", ok);
            return self.app.add(&js(&sent.into()));
        }
        self.order(
            Msg::new()
                .with("do", "chat")
                .with("text", text)
                .with("gif", gif),
        );
    }

    pub fn host_controls(&self, on: bool) {
        match self.ours() {
            Some(session) => session.set_admin(on),
            None => self.order(Msg::new().with("do", "admin").with("on", on)),
        }
    }

    pub fn toggle_dont_wait(&self, who: &str) {
        match self.ours() {
            Some(session) => session.toggle_dont_wait(who),
            None => self.order(Msg::new().with("do", "dont-wait").with("who", who)),
        }
    }

    pub fn rate(&self, imdb: &str, title: &str, rating: f64) {
        match self.ours() {
            Some(session) => session.share_rating(imdb, title, rating),
            None => self.order(
                Msg::new()
                    .with("do", "rate")
                    .with("imdb", imdb)
                    .with("title", title)
                    .with("rating", rating),
            ),
        }
    }

    // Passing the host, which the original cannot.

    /// `None`: they use the original, or are with an original host.
    pub fn role(&self) -> Option<Role> {
        self.ours()?.state().role
    }

    /// Their program has taken in who the host is, not only been told.
    pub async fn knows_the_host(&self, name: &str) -> Outcome {
        self.knows(|role| role.host == name).await
    }

    async fn knows(&self, that: impl Fn(&Role) -> bool) -> Outcome {
        for _ in 0..100 {
            if self.role().is_some_and(|role| that(&role)) {
                return Ok(());
            }
            sleep(Duration::from_millis(20)).await;
        }
        Err(format!("{} knows {:?}", self.name, self.role()))
    }

    /// Asks someone to be the host, or takes the question back.
    pub fn pass_host(&self, to: Option<&str>) {
        if let Some(session) = self.ours() {
            session.pass_host(to);
        }
    }

    /// Their program asks them first, a moment after the relay's question came in.
    pub async fn answer_host(&self, yes: bool) -> Outcome {
        self.knows(|role| role.asks_me).await?;
        if let Some(session) = self.ours() {
            session.answer_host(yes);
        }
        Ok(())
    }

    /// Closes our program as people do: a host who is not at home gives the role back first.
    pub async fn say_goodbye(&self) {
        if let Some(session) = self.ours() {
            session.give_back().await;
        }
        self.leave().await;
    }

    /// Closes the program, without a word to anyone, as the original does. For a host the relay goes too.
    pub async fn leave(&self) {
        self.inside.store(false, Ordering::SeqCst);
        let hands = std::mem::replace(&mut *self.hands.lock().unwrap(), Hands::Gone);
        if let Hands::Cs { mut child, .. } = hands {
            let _ = child.kill().await;
        }
    }

    /// Web addresses the program opened for the user.
    pub fn opened(&self) -> Vec<String> {
        let text = fs::read_to_string(self.data.join("opened")).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    /// A file of the program's data directory, now.
    pub fn file(&self, name: &str) -> String {
        fs::read_to_string(self.data.join("StremioWT").join(name)).unwrap_or_default()
    }

    /// Anything that must not happen in any scenario.
    pub fn faults(&self) -> Vec<String> {
        let mut faults = Vec::new();
        for js in self.page.script(|s| s.unknown.clone()) {
            faults.push(format!("{}'s page was asked: {js}", self.name));
        }
        for text in self.tap.odd() {
            faults.push(format!(
                "{} sent or got JSON .NET would not write: {text}",
                self.name
            ));
        }
        for ev in ["crash", "refused", "reached-out"] {
            for text in self.app.ever(&format!(r#"{{"ev":"{ev}",…"#)) {
                faults.push(format!("{}: {text}", self.name));
            }
        }
        faults
    }
}

async fn start_ours(place: &Place, name: &str, relay_at: Option<u16>) -> Outcome<(Hands, u16)> {
    let (relay, port) = match relay_at {
        Some(port) => (None, port),
        None => {
            // The original's Windows program only accepts an invite to an address on a local network.
            let config = RelayConfig {
                port: 0,
                lan: true,
                ..RelayConfig::default()
            };
            let relay = Relay::start(config).await.map_err(|e| e.to_string())?;
            let port = relay.port();
            (Some(Arc::new(relay)), port)
        }
    };
    let config = SessionConfig {
        server: None,
        streams: None,
        room: place.room.clone(),
        name: name.to_owned(),
        relay: relay.map(|r| r as Arc<dyn RelayControl>),
        client_id: None,
        texts: Texts::new("fr"),
        gif_server: Some(format!("http://127.0.0.1:{}/worker/gif", place.mocks)),
        streaming_server: format!("http://127.0.0.1:{}/streaming", place.mocks),
    };
    let hands = Hands::Rs {
        session: None,
        config: Box::new(config),
    };
    Ok((hands, port))
}

/// A [`SessionEvent`] in the words of `interop/dotnet/session`.
fn told_by_ours(event: SessionEvent, session: &Session, me: &str) -> Msg {
    let ev = |name: &str| Msg::new().with("ev", name);
    match event {
        SessionEvent::Chat(line) => ev("chat")
            .with("from", line.from)
            .with("text", line.text)
            .with("gif", line.gif)
            .with("mine", line.mine)
            .with("system", line.system),
        SessionEvent::State => {
            let state = session.state();
            debug_assert_eq!(state.name, me);
            let mut shells = Msg::new();
            for (who, shell) in &state.shells {
                shells.set(who, shell);
            }
            ev("state")
                .with("connected", state.connected)
                .with("admin", state.admin)
                .with("down", state.stremio_down)
                .with("members", state.members)
                .with("loading", state.loading)
                .with("notWaited", state.not_waited)
                .with("shells", shells)
        }
        SessionEvent::Rating {
            who,
            title,
            rating,
            average,
        } => ev("rating")
            .with("who", who)
            .with("title", title)
            .with("rating", rating)
            .with("average", average),
        SessionEvent::FilmFinished { imdb } => ev("film").with("imdb", imdb),
        // The original has no calls, so no comparison ever sees one.
        SessionEvent::Call(_) => ev("call"),
        SessionEvent::Ping { who, .. } => ev("ping").with("who", who),
        SessionEvent::Fatal(Fatal::Version { host }) => ev("fatal")
            .with("kind", "version")
            .with("host", host)
            .with("text", ""),
        SessionEvent::Fatal(Fatal::RoomFull) => ev("fatal")
            .with("kind", "full")
            .with("host", Value::Null)
            .with("text", ""),
        SessionEvent::Fatal(Fatal::Unreachable) => ev("fatal")
            .with("kind", "unreachable")
            .with("host", Value::Null)
            .with("text", ""),
    }
}

async fn start_original(
    place: &Place,
    name: &str,
    page: &Arc<FakePage>,
    app: &Arc<Log>,
    data: &Path,
    relay: Option<u16>,
) -> Outcome<(Hands, u16)> {
    let front = DevTools::start(page.clone(), 0).await?;
    let kind = if relay.is_none() { "host" } else { "guest" };
    let mut child = Command::new(&place.tools.dotnet)
        .arg(&place.tools.program)
        .args([kind, "--name", name, "--room", &place.room])
        .args(["--page", &front.port.to_string()])
        .args(["--mocks", &place.mocks.to_string()])
        .arg("--data")
        .arg(data)
        .env_clear()
        .env("PATH", &place.tools.bin)
        .env("HOME", data)
        .env("XDG_DATA_HOME", data)
        // The original writes some numbers as the system does, ours as the chosen language does.
        .env("LANG", "fr_FR.UTF-8")
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("{}: {e}", place.tools.dotnet.display()))?;
    let (orders, mut to_send) = mpsc::unbounded_channel::<String>();
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    tokio::spawn(async move {
        use tokio::io::AsyncWriteExt;
        while let Some(order) = to_send.recv().await {
            let _ = stdin.write_all((order + "\n").as_bytes()).await;
        }
    });
    let mut stderr = BufReader::new(child.stderr.take().ok_or("no stderr")?).lines();
    let (book, who) = (place.book.clone(), name.to_owned());
    let complained = tokio::spawn(async move {
        let mut all = Vec::new();
        while let Ok(Some(line)) = stderr.next_line().await {
            book.write(&format!("{who} stderr: {line}"));
            all.push(line);
        }
        all
    });
    let mut stdout = BufReader::new(child.stdout.take().ok_or("no stdout")?).lines();
    let log = app.clone();
    let told = tokio::spawn(async move {
        while let Ok(Some(line)) = stdout.next_line().await {
            log.add(&line);
        }
    });
    // On a busy computer the start takes seconds, which are not the scenario's.
    let up = async {
        let port = match relay {
            Some(port) => port,
            None => {
                let said = app
                    .gets_within(PATIENCE, r#"{"ev":"relay","port":*}"#)
                    .await?;
                match said.get("port") {
                    Some(Value::Int(port)) => *port as u16,
                    _ => return Err("the relay has no port".to_owned()),
                }
            }
        };
        app.gets_within(PATIENCE, r#"{"ev":"ready"}"#).await?;
        Ok(port)
    };
    let port = tokio::select! {
        port = up => port?,
        end = child.wait() => {
            let end = end.map_or_else(|e| e.to_string(), |status| status.to_string());
            let _ = told.await;
            let mut said = app.ever("…");
            said.extend(complained.await.unwrap_or_default());
            let said = said.join("\n      ");
            return Err(format!("{name}'s program ended before it was ready, {end}:\n      {said}"));
        }
    };
    let hands = Hands::Cs {
        orders,
        child: Box::new(child),
        _front: front,
    };
    Ok((hands, port))
}
