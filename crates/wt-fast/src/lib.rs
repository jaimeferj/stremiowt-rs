//! What two of our apps say to each other instead of protocol 3.6. `docs/FAST.md` explains it.
//!
//! Nothing here knows about rooms or sessions: [`notes`] is the header that finds out and that numbers the requests
//! of 3.6, [`frames`] is what goes over a stream, [`clock`] is what time it is on the other side, and [`websocket`]
//! makes a stream out of an HTTP request.

pub mod clock;
pub mod frames;
pub mod notes;
mod squeeze;
pub mod websocket;

/// The highest one we know. Each side says its own, and both use the lower one.
pub const VERSION: u32 = 1;

/// Whether we have a version in common with someone whose highest is `theirs`. With only one so far there is nothing
/// to choose.
fn in_common(theirs: u32) -> bool {
    theirs >= 1
}
