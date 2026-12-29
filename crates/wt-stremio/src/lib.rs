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

mod link;
mod script;
mod server;
mod start;
#[cfg(test)]
mod tests;

pub use link::Link;
pub use start::{Presence, Stremio, StremioError};

/// 128 random bits, for what other programs must not guess.
fn random_name() -> String {
    format!("{:032x}", rand::random::<u128>())
}
