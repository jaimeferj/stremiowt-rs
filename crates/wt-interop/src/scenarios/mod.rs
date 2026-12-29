//! What people do together, and what everyone must see.
//!
//! Host first, always. Expectations are JSON texts, see [`crate::text::fits`].

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::log::Outcome;
use crate::person::Person;
use crate::room::Room;

mod controls;
mod fast;
mod host;
mod links;
mod list;
mod player;
mod relay;
mod roulette;
mod subtitles;
mod talk;
mod waiting;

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
    [
        player::ALL,
        controls::ALL,
        waiting::ALL,
        talk::ALL,
        links::ALL,
        roulette::ALL,
        list::ALL,
        subtitles::ALL,
        relay::ALL,
        fast::ALL,
        host::ALL,
    ]
    .into_iter()
    .flatten()
}

/// Those that take about twenty seconds or more, the longest first.
const LONG: &[&str] = &[
    "relay_gone_from_a_poll",
    "the_host_goes_there_and_back",
    "a_host_elsewhere_vanishes",
    "someone_vanishes_while_loading",
    "relay_gone",
    "fast_drops",
    "slow_downloads",
    "host_controls_on_and_off",
    "other_answers",
    "a_shared_subtitle",
    "arriving_while_host_controls_are_on",
    "relay_polls",
    "host_keeps_everyone_in_step",
    "host_closes_stremio",
    "everyone_plays_pauses_and_seeks",
    "roulette_without_a_majority",
    "a_host_elsewhere_leaves",
];

/// The order to play several at once in: a long one that starts last keeps everyone waiting.
pub fn longest_first() -> Vec<&'static Scenario> {
    let mut all: Vec<_> = all().collect();
    all.sort_by_key(|s| LONG.iter().position(|n| *n == s.name).unwrap_or(LONG.len()));
    all
}

/// Two films as Stremio 4 links to them, each a torrent that everyone can open.
const FILM: &str = "#/player/movie/tt0111161/tt0111161/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER_FILM: &str =
    "#/player/movie/tt0068646/tt0068646/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
/// What is left of a link once its source is taken away.
const FILM_KEY: &str = "#/player/movie/tt0111161/tt0111161";
/// The first film as Stremio 5 and Stremio Web link to it.
const FILM_V5: &str =
    "#/player/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/addon/meta/movie/tt0111161/tt0111161";

/// The first of them opens a film, and everyone ends up watching it together.
async fn watch(room: &Room, everyone: &[&Arc<Person>], film: &str) -> Outcome {
    let opener = everyone[0];
    room.step(&format!("{} opens a film for everyone", opener.name));
    opener.page.go(film);
    for person in everyone {
        person
            .page
            .is("playing the film", |s| {
                s.location() == film && s.is_playing_something() && !s.paused()
            })
            .await
            .map_err(|e| format!("{}: {e}", person.name))?;
    }
    // The last `go`, and answers to whoever asked for the state.
    room.wait(1500).await;
    for person in everyone {
        person
            .page
            .is("playing on", |s| s.is_playing_something() && !s.paused())
            .await
            .map_err(|e| format!("{}: {e}", person.name))?;
    }
    room.step("everyone watches");
    Ok(())
}

/// Everyone's player is about where the first one's is.
fn together(everyone: &[&Arc<Person>]) -> Outcome {
    let at = |p: &Person| p.page.script(|s| s.time());
    let first = at(everyone[0]);
    for person in &everyone[1..] {
        let time = at(person);
        if (time - first).abs() > 1100.0 {
            return Err(format!(
                "{} is at {time} and {} at {first}",
                person.name, everyone[0].name
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_long_ones_are_first() {
        let names: Vec<_> = super::longest_first().iter().map(|s| s.name).collect();
        assert_eq!(names[..super::LONG.len()], *super::LONG);
    }
}
