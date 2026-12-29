//! The link to Stremio: it starts the user's normal Stremio with our script in its page. That is the app from Flathub on
//! Linux, and Stremio 5 on Windows. How and why: `docs/STREMIO.md`.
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

#![cfg(any(target_os = "linux", windows))]

mod link;
mod script;

#[cfg(target_os = "linux")]
mod desktop;
#[cfg(target_os = "linux")]
mod flathub;
#[cfg(target_os = "linux")]
mod hook;
#[cfg(target_os = "linux")]
mod server;
#[cfg(target_os = "linux")]
mod start;

// For Windows. The tests of these two run on Linux, with a stand-in for Stremio.
#[cfg(any(windows, test))]
mod devtools;
#[cfg(any(windows, test))]
mod launch;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
mod windows;

#[cfg(test)]
mod tests;

#[cfg(target_os = "linux")]
use flathub as system;
#[cfg(windows)]
use windows as system;

#[cfg(windows)]
pub use launch::{Stremio, StremioError};
pub use link::Link;
#[cfg(target_os = "linux")]
pub use start::{Presence, Stremio, StremioError, ours_is_open};

/// 128 random bits, for what other programs must not guess.
fn random_name() -> String {
    format!("{:032x}", rand::random::<u128>())
}
