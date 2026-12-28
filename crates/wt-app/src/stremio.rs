//! What the program needs from Stremio, so that it can run without one in the tests.

use std::sync::Arc;

use async_trait::async_trait;
use wt_ports::Page;

/// The Stremio app of this computer. Its [`wt_ports::PageEvent`]s come on a channel of their own.
#[async_trait]
pub trait Stremio: Send + Sync {
    /// Its page, the same one for as long as the program runs.
    fn page(&self) -> Arc<dyn Page>;

    async fn presence(&self) -> Result<Presence, Problem>;

    /// Only after the person agreed: they may be watching something.
    async fn ask_to_quit(&self) -> Result<(), Problem>;

    /// Also after it was closed. Returns before the page is there: `Attached` says that.
    async fn start(&self) -> Result<(), Problem>;

    /// Loads the page again, still with our script: nothing of a room stays in it.
    fn reload(&self);

    /// Loads the page again without our script: a normal Stremio stays behind.
    async fn release(&self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Closed,
    Open,
}

/// Why Stremio cannot be used. A key of `wt-i18n`, without arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Problem(pub &'static str);
