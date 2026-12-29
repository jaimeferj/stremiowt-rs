//! The real Stremio: the app from Flathub, through `wt-stremio`.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::time::timeout;
use wt_i18n::Texts;
use wt_ports::Page;
use wt_stremio::{Link, Presence};

use crate::program::{Connected, Connection};
use crate::stremio::{Problem, Stremio};

struct Flathub {
    app: wt_stremio::Stremio,
    link: Link,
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
        stremio: Arc::new(Flathub { app, link }),
        page_events: events,
    })
}

#[async_trait]
impl Stremio for Flathub {
    fn page(&self) -> Arc<dyn Page> {
        Arc::new(self.link.clone())
    }

    async fn ours_is_open(&self) -> io::Result<bool> {
        // It reads what every process was started with.
        tokio::task::spawn_blocking(wt_stremio::ours_is_open).await?
    }

    async fn another_is_open(&self) -> bool {
        // The start waits for this.
        let presence = timeout(Duration::from_secs(2), self.app.presence()).await;
        presence == Ok(Presence::Open)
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
