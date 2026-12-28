//! What people do together, and what everyone must see.
//!
//! Host first, always. The names are Ana's and her friends'; expectations are JSON texts, see [`crate::text::fits`].

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::log::Outcome;
use crate::room::Room;

mod player;

type Run = fn(Arc<Room>) -> Pin<Box<dyn Future<Output = Outcome> + Send>>;

#[derive(Clone, Copy)]
pub struct Scenario {
    pub name: &'static str,
    pub about: &'static str,
    pub run: Run,
}

/// Turns documented `async fn name(room) { … }` into [`Scenario`]s.
macro_rules! scenarios {
    ($($(#[doc = $about:literal])+ async fn $name:ident($room:ident) $body:block)+) => {
        pub const ALL: &[$crate::scenarios::Scenario] = &[$(
            $crate::scenarios::Scenario {
                name: stringify!($name),
                about: concat!($($about),+),
                run: |room| Box::pin($name(room)),
            }
        ),+];
        $(async fn $name($room: std::sync::Arc<$crate::room::Room>) -> $crate::log::Outcome $body)+
    };
}
use scenarios;

pub fn all() -> impl Iterator<Item = &'static Scenario> {
    [player::ALL].into_iter().flatten()
}

/// Two films, each as a torrent both have.
const FILM: &str = "#/player/movie/tt0111161/tt0111161/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
