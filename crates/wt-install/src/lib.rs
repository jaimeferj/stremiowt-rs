//! Puts the program in its place, and takes it away again: only things with our own name, only of the person who runs it,
//! next to the original StremioWT. Why it is like this is in `docs/adr/install-from-one-file.md`, and for Windows in
//! `docs/adr/windows-install.md`.
//!
//! It contacts nobody and starts no other program. Whoever calls [`uninstall`] makes sure before that our program is not
//! running, that nothing else writes in the folders that go, and that none of it can start meanwhile.
//! The texts are for a terminal, in English like the program's help.
#![cfg(any(target_os = "linux", windows))]

mod files;
#[cfg(target_os = "linux")]
mod linux;
mod uninstall;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(windows)]
use windows as system;

pub use system::{Places, Program, install};
pub use uninstall::{Consent, uninstall, yes_in};

/// All our files have it, and nothing of the original does.
const NAME: &str = "stremiowt-rs";
