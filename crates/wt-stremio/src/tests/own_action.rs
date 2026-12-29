//! What the person does here is not undone by what the host said before (`docs/adr/own-action-counts.md`).

use std::time::Duration;

use super::page::{FILM, Room};

const REGULAR: &str = "type: 'sync', force: false";
const NOTHING: &str = "[]";
/// The script looks four times a second at what has changed.
const LOOK: Duration = Duration::from_millis(400);

/// How the film is, what the person does, and what the host still says about how it was.
const CROSSING: [(&str, &str, &str); 3] = [
    (
        "paused: false",
        "'pause', true",
        "paused: false, time: 60100",
    ),
    (
        "paused: true",
        "'pause', false",
        "paused: true, time: 60000",
    ),
    (
        "paused: false",
        "'time-pos', 90",
        "paused: false, time: 60100",
    ),
];

impl Room {
    /// The film is at one minute, and a moment later the person does this.
    async fn person_does(&mut self, film: &str, action: &str) {
        self.page.run("skip(60000)").await;
        self.guest_does(&format!("{{type: 'go', time: 60000, {film}}}"))
            .await;
        self.page
            .run(&format!("person('mpv-set-prop', {action})"))
            .await;
        self.told().await;
    }
}

#[tokio::test]
async fn a_regular_message_that_was_on_its_way_undoes_nothing() {
    for mut room in Room::both().await {
        room.at_one_minute().await;
        for (film, action, said) in CROSSING {
            room.person_does(film, action).await;
            // With the time at which it was said, and from an original, where it is the time at which it came.
            for more in ["timed: true", "a: 1"] {
                room.guest_does(&format!("{{{REGULAR}, {said}, {more}}}"))
                    .await;
                assert_eq!(room.told().await, NOTHING, "{action}");
            }
            // The host has heard of it by now, so this is what it wants.
            room.page.run("skip(1600)").await;
            room.guest_does(&format!("{{{REGULAR}, {said}}}")).await;
            assert_ne!(room.told().await, NOTHING, "{action}");
        }
    }
}

/// It took long to come here, and says so.
#[tokio::test]
async fn a_message_counts_from_when_it_was_said() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    for (film, action, said) in CROSSING {
        room.person_does(film, action).await;
        room.page
            .run(&format!(
                "skip(4000); window.__wt.onNode({{{REGULAR}, {said}, timed: true, receivedAt: Date.now() - 4100}})"
            ))
            .await;
        assert_eq!(room.told().await, NOTHING, "{action}");
    }
}

#[tokio::test]
async fn what_somebody_wants_now_counts_at_once() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    for wanted in [
        "type: 'sync', force: true, paused: false, time: 60000",
        "type: 'go', paused: false, time: 60000",
        "type: 'play', time: 60000",
        "type: 'seek', paused: false, time: 60000",
    ] {
        room.person_does("paused: false", "'pause', true").await;
        room.guest_does(&format!("{{{wanted}}}")).await;
        let told = room.told().await;
        assert!(told.contains(r#""pause",false"#), "{wanted}: {told}");
    }
}

#[tokio::test]
async fn under_host_controls_the_regular_message_brings_a_guest_back() {
    let mut room = Room::new().await;
    room.at_one_minute().await;
    room.guest_does("{type: 'admin', on: true}").await;
    for (film, action, said) in CROSSING {
        room.person_does(film, action).await;
        room.guest_does(&format!("{{{REGULAR}, {said}}}")).await;
        assert_ne!(room.told().await, NOTHING, "{action}");
    }
}

/// They come on just after the guest has done something, which the relay may have refused. The host's regular message was ignored
/// until then, so the page asks.
#[tokio::test]
async fn a_guest_asks_where_the_host_is_when_host_controls_come_on() {
    let on = [
        "window.__wt.onNode({type: 'admin', on: true})",
        "window.__wt.onNode({type: 'status', connected: true, members: [], admin: true})",
    ];
    for mut room in Room::both().await {
        room.at_one_minute().await;
        for on in on {
            for (film, action, said) in CROSSING {
                room.person_does(film, action).await;
                // The person's action.
                room.event().await;
                room.guest_does(&format!("{{{REGULAR}, {said}}}")).await;
                assert_eq!(room.told().await, NOTHING, "{action}");
                room.silence().await;
                // It is said again and again, and asked about once.
                room.page.run(&format!("{on}; {on}")).await;
                assert_eq!(room.event().await, "need-sync", "{action}, {on}");
                room.silence().await;
                // Whatever the host says now counts.
                room.guest_does(&format!("{{{REGULAR}, {said}}}")).await;
                assert_ne!(room.told().await, NOTHING, "{action}, {on}");
                room.guest_does("{type: 'admin', on: false}").await;
            }
        }
    }
}

/// Stremio changes the address first, and loads the film a moment later. Until then the player talks about the film before.
#[tokio::test]
async fn the_next_episode_does_not_get_the_time_of_the_last() {
    for mut room in Room::both().await {
        room.play_film().await;
        room.page.run("player.tell('time-pos', 110)").await;
        assert_eq!(room.event().await, "watched");
        let next = FILM.replace("1%3A1", "1%3A2");
        for way in ["", "#/", "#/detail/series/tt0000009"] {
            if !way.is_empty() {
                // Long enough for the script to see it, and the player does not say that its film is gone.
                room.page.run(&format!("location.hash = '{way}'")).await;
                tokio::time::sleep(LOOK).await;
            }
            room.page.run(&format!("location.hash = '{next}'")).await;
            assert_eq!(room.eval("window.__wt.state()").await, "null", "{way}");
            room.page.run("person('mpv-set-prop', 'pause', true)").await;
            tokio::time::sleep(LOOK).await;
            room.silence().await;
        }
        room.play(&next).await;
        assert_eq!(room.event().await, "open");
        room.page.until("window.__wt.state()").await;
        let state = room.eval("window.__wt.state()").await;
        assert!(state.contains(&next), "{state}");
        assert!(!state.contains(r#""time":110000"#), "{state}");
    }
}
