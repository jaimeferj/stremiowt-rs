//! The program: it starts Stremio, opens or joins a room, and connects the other crates. See `docs/APP.md`.
//!
//! [`App`] is one loop that takes one thing at a time: what the page says, what the room says, what somebody asks for
//! (panel, tray, terminal, notification) and how its own slow work went. Everything shown anywhere is drawn from the
//! [`View`] it publishes, so no two places can disagree. What only exists on Linux is in [`linux`].

mod app;
pub mod command;
pub mod desktop;
#[cfg(target_os = "linux")]
pub mod linux;
mod page;
pub mod settings;
pub mod stremio;
pub mod view;

pub use app::{App, OpenRoom, Options, Remote, Request};
pub use command::{Command, Line, Talk};
pub use desktop::{Answer, Desktop};
pub use settings::Settings;
pub use stremio::{Presence, Problem, Stremio};
pub use view::View;
