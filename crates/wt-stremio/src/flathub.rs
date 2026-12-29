//! What the app from Flathub needs beside its page: the server that the page has our script from, the way to its streaming
//! server, and the person's desktop, which it cannot reach by itself when we start it.

use std::io;
use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio::sync::{mpsc, watch};
use wt_i18n::Texts;
use wt_ports::PageEvent;

use crate::Link;
use crate::desktop::{Desktop, Film};
use crate::script;
use crate::server::Server;

const PAGE: &str = include_str!("../page/linux.js");

pub async fn open(texts: &Texts) -> io::Result<(Link, mpsc::UnboundedReceiver<PageEvent>)> {
    open_on(Desktop::default(), texts).await
}

pub async fn open_on(
    desktop: Desktop,
    texts: &Texts,
) -> io::Result<(Link, mpsc::UnboundedReceiver<PageEvent>)> {
    let server = Server::bind().await?;
    let film = watch::channel(Film::Stands).0;
    let films = film.subscribe();
    let (link, events) = Link::new(Extras {
        script_address: server.script_address(),
        streaming_address: server.streaming_address(),
        app: Mutex::default(),
        film,
        desktop,
    });
    link.keep(server.run(script(texts), link.shared().clone()));
    let shared = link.shared().clone();
    link.keep(async move { shared.extras.desktop.keep_screen_on(films).await });
    Ok((link, events))
}

/// What the page loads.
pub fn script(texts: &Texts) -> String {
    script::page(PAGE, texts)
}

pub struct Extras {
    /// With the secret in it, for the hook in Stremio's server.
    pub script_address: String,
    streaming_address: String,
    app: Mutex<App>,
    film: watch::Sender<Film>,
    desktop: Desktop,
}

/// The Stremio that is running.
#[derive(Default)]
struct App {
    /// The port of its proxy, see `hook.mjs`.
    proxy: Option<u16>,
    /// Its page has been here. The page comes from its server, so that one answers from then on.
    is_up: bool,
}

impl Extras {
    fn app(&self) -> MutexGuard<'_, App> {
        self.app.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn opened(&self, proxy: u16) {
        *self.app() = App {
            proxy: Some(proxy),
            is_up: false,
        };
    }

    pub fn page_came(&self) {
        self.app().is_up = true;
    }

    pub fn page_left(&self) {
        self.film.send_replace(Film::Stands);
    }

    pub fn closed(&self) {
        self.app().proxy = None;
        self.film.send_replace(Film::Closed);
    }

    /// False if the page has said nothing that is known here.
    pub fn heard(&self, kind: &str, rest: &str) -> bool {
        match kind {
            "playing" => {
                let now = [Film::Stands, Film::Plays][usize::from(rest == "1")];
                self.film.send_replace(now);
            }
            "open" => self.desktop.open_in_browser(rest),
            _ => return false,
        }
        true
    }

    pub fn streaming_server(&self) -> String {
        self.streaming_address.clone()
    }

    /// Where the streaming server of our Stremio can be asked now.
    pub fn streaming_port(&self) -> Option<u16> {
        let app = self.app();
        app.proxy.filter(|_| app.is_up)
    }
}
