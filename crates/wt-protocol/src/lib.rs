//! What StremioWT 4.2.x says on the wire, protocol version 3.6.
//!
//! No I/O here. [`json`] reads and writes JSON the way .NET 9 does in the original program, [`room`] and
//! [`page`] build every outgoing message, so shapes and key order live in one place. `docs/PROTOCOL.md`
//! explains when each message is sent.

pub mod decimal;
pub mod json;
pub mod page;
pub mod room;
pub mod text;
mod value;

pub use decimal::Decimal;
pub use value::{Msg, NotANumber, Value};

/// Sent as `v=` on every poll. The relay refuses any other value with 409.
pub const PROTOCOL_VERSION: &str = "3.6";

pub const MAX_CLIENTS_PER_ROOM: usize = 20;
/// Messages kept for one client; later ones are dropped until it polls.
pub const MAX_QUEUE: usize = 200;
/// Largest `send` body, in bytes.
pub const MAX_BODY: i32 = 8192;
/// Longest request head, in bytes.
pub const MAX_HEAD: usize = 16384;
/// Longest client id and name, in UTF-16 units.
pub const MAX_ID: usize = 64;
pub const MAX_NAME: usize = 32;
/// A client that gives no name, or a blank one.
pub const DEFAULT_NAME: &str = "Invité";

/// Playback actions. While "host controls" is on, the relay drops these from anyone but the host.
/// It is off by default, on every platform, so guests can play, pause, seek and change episode.
pub const CONTROL_TYPES: [&str; 4] = ["open", "play", "pause", "seek"];

/// Always dropped by the relay when they come from anyone but the host.
pub const HOST_ONLY_TYPES: [&str; 16] = [
    "admin",
    "wait",
    "go",
    "roulette-ask",
    "roulette-check",
    "roulette-spin",
    "roulette-open",
    "roulette-error",
    "roulette-vote-open",
    "roulette-votes",
    "roulette-vetoed",
    "roulette-request",
    "roulette-list",
    "roulette-list-clear",
    "rs-roulette-spin",
    "rs-roulette-open",
];

/// These share one allowance per client: [`FLOOD_MAX`] messages in [`FLOOD_WINDOW_SECS`] seconds.
pub const FLOOD_TYPES: [&str; 7] = [
    "chat",
    "roulette-react",
    "roulette-list-add",
    "roulette-list-remove",
    "rs-roulette-start",
    "rs-roulette-list-add",
    "rs-roulette-list-remove",
];
pub const FLOOD_MAX: usize = 5;
pub const FLOOD_WINDOW_SECS: u64 = 10;
