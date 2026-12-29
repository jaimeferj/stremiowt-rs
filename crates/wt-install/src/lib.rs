//! Puts the program in its place, and takes it away again: only things with our own name, only of the person who runs it,
//! next to the original StremioWT. Why it is like this is in `docs/adr/uninstall-keeps-films-and-settings.md`, and
//! for Windows in `docs/adr/windows-install.md`.
//!
//! It contacts nobody and starts no other program, except for what removes the file of the running one on Windows. Whoever
//! calls [`uninstall`] makes sure before that neither our program nor anything else of ours that writes in these folders
//! is running, and that they cannot start meanwhile.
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
/// The program for calls. Ours looks for it next to itself.
pub const CALL: &str = "stremiowt-rs-call";
/// The folders of the original. We only look there for links into ours.
const THEIRS: [&str; 2] = ["StremioWT", "stremiowt"];
