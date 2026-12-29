//! Our two uses of Stremio's page: the panel, and the session of the moment.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::watch;
use wt_i18n::Texts;
use wt_ports::{Page, PageError};
use wt_protocol::{Value, json};

use crate::view::{Place, View};

/// The page as one room sees it. Once the room is left nothing of it reaches the page any more, whatever its
/// session or roulette still had in hand.
pub struct RoomPage {
    page: Arc<dyn Page>,
    left: AtomicBool,
}

impl RoomPage {
    pub fn new(page: Arc<dyn Page>) -> Arc<Self> {
        Arc::new(RoomPage {
            page,
            left: AtomicBool::new(false),
        })
    }

    pub fn leave(&self) {
        self.left.store(true, Ordering::SeqCst);
    }
}

#[async_trait]
impl Page for RoomPage {
    async fn eval(&self, js: &str) -> Result<Value, PageError> {
        match self.left.load(Ordering::SeqCst) {
            true => Err(PageError::Detached),
            false => self.page.eval(js).await,
        }
    }
}

/// What the settings can turn off, or on by naming a server. The page shows nothing of what is off.
#[derive(Clone, Copy)]
pub struct Offers {
    pub short_codes: bool,
    pub gifs: bool,
}

/// Keeps the panel as the view is. `again` changes when a page has to be told although nothing changed.
///
/// Only the latest state counts: while the page is slow, those in between are skipped.
pub async fn keep_panel(
    page: Arc<dyn Page>,
    texts: Texts,
    offers: Offers,
    mut view: watch::Receiver<View>,
    mut again: watch::Receiver<u64>,
) {
    // The panel opens by itself once, the first time there is one, and for every question of a link.
    let (mut first, mut asked) = (true, None);
    loop {
        let changed = tokio::select! {
            changed = view.changed() => changed,
            changed = again.changed() => changed,
        };
        if changed.is_err() {
            return;
        }
        loop {
            again.mark_unchanged();
            let (mut state, asks) = {
                let view = view.borrow_and_update();
                let asks = match &view.place {
                    Place::Start(start) => start.asks,
                    _ => None,
                };
                (view.panel(&texts), asks)
            };
            state.set("open", first || (asks.is_some() && asks != asked));
            for (key, on) in [("shortCodes", offers.short_codes), ("gifs", offers.gifs)] {
                if on {
                    state.set(key, true);
                }
            }
            let Ok(state) = json::write_msg(&state) else {
                break;
            };
            match page.eval(&format!("window.__wt.panel({state})")).await {
                Ok(_) => {
                    first = false;
                    asked = asks.or(asked);
                }
                // It is told when it attaches.
                Err(PageError::Detached) => {}
                Err(PageError::Script(e)) => tracing::warn!("panel: {e}"),
                Err(PageError::Timeout) => {
                    tracing::warn!("panel: no answer, trying again");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
            }
            break;
        }
    }
}
