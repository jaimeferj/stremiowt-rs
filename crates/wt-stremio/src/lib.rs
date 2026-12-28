//! The link to the Stremio app from Flathub: it starts the user's normal Stremio with our script in its page.
//! How and why: `docs/STREMIO.md`.
//!
//! ```no_run
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! use std::sync::Arc;
//! use wt_stremio::{Link, Presence, Stremio};
//!
//! // Once, for as long as the program runs.
//! let (link, mut events) = Link::open(&wt_i18n::Texts::for_user(None)).await?;
//! let page: Arc<dyn wt_ports::Page> = Arc::new(link.clone());
//!
//! let stremio = Stremio::find().await?;
//! if stremio.presence().await == Presence::Open {
//!     // Only after the person has said yes.
//!     stremio.ask_to_quit().await?;
//! }
//! stremio.start(&link).await?;
//! while let Some(event) = events.recv().await {
//!     // `Detached { closed: true }`: Stremio is gone. `stremio.start(&link)` opens it again, for the same page and events.
//! }
//!
//! // Before the program ends: Stremio stays open, as a normal Stremio.
//! link.release().await;
//! # Ok(())
//! # }
//! ```

use std::io;

use async_trait::async_trait;
use tokio::sync::mpsc;
use wt_i18n::Texts;
use wt_ports::{Page, PageError, PageEvent};
use wt_protocol::Value;

/// Our end of the link: a small server on 127.0.0.1 that gives Stremio's page our script and talks with it.
///
/// It outlives Stremio, which can be closed and started again with the same `Link`. Clones are the same link.
/// This is the [`Page`] of the session, `Arc::new(link.clone())`.
#[derive(Clone)]
pub struct Link {}

impl Link {
    /// The page speaks the language of `texts`.
    ///
    /// The events start with [`Stremio::start`]. [`PageEvent::Attached`] comes the first time and after every
    /// reload; the page then has an empty panel and has to be told the panel's state again. If Stremio ends before
    /// it ever attached, there is only a `Detached { closed: true }`. A page that goes away often gives
    /// `Detached { closed: false }` first, and `closed: true` a moment later if it was Stremio that ended.
    pub async fn open(texts: &Texts) -> io::Result<(Link, mpsc::UnboundedReceiver<PageEvent>)> {
        let _ = texts;
        todo!()
    }

    /// Loads Stremio's page again, with our script: for leaving a room. Nothing of the room stays in the page.
    /// `Detached { closed: false }` and `Attached` follow. Does nothing while no page is attached.
    pub fn reload(&self) {
        todo!()
    }

    /// Loads Stremio's page again without our script, and never gives the script out again: for leaving the program.
    /// Returns when the page is gone, or after two seconds. If the program ends without this, the page finds out
    /// and does the same by itself.
    pub async fn release(&self) {
        todo!()
    }
}

#[async_trait]
impl Page for Link {
    async fn eval(&self, js: &str) -> Result<Value, PageError> {
        let _ = js;
        todo!()
    }
}

/// The Stremio app installed on this computer.
#[derive(Clone, Debug)]
pub struct Stremio {}

/// Is Stremio running?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Closed,
    /// The app is open. [`Stremio::ask_to_quit`] can close it.
    Open,
    /// Something else has the port of its streaming server (11470): another edition of Stremio, or its server alone.
    /// The app cannot work with us until that is closed, and we have no way to ask for it.
    PortTaken,
}

impl Stremio {
    /// Looks for the Flatpak, in the user's and in the system's installation.
    pub async fn find() -> Result<Stremio, StremioError> {
        todo!()
    }

    pub async fn presence(&self) -> Presence {
        todo!()
    }

    /// Asks the app to close through its own `quit` action, and waits until it has. **Only after the person agreed**:
    /// they may be watching something. Never kills anything: [`StremioError::StillOpen`] if it does not close.
    pub async fn ask_to_quit(&self) -> Result<(), StremioError> {
        todo!()
    }

    /// Starts the app with our script in its page. Also after it was closed, with the same `link`.
    ///
    /// Returns once the app is started, which is before the page is there: `Attached` says that. The app does not
    /// end with this program.
    pub async fn start(&self, link: &Link) -> Result<(), StremioError> {
        let _ = link;
        todo!()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StremioError {
    #[error("flatpak is not installed")]
    NoFlatpak,
    #[error("com.stremio.Stremio is not installed")]
    NotInstalled,
    /// See [`Presence::Open`].
    #[error("Stremio is already open")]
    AlreadyOpen,
    /// See [`Presence::PortTaken`].
    #[error("another program uses port 11470")]
    PortTaken,
    #[error("Stremio did not close")]
    StillOpen,
    #[error("Stremio did not start: {0}")]
    Start(#[from] io::Error),
}

impl StremioError {
    /// What to tell the person: a key of `wt-i18n`, without arguments.
    pub fn text(&self) -> &'static str {
        todo!()
    }
}
