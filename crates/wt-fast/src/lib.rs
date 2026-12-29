//! What two of our apps say to each other instead of protocol 3.6. `docs/FAST.md` explains it.
//!
//! Nothing here knows about rooms or sessions: [`notes`] is what finds out and what numbers the requests of 3.6,
//! [`frames`] is what goes over a stream, [`clock`] is what time it is on the other side, and [`websocket`]
//! makes a stream out of an HTTP request. [`host`] has the only messages that 3.6 does not.

pub mod clock;
pub mod frames;
pub mod host;
pub mod notes;
mod squeeze;
pub mod websocket;

/// The highest one we know. Each side says its own, and both use the lower one.
pub const VERSION: u32 = 2;

/// The one to use with someone whose highest is `theirs`. The first is 1.
fn in_common(theirs: u32) -> Option<u32> {
    (theirs >= 1).then(|| theirs.min(VERSION))
}
