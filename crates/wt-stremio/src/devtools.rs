//! Our script in the page of Stremio 5 for Windows, through the debugging port of the browser in it. `page/windows.js` is the
//! other end.

use std::collections::VecDeque;
use std::fs;
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, timeout};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{WebSocketStream, client_async_with_config};
use tracing::{info, warn};
use wt_i18n::Texts;
use wt_protocol::{Msg, Value, json};

use crate::link::Shared;
use crate::random_name;
use crate::script::{self, STOPPED};

const PAGE: &str = include_str!("../page/windows.js");
/// Whether a document is Stremio's page. If it did not come, the browser puts one of its own there, or shows what a server on the way
/// has said, with its status.
const IS_STREMIO: &str = "location.origin + '/' === 'https://web.stremio.com/' && !(performance.getEntriesByType('navigation')[0]?.responseStatus >= 500)";
/// The browser writes it into its profile once it listens, and leaves it there when it ends.
pub const PORT_FILE: &str = "DevToolsActivePort";

const KNOCK_WITHIN: Duration = Duration::from_secs(2);
const ANSWER_WITHIN: Duration = Duration::from_secs(30);
const RETRY: Duration = Duration::from_millis(500);
/// How long a page that was asked for has to come. A slow one is not to be asked for twice: that would end the first try.
const COMES_WITHIN: Duration = Duration::from_secs(60);
/// The page is looked at once a second, so a pause of whole seconds may end this much too early, but not a second too late.
const NEARLY: Duration = Duration::from_millis(500);
const MAX_MESSAGE: usize = 64 << 20;

type Socket = WebSocketStream<TcpStream>;

/// What Stremio's page gets, and the two names it uses to talk with us. Other scripts in the page cannot guess them.
pub struct Script {
    pub text: String,
    pub say: String,
    pub hear: String,
}

impl Script {
    pub fn new(texts: &Texts) -> Script {
        let [say, hear] = [(); 2].map(|()| format!("_{}", random_name()));
        let system = PAGE
            .replace("__WT_SAY__", &say)
            .replace("__WT_HEAR__", &hear);
        let page = script::page(&system, texts);
        // It runs in every page and frame of the window, before their own scripts.
        let text = format!(
            "if (window !== top || !({IS_STREMIO})) delete window.{say};\nelse {{\n{page}\n}}"
        );
        Script { text, say, hear }
    }
}

/// The browser that has this profile, if it is there and lets us in.
pub async fn knock(profile: &Path) -> Option<Socket> {
    let file = fs::read_to_string(profile.join(PORT_FILE)).ok()?;
    let (port, path) = file.trim_end().split_once('\n')?;
    let port = port.trim().parse::<u16>().ok()?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    let open = async {
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        stream.set_nodelay(true)?;
        let address = format!("ws://127.0.0.1:{port}{path}");
        client_async_with_config(address, stream, Some(config)).await
    };
    let (socket, _) = timeout(KNOCK_WITHIN, open).await.ok()?.ok()?;
    Some(socket)
}

/// Keeps our script in the page and talks with it, until the link is released. Never ends.
pub async fn follow(shared: &Shared, script: &Script, profile: &Path) {
    let mut coming = Coming::default();
    loop {
        if !shared.is_released()
            && let Some(socket) = knock(profile).await
        {
            let mut session = Session {
                shared,
                script,
                socket,
                last_number: 0,
                pages: VecDeque::new(),
                page: None,
                coming: &mut coming,
                talk: None,
            };
            if let Err(why) = session.run().await {
                info!("the connection to Stremio ended: {why}");
            }
            session.page_left();
        }
        sleep(RETRY).await;
    }
}

struct Session<'a> {
    shared: &'a Shared,
    script: &'a Script,
    socket: Socket,
    last_number: i64,
    /// The pages there are. Stremio has one.
    pages: VecDeque<String>,
    page: Option<Attached>,
    coming: &'a mut Coming,
    talk: Option<Talk>,
}

/// How Stremio's page has come so far, for as long as Stremio is open. The connection to its browser may break in between, and every new
/// one looks at the page at once. So this counts time, and not how often somebody looked.
#[derive(Default)]
pub struct Coming {
    /// It has told its app once that it is up. Until then the app asks for it again by itself, and ends with a message, one more
    /// for every time that we would ask as well.
    pub was_up: bool,
    /// How often in a row it did not come.
    pub missed: u32,
    /// Since when we wait before we ask for it again, and for how long. No time at all after the last try: then we don't.
    pub pause: Option<(Instant, Duration)>,
    /// It was asked for: the document that was there then, and when.
    pub asked: Option<(String, Instant)>,
}

impl Coming {
    /// Whether this document is only there until the next one comes.
    pub fn is_leaving(&mut self, document: &str) -> bool {
        if let Some((old, at)) = &self.asked
            && old == document
            && at.elapsed() < COMES_WITHIN
        {
            return true;
        }
        self.asked = None;
        false
    }

    /// Whether the pause is over.
    pub fn is_due(&self) -> bool {
        self.pause
            .is_some_and(|(since, pause)| !pause.is_zero() && since.elapsed() + NEARLY >= pause)
    }

    /// Stremio's page is there. If it is away again later, that has nothing to do with the times before.
    pub fn came(&mut self) {
        *self = Coming {
            was_up: self.was_up,
            ..Coming::default()
        };
    }
}

/// The page that we have the browser's leave to look into.
struct Attached {
    target: String,
    session: String,
}

/// The document whose script has said hello.
struct Talk {
    number: u64,
    /// As the browser counts them. What is meant for one document never reaches the next one.
    context: i64,
    orders: mpsc::UnboundedReceiver<String>,
}

type Ended = tungstenite::Error;

impl Session<'_> {
    /// Until the browser is gone, or the page has been given back.
    async fn run(&mut self) -> Result<(), Ended> {
        self.tell(
            "Target.setDiscoverTargets",
            Msg::new().with("discover", true),
        )
        .await?;
        let mut seconds = interval(Duration::from_secs(1));
        seconds.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut second = 0;
        loop {
            let order = async {
                match &mut self.talk {
                    Some(talk) => talk.orders.recv().await,
                    None => None,
                }
            };
            tokio::select! {
                message = next(&mut self.socket) => {
                    let message = message?;
                    self.event(message).await?;
                }
                Some(order) = order => self.order(&order).await?,
                _ = seconds.tick() => {
                    second += 1;
                    self.every_second(second).await?;
                }
            }
            if self.shared.is_released() && self.talk.is_none() {
                return Ok(());
            }
            if self.page.is_none()
                && let Some(target) = self.pages.front().cloned()
            {
                self.enter(target).await?;
            }
        }
    }

    async fn every_second(&mut self, second: u64) -> Result<(), Ended> {
        if self.page.is_none() {
            return Ok(());
        }
        // The film is behind the page. The original repeats this as well, in case the browser forgets it.
        if second.is_multiple_of(3) {
            self.see_through().await?;
        }
        if self.talk.is_some() {
            self.order("beat").await
        } else {
            self.check().await
        }
    }

    async fn enter(&mut self, target: String) -> Result<(), Ended> {
        let attach = Msg::new()
            .with("targetId", target.clone())
            .with("flatten", true);
        let answer = self.call("Target.attachToTarget", attach).await?;
        let Some(session) = answer.as_ref().and_then(|a| a.str("sessionId")) else {
            self.pages.retain(|page| *page != target);
            return Ok(());
        };
        let session = session.to_owned();
        self.page = Some(Attached { target, session });
        self.tell("Page.enable", Msg::new()).await?;
        self.tell("Runtime.enable", Msg::new()).await?;
        let name = Msg::new().with("name", self.script.say.clone());
        self.tell("Runtime.addBinding", name).await?;
        let source = Msg::new().with("source", self.script.text.clone());
        self.tell("Page.addScriptToEvaluateOnNewDocument", source)
            .await?;
        self.see_through().await?;
        self.check().await
    }

    async fn see_through(&mut self) -> Result<(), Ended> {
        let color = ["r", "g", "b", "a"]
            .into_iter()
            .fold(Msg::new(), |color, part| color.with(part, 0));
        let color = Msg::new().with("color", color);
        self.tell("Emulation.setDefaultBackgroundColorOverride", color)
            .await
    }

    /// Looks at the document that has not said hello. If it is Stremio's page and was there before our script, it is loaded
    /// again. That is so after joining a Stremio that is open, and it can be so after a start.
    async fn check(&mut self) -> Result<(), Ended> {
        // A new connection puts the function back that our script had taken away.
        let (say, hear) = (&self.script.say, &self.script.hear);
        // A page that shows something has told its app that it is up, or does so in the same moment.
        let look = format!(
            "(() => {{
                const document = String(performance.timeOrigin);
                const status = performance.getEntriesByType('navigation')[0]?.responseStatus;
                if (!({IS_STREMIO})) return {{ document, status, is: 'another' }};
                if (window.{hear}) return delete window.{say}, {{ document, is: 'ours' }};
                return {{ document, is: window.document.getElementById('app')?.childElementCount ? 'up' : 'new' }};
            }})()"
        );
        let question = Msg::new()
            .with("expression", look)
            .with("returnByValue", true);
        let answer = self.call("Runtime.evaluate", question).await?;
        // Much can have happened until the answer came.
        if self.page.is_none() || self.talk.is_some() || self.shared.is_released() {
            return Ok(());
        }
        let result = answer.as_ref().and_then(|answer| answer.obj("result"));
        let Some(seen) = result.and_then(|result| result.obj("value")) else {
            return Ok(());
        };
        let document = seen.str("document").unwrap_or_default();
        if self.coming.is_leaving(document) {
            return Ok(());
        }
        match seen.str("is") {
            Some("another") if self.coming.was_up => {
                self.missed(document, whole(seen, "status")).await
            }
            Some(is @ ("up" | "new")) => {
                self.coming.came();
                self.coming.was_up |= is == "up";
                // A film can be open in a Stremio that was there before us.
                let again = format!("({STOPPED})().finally(() => location.reload())");
                let again = Msg::new().with("expression", again);
                self.ask_again("Runtime.evaluate", again, document).await
            }
            _ => Ok(()),
        }
    }

    /// Every second while Stremio's page is not there: nobody can load a page again in the app.
    async fn missed(&mut self, document: &str, status: Option<i64>) -> Result<(), Ended> {
        if self.coming.pause.is_none() {
            let pause = pause_after(self.coming.missed);
            self.coming.missed += 1;
            self.coming.pause = Some((Instant::now(), Duration::from_secs(pause)));
            let what = match pause {
                0 => "not asked for again".to_owned(),
                _ => format!("asked for again in {pause} s"),
            };
            let status = match status {
                None | Some(0) => "no answer".to_owned(),
                Some(status) => status.to_string(),
            };
            warn!("Stremio's page did not come ({status}, {what})");
        } else if self.coming.is_due() {
            self.coming.pause = None;
            self.ask_again("Page.reload", Msg::new(), document).await?;
        }
        Ok(())
    }

    /// Has the page loaded again in the place of this document.
    async fn ask_again(&mut self, how: &str, what: Msg, document: &str) -> Result<(), Ended> {
        // Written down first: if the connection breaks now, the browser may have heard it.
        self.coming.asked = Some((document.to_owned(), Instant::now()));
        if self.call(how, what).await?.is_none() {
            self.coming.asked = None;
        }
        Ok(())
    }

    /// Tells the document something that has said hello.
    async fn order(&mut self, text: &str) -> Result<(), Ended> {
        let Some(talk) = &self.talk else {
            return Ok(());
        };
        let text = json::write(&text.into()).expect("text is always JSON");
        let order = Msg::new()
            .with("expression", format!("window.{}({text})", self.script.hear))
            .with("contextId", talk.context);
        self.tell("Runtime.evaluate", order).await
    }

    /// Asks the browser for something, without waiting for the answer.
    async fn tell(&mut self, method: &str, params: Msg) -> Result<(), Ended> {
        self.last_number += 1;
        let mut message = Msg::new()
            .with("id", self.last_number)
            .with("method", method)
            .with("params", params);
        if let Some(page) = &self.page
            && !method.starts_with("Target.")
        {
            message.set("sessionId", page.session.clone());
        }
        let message = json::write_msg(&message).expect("made of plain values");
        self.socket.send(Message::text(message)).await
    }

    /// The answer, or `None` if the browser refuses.
    async fn call(&mut self, method: &str, params: Msg) -> Result<Option<Msg>, Ended> {
        self.tell(method, params).await?;
        let number = self.last_number;
        let answer = async {
            loop {
                let message = next(&mut self.socket).await?;
                if message.get("id") == Some(&Value::Int(number)) {
                    return Ok(message.obj("result").cloned());
                }
                self.event(message).await?;
            }
        };
        timeout(ANSWER_WITHIN, answer).await.unwrap_or_else(|_| {
            warn!("Stremio's browser does not answer");
            Err(std::io::Error::from(std::io::ErrorKind::TimedOut).into())
        })
    }

    async fn event(&mut self, message: Msg) -> Result<(), Ended> {
        let (Some(method), Some(params)) = (message.str("method"), message.obj("params")) else {
            return Ok(());
        };
        match method {
            "Target.targetCreated" => {
                let info = params.obj("targetInfo");
                if let Some(info) = info.filter(|info| info.str("type") == Some("page"))
                    && let Some(target) = info.str("targetId")
                {
                    self.pages.push_back(target.to_owned());
                }
            }
            "Target.targetDestroyed" => {
                let target = params.str("targetId");
                self.pages.retain(|page| Some(&**page) != target);
                if self.page.as_ref().map(|page| &*page.target) == target {
                    self.page = None;
                    self.page_left();
                }
            }
            "Target.detachedFromTarget" => {
                if self.page.as_ref().map(|page| &*page.session) == params.str("sessionId") {
                    self.page = None;
                    self.page_left();
                }
            }
            "Runtime.executionContextsCleared" => self.page_left(),
            "Runtime.executionContextDestroyed" => {
                let gone = whole(params, "executionContextId");
                if self.talk.as_ref().is_some_and(|t| Some(t.context) == gone) {
                    self.page_left();
                }
            }
            "Runtime.bindingCalled" => {
                let context = whole(params, "executionContextId");
                if let Some(context) = context
                    && params.str("name") == Some(&self.script.say)
                    && let Some(text) = params.str("payload")
                {
                    self.said(context, text).await?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    async fn said(&mut self, context: i64, text: &str) -> Result<(), Ended> {
        match text {
            "hello" | "hello again" => {
                self.coming.came();
                if let Some((number, orders)) = self.shared.attach(text != "hello") {
                    self.talk = Some(Talk {
                        number,
                        context,
                        orders,
                    });
                    self.order("welcome").await?;
                }
            }
            "up" => self.coming.was_up = true,
            "bye" => self.page_left(),
            text => {
                if let Some(talk) = self.talk.as_ref().filter(|t| t.context == context) {
                    self.shared.heard(talk.number, text);
                }
            }
        }
        Ok(())
    }

    fn page_left(&mut self) {
        if let Some(talk) = self.talk.take() {
            self.shared.detach(talk.number);
        }
    }
}

/// The seconds to wait after the page did not come, as in `hook.mjs`: for about four minutes in all, then 0 for no more.
pub fn pause_after(missed: u32) -> u64 {
    match missed {
        0..5 => 1 << missed,
        5..12 => 30,
        _ => 0,
    }
}

fn whole(params: &Msg, key: &str) -> Option<i64> {
    match params.get(key) {
        Some(Value::Int(number)) => Some(*number),
        _ => None,
    }
}

/// The next thing the browser says. What cannot be read is nothing we have asked for.
async fn next(socket: &mut Socket) -> Result<Msg, Ended> {
    loop {
        let message = socket
            .next()
            .await
            .unwrap_or(Err(Ended::ConnectionClosed))?;
        if let Message::Text(text) = message
            && let Ok(Some(message)) = json::parse_msg(text.as_str())
        {
            return Ok(message);
        }
    }
}
