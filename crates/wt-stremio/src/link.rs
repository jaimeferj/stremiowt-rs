//! What goes over the WebSocket between the program and Stremio's page. `page/bridge.js` is the other end, and
//! describes the few kinds of message.

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tracing::{info, warn};
use wt_i18n::Texts;
use wt_ports::{Page, PageError, PageEvent};
use wt_protocol::{Value, json};

use crate::desktop::{Desktop, Film};
use crate::script;
use crate::server::Server;

/// As long as the original waits for Chromium's answer.
const EVAL_WITHIN: Duration = Duration::from_secs(15);
const RELEASE_WITHIN: Duration = Duration::from_secs(2);

/// Our end of the link: a small server on 127.0.0.1 that gives Stremio's page our script and talks with it.
///
/// It outlives Stremio, which can be closed and started again with the same `Link`. Clones are the same link.
/// This is the [`Page`] of the session, `Arc::new(link.clone())`.
#[derive(Clone)]
pub struct Link(Arc<Open>);

struct Open {
    shared: Arc<Shared>,
    server: JoinHandle<()>,
    screen: JoinHandle<()>,
}

/// Closes the connection too. What the page does then is in `bridge.js`.
impl Drop for Open {
    fn drop(&mut self) {
        self.server.abort();
        self.screen.abort();
    }
}

impl Link {
    /// The page speaks the language of `texts`.
    ///
    /// The events start with [`Stremio::start`](crate::Stremio::start). [`PageEvent::Attached`] comes the first time
    /// and after every reload; the page then has an empty panel and has to be told the panel's state again. If Stremio
    /// ends before it ever attached, there is only a `Detached { closed: true }`. A page that goes away often gives
    /// `Detached { closed: false }` first, and `closed: true` a moment later if it was Stremio that ended.
    ///
    /// The link also does what the app cannot do for itself when we start it: it keeps the screen on while a film plays, and
    /// opens links to other sites in the person's browser.
    pub async fn open(texts: &Texts) -> io::Result<(Link, mpsc::UnboundedReceiver<PageEvent>)> {
        Self::open_on(Desktop::default(), texts).await
    }

    pub(crate) async fn open_on(
        desktop: Desktop,
        texts: &Texts,
    ) -> io::Result<(Link, mpsc::UnboundedReceiver<PageEvent>)> {
        let server = Server::bind().await?;
        let (events, receiver) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared {
            script_address: server.script_address(),
            streaming_address: server.streaming_address(),
            events,
            page: Mutex::default(),
            attached: watch::channel(false).0,
            running: watch::channel(false).0,
            film: watch::channel(Film::Stands).0,
            desktop,
        });
        let server = tokio::spawn(server.run(script::page(texts), shared.clone()));
        let film = shared.film.subscribe();
        let screen = {
            let shared = shared.clone();
            tokio::spawn(async move { shared.desktop.keep_screen_on(film).await })
        };
        let open = Open {
            shared,
            server,
            screen,
        };
        Ok((Link(Arc::new(open)), receiver))
    }

    /// Where the session finds the streaming server of our Stremio, for `SessionConfig`: `http://127.0.0.1:11470` can be
    /// another one's. It stays the same for as long as the link lives. While our Stremio is not there, and for anything
    /// but `/{hash}/remove` and `/{hash}/{file}/stats.json`, the connection closes at once.
    ///
    /// There is a secret in it: it is for this program only.
    pub fn streaming_server(&self) -> String {
        self.0.shared.streaming_address.clone()
    }

    /// Loads Stremio's page again, with our script: for leaving a room. Nothing of the room stays in the page.
    /// `Detached { closed: false }` and `Attached` follow.
    ///
    /// A page can lose the connection before it hears this, and be on its way back. It is then told as soon as it is here,
    /// and nothing else is heard of it: `Attached` comes when it has been loaded again.
    ///
    /// If a film is open, it is stopped first, so `Detached` comes about half a second later. Stremio then opens it again by
    /// itself, about where it was, and the page says so with an `open`.
    pub fn reload(&self) {
        self.0.shared.reload();
    }

    /// Loads Stremio's page again without our script, and never gives the script out again: for leaving the program.
    /// Returns when the page is gone, or after two seconds. A film that is open is opened again, as with `reload`.
    ///
    /// If the program ends without this, a film is not disturbed: within a few seconds our script hides and stops
    /// acting, and the page loads itself again once no film is open.
    pub async fn release(&self) {
        let shared = &self.0.shared;
        shared.page().released = true;
        shared.order("leave".to_owned());
        let mut attached = shared.attached.subscribe();
        if timeout(RELEASE_WITHIN, attached.wait_for(|yes| !yes))
            .await
            .is_err()
        {
            warn!("Stremio's page did not leave");
        }
    }

    pub(crate) fn shared(&self) -> &Arc<Shared> {
        &self.0.shared
    }
}

#[async_trait]
impl Page for Link {
    /// Waits for a promise and gives what it becomes. `undefined`, and anything else JSON has no word for, is `Null`.
    async fn eval(&self, js: &str) -> Result<Value, PageError> {
        let shared = &self.0.shared;
        let (number, answer) = shared.ask(js).ok_or(PageError::Detached)?;
        match timeout(EVAL_WITHIN, answer).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => Err(PageError::Detached),
            Err(_) => {
                shared.forget(number);
                Err(PageError::Timeout)
            }
        }
    }
}

type Answer = Result<Value, PageError>;

pub(crate) struct Shared {
    /// With the secret in it, for the hook in Stremio's server.
    pub script_address: String,
    streaming_address: String,
    events: mpsc::UnboundedSender<PageEvent>,
    page: Mutex<Current>,
    attached: watch::Sender<bool>,
    /// From the start of the app until `closed` was told.
    running: watch::Sender<bool>,
    film: watch::Sender<Film>,
    desktop: Desktop,
}

#[derive(Default)]
struct Current {
    connection: Option<Connection>,
    /// Counts connections and questions, so that a late word from an old page is never taken for one of the new.
    last_number: u64,
    released: bool,
    /// The port of the proxy in the Stremio that is running, see `hook.mjs`.
    proxy: Option<u16>,
    /// Its page has been here. The page comes from its server, so that one answers from then on.
    is_up: bool,
    /// `reload` was called, and no page has been loaded since.
    reload_due: bool,
}

struct Connection {
    number: u64,
    orders: mpsc::UnboundedSender<String>,
    waiting: HashMap<u64, oneshot::Sender<Answer>>,
    /// Its page came back only to be told that it has to load itself again.
    leaving: bool,
}

/// Events are sent with the lock held: their order is the order of what happened.
impl Shared {
    fn page(&self) -> MutexGuard<'_, Current> {
        self.page.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_released(&self) -> bool {
        self.page().released
    }

    fn emit(&self, event: PageEvent) {
        // Nobody listens any more when the program is ending.
        let _ = self.events.send(event);
    }

    fn order(&self, order: String) {
        if let Some(connection) = &self.page().connection {
            let _ = connection.orders.send(order);
        }
    }

    fn reload(&self) {
        let mut page = self.page();
        page.reload_due = page.is_up;
        if let Some(connection) = &page.connection {
            let _ = connection.orders.send("reload".to_owned());
        }
    }

    fn ask(&self, js: &str) -> Option<(u64, oneshot::Receiver<Answer>)> {
        let mut page = self.page();
        page.last_number += 1;
        let number = page.last_number;
        let connection = page.connection.as_mut().filter(|c| !c.leaving)?;
        let (answer, answered) = oneshot::channel();
        connection.waiting.insert(number, answer);
        let _ = connection.orders.send(format!("eval {number} {js}"));
        Some((number, answered))
    }

    fn forget(&self, number: u64) {
        if let Some(connection) = &mut self.page().connection {
            connection.waiting.remove(&number);
        }
    }

    /// Talks with a page until it goes away or another one takes its place. `again`: the page was connected before.
    pub async fn talk(&self, socket: WebSocketStream<TcpStream>, again: bool) {
        let (mut to_page, mut from_page) = socket.split();
        let Some((number, mut orders)) = self.attach(again) else {
            return;
        };
        let write = async {
            while let Some(order) = orders.recv().await {
                if to_page.send(Message::text(order)).await.is_err() {
                    break;
                }
            }
        };
        let read = async {
            loop {
                match from_page.next().await {
                    Some(Ok(Message::Text(text))) => self.heard(number, text.as_str()),
                    Some(Ok(_)) => {}
                    Some(Err(e)) => break info!("the page's connection broke: {e}"),
                    None => break,
                }
            }
        };
        tokio::select! {
            () = write => {}
            () = read => {}
        }
        self.detach(number);
    }

    fn attach(&self, again: bool) -> Option<(u64, mpsc::UnboundedReceiver<String>)> {
        let mut page = self.page();
        if page.released {
            return None;
        }
        page.reload_due &= again;
        let leaving = page.reload_due;
        // After a reload the new page can be here before the old one's end has been noticed.
        if page.connection.take().is_some_and(|old| !old.leaving) {
            self.emit(PageEvent::Detached { closed: false });
        }
        page.last_number += 1;
        let number = page.last_number;
        let (orders, receiver) = mpsc::unbounded_channel();
        if leaving {
            let _ = orders.send("reload".to_owned());
        }
        page.connection = Some(Connection {
            number,
            orders,
            waiting: HashMap::new(),
            leaving,
        });
        page.is_up = true;
        info!("attached to Stremio's page");
        self.attached.send_replace(true);
        if !leaving {
            self.emit(PageEvent::Attached);
        }
        Some((number, receiver))
    }

    fn detach(&self, number: u64) {
        let mut page = self.page();
        if let Some(gone) = page.connection.take_if(|c| c.number == number) {
            self.attached.send_replace(false);
            self.film.send_replace(Film::Stands);
            if !gone.leaving {
                self.emit(PageEvent::Detached { closed: false });
            }
        }
    }

    /// Before Stremio is started. Waits for the end of the one before it, which may have closed its window a moment ago:
    /// its `closed` must not come after this. False if it does not end.
    pub async fn opening(&self, within: Duration) -> bool {
        let mut running = self.running.subscribe();
        let ended = timeout(within, running.wait_for(|running| !running)).await;
        ended.is_ok_and(|ended| ended.is_ok())
            && self
                .running
                .send_if_modified(|running| !std::mem::replace(running, true))
    }

    pub fn opened(&self, proxy: u16) {
        let mut page = self.page();
        page.proxy = Some(proxy);
        page.is_up = false;
        page.reload_due = false;
    }

    /// Where the streaming server of our Stremio can be asked now.
    pub fn streaming_port(&self) -> Option<u16> {
        let page = self.page();
        page.proxy.filter(|_| page.is_up)
    }

    pub fn did_not_open(&self) {
        self.running.send_replace(false);
    }

    /// Stremio has ended.
    pub fn closed(&self) {
        {
            let mut page = self.page();
            page.connection = None;
            page.proxy = None;
        }
        self.attached.send_replace(false);
        self.film.send_replace(Film::Closed);
        self.emit(PageEvent::Detached { closed: true });
        self.running.send_replace(false);
    }

    /// The lock, if the page of this connection is still the one there is, and stays.
    fn page_of(&self, number: u64) -> Option<MutexGuard<'_, Current>> {
        let page = self.page();
        let connection = page.connection.as_ref()?;
        (connection.number == number && !connection.leaving).then_some(page)
    }

    fn heard(&self, from: u64, text: &str) {
        let (kind, rest) = text.split_once(' ').unwrap_or((text, ""));
        match kind {
            "send" => {
                let Ok(Some(msg)) = json::parse_msg(rest) else {
                    return warn!("message from the page dropped: not a JSON object");
                };
                if let Some(_page) = self.page_of(from) {
                    self.emit(PageEvent::Message(msg));
                }
            }
            "playing" => {
                let now = [Film::Stands, Film::Plays][usize::from(rest == "1")];
                if let Some(_page) = self.page_of(from) {
                    self.film.send_replace(now);
                }
            }
            "open" => self.desktop.open_in_browser(rest),
            "value" | "error" => {
                let (number, rest) = rest.split_once(' ').unwrap_or((rest, ""));
                let answer = if kind == "value" {
                    json::parse(rest)
                        .map_err(|e| PageError::Script(format!("the value cannot be read: {e}")))
                } else {
                    Err(PageError::Script(rest.to_owned()))
                };
                let Ok(number) = number.parse() else { return };
                // Not there any more if it took too long.
                if let Some(connection) = &mut self.page().connection
                    && let Some(waiting) = connection.waiting.remove(&number)
                {
                    let _ = waiting.send(answer);
                }
            }
            _ => warn!("the page said something unknown"),
        }
    }
}
