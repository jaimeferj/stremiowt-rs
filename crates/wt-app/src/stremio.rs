//! What the program needs from Stremio, so that it can run without one in the tests.

use std::io;
use std::sync::Arc;

use async_trait::async_trait;
use wt_ports::Page;

/// The Stremio app of this computer. Its [`wt_ports::PageEvent`]s come on a channel of their own.
#[async_trait]
pub trait Stremio: Send + Sync {
    /// Its page, the same one for as long as the program runs.
    fn page(&self) -> Arc<dyn Page>;

    /// Whether one that we started is still open from last time.
    async fn ours_is_open(&self) -> io::Result<bool>;

    /// Whether one is open that is not ours.
    async fn another_is_open(&self) -> bool;

    /// Also after it was closed. One that is already open is somebody's film: it is left alone, and ours opens next to
    /// it. Returns before the page is there: `Attached` says that.
    async fn start(&self) -> Result<(), Problem>;

    /// Loads the page again, still with our script: nothing of a room stays in it.
    fn reload(&self);

    /// Loads the page again without our script: a normal Stremio stays behind.
    async fn release(&self);
}

/// Why Stremio cannot be used. A key of `wt-i18n`, without arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Problem(pub &'static str);
