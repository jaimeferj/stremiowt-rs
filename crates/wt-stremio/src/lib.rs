//! The link to the Stremio app from Flathub: it starts the user's normal Stremio with our script in its page.
//! How and why: `docs/STREMIO.md`.
//!
//! ```no_run
//! # #[cfg(target_os = "linux")]
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! use std::sync::Arc;
//! use wt_stremio::{Link, Stremio};
//!
//! // Once, for as long as the program runs.
//! let (link, mut events) = Link::open(&wt_i18n::Texts::for_user(None)).await?;
//! let page: Arc<dyn wt_ports::Page> = Arc::new(link.clone());
//!
//! // Next to whatever is open already: another Stremio, or the original program.
//! let stremio = Stremio::find().await?;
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

// Flatpak, `/proc` and the session bus. Stremio for Windows needs another way in: `docs/WINDOWS.md`.
#![cfg(target_os = "linux")]

mod desktop;
mod link;
mod script;
mod server;
mod start;
#[cfg(test)]
mod tests;

pub use link::Link;
pub use start::{Presence, Stremio, StremioError, ours_is_open};

/// 128 random bits, for what other programs must not guess.
fn random_name() -> String {
    format!("{:032x}", rand::random::<u128>())
}
