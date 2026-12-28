//! The real Stremio: the app from Flathub, through `wt-stremio`.

use std::sync::Arc;

use async_trait::async_trait;
use wt_i18n::Texts;
use wt_ports::Page;
use wt_stremio::Link;

use super::Connection;
use crate::stremio::{Problem, Stremio};

struct Flathub {
    app: wt_stremio::Stremio,
    link: Link,
}

/// For [`run`](super::run).
pub async fn connect(texts: Texts) -> Connection {
    let app = match wt_stremio::Stremio::find().await {
        Ok(app) => app,
        Err(e) => {
            tracing::warn!("no Stremio: {e}");
            return Err(texts.t(e.text()));
        }
    };
    let (link, events) = Link::open(&texts).await.map_err(|e| e.to_string())?;
    Ok((Arc::new(Flathub { app, link }), events))
}

#[async_trait]
impl Stremio for Flathub {
    fn page(&self) -> Arc<dyn Page> {
        Arc::new(self.link.clone())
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
