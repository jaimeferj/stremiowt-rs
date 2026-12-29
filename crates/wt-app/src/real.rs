//! The real Stremio, through `wt-stremio`: the app from Flathub on Linux, Stremio 5 on Windows.

use std::io;
use std::sync::Arc;

use async_trait::async_trait;
use wt_i18n::Texts;
use wt_ports::Page;
use wt_stremio::Link;

use crate::program::{Connected, Connection};
use crate::stremio::{Problem, Stremio};

struct Real {
    app: wt_stremio::Stremio,
    link: Link,
}

/// Also for [`run`](crate::run): whether the Stremio that we opened the last time is still open, and has to be closed
/// first.
#[cfg(target_os = "linux")]
pub use wt_stremio::ours_is_open;

/// Stremio 5 runs once per person. One that we left open needs no waiting, because the start takes it over.
#[cfg(windows)]
pub fn ours_is_open() -> io::Result<bool> {
    Ok(false)
}

/// For [`run`](crate::run).
pub async fn connect(texts: Texts) -> Connection {
    let app = match wt_stremio::Stremio::find().await {
        Ok(app) => app,
        Err(e) => {
            tracing::warn!("no Stremio: {e}");
            return Err(texts.t(e.text()));
        }
    };
    let (link, events) = Link::open(&texts).await.map_err(|e| e.to_string())?;
    Ok(Connected {
        streaming_server: link.streaming_server(),
        stremio: Arc::new(Real { app, link }),
        page_events: events,
    })
}

#[async_trait]
impl Stremio for Real {
    fn page(&self) -> Arc<dyn Page> {
        Arc::new(self.link.clone())
    }

    async fn ours_is_open(&self) -> io::Result<bool> {
        // It reads what every process was started with.
        tokio::task::spawn_blocking(ours_is_open).await?
    }

    #[cfg(target_os = "linux")]
    async fn another_is_open(&self) -> bool {
        use wt_stremio::Presence;
        // The start waits for this.
        let within = std::time::Duration::from_secs(2);
        let presence = tokio::time::timeout(within, self.app.presence()).await;
        presence == Ok(Presence::Open)
    }

    /// Ours never opens next to one: there the start fails, and says what to do.
    #[cfg(windows)]
    async fn another_is_open(&self) -> bool {
        false
    }

    async fn start(&self) -> Result<(), Problem> {
        self.app.start(&self.link).await.map_err(|e| {
            tracing::warn!("Stremio did not start: {e}");
            Problem(e.text())
        })
    }

    fn reload(&self) {
        self.link.reload();
    }

    async fn release(&self) {
        self.link.release().await;
    }
}
