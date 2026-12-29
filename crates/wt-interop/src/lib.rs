//! Shared pieces of the tests against the original program. See `docs/INTEROP.md`.

pub mod devtools;
pub mod direct;
pub mod http;
pub mod log;
pub mod made_up;
pub mod mocks;
pub mod native;
pub mod page;
pub mod person;
pub mod raw;
pub mod room;
pub mod scenarios;
pub mod script;
pub mod tap;
pub mod text;
#[cfg(target_os = "linux")]
pub mod whole;
