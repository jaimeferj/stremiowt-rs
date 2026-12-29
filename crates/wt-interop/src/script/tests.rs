use super::*;
use crate::text::fits;

const FILM: &str = "#/player/movie/tt0111161/tt0111161/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const V5: &str =
    "#/player/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/addon/meta/movie/tt0111161/tt0111161";

/// A page with the script in it, and what a session would hear and say.
struct Page {
    script: Script,
    now: i64,
}

impl Page {
    fn new(shell: Shell) -> Self {
        let mut script = Script::new(shell, 0);
        script.install_plain("4.2.1");
        Self { script, now: 0 }
    }

    /// One that plays the film, with nothing left to say.
    fn playing(shell: Shell, link: &str) -> Self {
        let mut page = Self::new(shell);
        page.script.go(0, link);
        page.later(3000);
        assert!(page.script.is_playing_something());
        page
    }

    /// Lets time pass, and gives what the page said since the last call.
    fn later(&mut self, ms: i64) -> Vec<String> {
        self.now += ms;
        self.script.run(self.now);
        self.script.take_said()
    }

    fn hears(&mut self, msg: &str) {
        let js = format!("window.__wt && window.__wt.onNode({msg})");
        assert_eq!(self.script.eval(self.now, &js), Answer::Undefined);
        assert!(self.script.unknown.is_empty());
    }
}

#[track_caller]
fn says(said: &[String], expected: &[&str]) {
    let right = said.len() == expected.len()
        && (said.iter().zip(expected)).all(|(text, pattern)| fits(pattern, text));
    assert!(right, "said {said:#?}\nexpected {expected:#?}");
}

#[test]
fn a_film_opened_here_is_for_everyone() {
    let mut page = Page::new(Shell::Four);
    page.script.go(0, FILM);
    says(
        &page.later(3000),
        &[
            r#"{"type":"torrent","hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","idx":0}"#,
            r##"{"type":"debug","text":"chargement de #/player/movie/tt0111161/tt0111161"}"##,
            &format!(r#"{{"type":"open","private":false,"hash":"{FILM}"}}"#),
            r#"{"type":"buffer","on":true,"progress":0,"hash":…"#,
            r#"{"type":"buffer","on":false,"hash":…"#,
        ],
    );
}

#[test]
fn a_private_link_stays_here() {
    let mut page = Page::new(Shell::Four);
    page.script
        .go(0, "#/player/movie/tt0111161/tt0111161/secret");
    let said = page.later(3000);
    assert!(
        said.contains(
            &r##"{"type":"open","private":true,"hash":"#/player/movie/tt0111161/tt0111161"}"##
                .to_owned()
        )
    );
    assert!(!said.iter().any(|text| text.contains("secret")));
}

#[test]
fn what_comes_from_the_room_does_not_go_back() {
    let mut page = Page::new(Shell::Four);
    page.hears(&format!(r#"{{"type":"open","hash":"{FILM}"}}"#));
    let said = page.later(3000);
    assert_eq!(page.script.location(), FILM);
    assert!(!said.iter().any(|text| text.contains(r#""type":"open""#)));
    // Whoever followed asks where the others are.
    assert!(said.contains(&r#"{"type":"need-sync"}"#.to_owned()));

    let hash = format!(r#""hash":"{FILM}","receivedAt":{}"#, page.now);
    page.hears(&format!(
        r#"{{"type":"seek","time":60000,"paused":false,{hash}}}"#
    ));
    assert_eq!(page.script.time(), 60_000.0);
    page.hears(&format!(r#"{{"type":"pause","time":60000,{hash}}}"#));
    assert!(page.script.paused());
    page.hears(&format!(r#"{{"type":"play","time":60000,{hash}}}"#));
    assert!(!page.script.paused());
    says(&page.later(1000), &[]);
}

#[test]
fn the_players_changes_go_to_everyone() {
    let mut page = Page::playing(Shell::Four, FILM);
    page.script.pause(page.now, true);
    page.script.pause(page.now, true);
    page.script.seek(page.now, 90_000.0);
    page.script.pause(page.now, false);
    says(
        &page.later(0),
        &[
            &format!(r#"{{"type":"pause","time":*,"hash":"{FILM}"}}"#),
            &format!(r#"{{"type":"seek","time":90000,"paused":true,"hash":"{FILM}"}}"#),
            &format!(r#"{{"type":"play","time":90000,"hash":"{FILM}"}}"#),
        ],
    );
}

#[test]
fn stremio_5_says_both_links() {
    let mut page = Page::playing(Shell::Five, V5);
    page.script.pause(page.now, true);
    says(
        &page.later(0),
        &[&format!(
            r##"{{"type":"pause","time":*,"hash":"#/player/movie/tt0111161/tt0111161","v5":"{V5}"}}"##
        )],
    );
}

#[test]
fn a_guest_under_host_controls_is_brought_back() {
    let mut page = Page::playing(Shell::Four, FILM);
    page.hears(r#"{"type":"admin","on":true,"isHost":true}"#);
    page.script.pause(page.now, true);
    assert_eq!(page.later(1000).len(), 1, "the host is free");
    page.hears(r#"{"type":"admin","on":true}"#);
    page.script.pause(page.now, false);
    says(&page.later(1000), &[r#"{"type":"need-sync"}"#]);
    page.hears(r#"{"type":"admin","on":false}"#);
    page.script.pause(page.now, true);
    says(&page.later(1000), &[r#"{"type":"pause",…"#]);
}

/// They come on just after the guest has done something, which the relay may have refused.
#[test]
fn a_guest_asks_when_host_controls_come_on_with_our_own_script() {
    const ON: [&str; 2] = [
        r#"{"type":"admin","on":true}"#,
        r#"{"type":"status","admin":true,"host":false}"#,
    ];
    for (ours, on, ms) in [
        (true, 0, 900),
        (true, 1, 900),
        (true, 0, 1600),
        (false, 0, 900),
    ] {
        let mut page = Page::playing(Shell::Four, FILM);
        page.script.ours = ours;
        page.script.pause(page.now, true);
        says(&page.later(ms), &[r#"{"type":"pause",…"#]);
        // It is said again and again, and asked about once.
        page.hears(ON[on]);
        page.hears(ON[on]);
        let asks = [r#"{"type":"need-sync"}"#];
        let expected = if ours && ms < 1500 { &asks[..] } else { &[] };
        says(&page.later(1000), expected);
    }
}

#[test]
fn an_unforced_sync_moves_only_who_is_far() {
    let mut page = Page::playing(Shell::Four, FILM);
    let sync = |page: &Page, ahead: f64, force: bool| {
        format!(
            r#"{{"type":"sync","hash":"{FILM}","paused":false,"time":{},"length":7200000,"force":{force},"receivedAt":{}}}"#,
            page.script.time() + ahead,
            page.now
        )
    };
    let start = page.script.time();
    page.hears(&sync(&page, 2000.0, false));
    assert_eq!(page.script.time(), start);
    page.hears(&sync(&page, 2000.0, true));
    assert_eq!(page.script.time(), start + 2000.0);
    page.hears(&sync(&page, 3000.0, false));
    assert_eq!(page.script.time(), start + 5000.0);
    // Another film, and nobody insists.
    page.hears(r##"{"type":"sync","hash":"#/player/movie/tt1/tt1/x","paused":true,"time":0,"force":false}"##);
    assert_eq!(page.script.location(), FILM);
    says(&page.later(0), &[]);
}

/// The page itself is tested in `wt-stremio`. Here only that the model does the same.
#[test]
fn our_own_script_closes_a_small_gap() {
    let mut page = Page::playing(Shell::Five, V5);
    let hears = |page: &mut Page, ahead: f64, paused: bool, more: &str| {
        let time = page.script.time() + ahead;
        page.hears(&format!(
            r##"{{"type":"sync","hash":"#/player/movie/tt0111161/tt0111161","paused":{paused},"time":{time},"force":false,{more}"receivedAt":{}}}"##,
            page.now
        ));
    };
    let advances = |page: &mut Page, ms: i64| {
        let from = page.script.time();
        says(&page.later(ms), &[]);
        page.script.time() - from
    };
    page.script.ours = false;
    // The original's script does not, nor does ours without knowing when it was said.
    hears(&mut page, 400.0, false, r#""timed":true,"#);
    assert_eq!(advances(&mut page, 5000), 5000.0);
    page.script.ours = true;
    hears(&mut page, 400.0, false, "");
    assert_eq!(advances(&mut page, 5000), 5000.0);

    hears(&mut page, 400.0, false, r#""timed":true,"#);
    assert_eq!(advances(&mut page, 5000).round(), 5200.0);
    // On its way, so nothing changes.
    hears(&mut page, 200.0, false, r#""timed":true,"#);
    assert_eq!(advances(&mut page, 15_000).round(), 15_200.0);
    // The host is behind, and pauses.
    hears(&mut page, -900.0, false, r#""timed":true,"#);
    assert_eq!(advances(&mut page, 1000).round(), 1000.0, "it jumped");
    hears(&mut page, -900.0, false, r#""timed":true,"#);
    assert_eq!(advances(&mut page, 1000).round(), 950.0);
    let at = page.script.time();
    hears(&mut page, -850.0, true, "");
    assert_eq!(page.script.time(), at - 850.0);
    assert_eq!(advances(&mut page, 1000), 0.0);

    // It plays again, and this film stands until then.
    let play = |page: &mut Page, ahead: f64, more: &str| {
        let time = page.script.time() + ahead;
        page.hears(&format!(
            r#"{{"type":"play","time":{time},{more}"receivedAt":{}}}"#,
            page.now
        ));
        (page.script.time() + ahead - time).round()
    };
    let clock = |page: &mut Page, host: &str| {
        page.hears(&format!(
            r#"{{"type":"status","rsClock":{host},"me":"Bea"}}"#
        ));
    };
    clock(&mut page, r#""Ana""#);
    assert_eq!(play(&mut page, 400.0, r#""timed":true,"#), 400.0);
    page.hears(r#"{"type":"pause"}"#);
    assert_eq!(play(&mut page, 250.0, r#""timed":true,"#), 0.0);
    page.hears(r#"{"type":"pause"}"#);
    assert_eq!(
        play(&mut page, 400.0, ""),
        0.0,
        "nobody knows how old it is"
    );
    clock(&mut page, "null");
    page.hears(r#"{"type":"pause"}"#);
    assert_eq!(
        play(&mut page, 400.0, r#""timed":true,"#),
        0.0,
        "an original may be here"
    );

    // One that plays at another speed than this one is not followed.
    hears(&mut page, 0.0, false, r#""timed":true,"#);
    assert_eq!(advances(&mut page, 5000).round(), 5000.0);
    hears(&mut page, 1250.0, false, r#""timed":true,"#);
    assert_eq!(advances(&mut page, 5000).round(), 5000.0);
    // What anybody else does ends it.
    hears(&mut page, 1250.0, false, r#""timed":true,"#);
    assert_eq!(advances(&mut page, 1000).round(), 1050.0);
    play(&mut page, 450.0, r#""timed":true,"#);
    assert_eq!(advances(&mut page, 5000).round(), 5000.0);
    // Without an agreement, only the short crossing protection applies.
    page.script.pause(page.now, true);
    page.later(1600);
    hears(&mut page, 0.0, false, "");
    assert!(!page.script.paused());
    // The host is somebody whom the others follow.
    hears(&mut page, 500.0, false, r#""timed":true,"#);
    assert_eq!(advances(&mut page, 1000).round(), 1050.0);
    page.hears(r#"{"type":"status","host":true}"#);
    assert_eq!(advances(&mut page, 1000).round(), 1000.0);

    // The next film has nothing to do with where the last one was.
    page.script.go(page.now, &V5.replace("aaaa", "bbbb"));
    page.later(3000);
    hears(&mut page, 500.0, false, r#""timed":true,"#);
    assert_eq!(advances(&mut page, 1000).round(), 1050.0);
    // One that is only a little faster is, as long as it lasts, and what it says may be a little wrong.
    let mut host = page.script.time();
    page.hears(r#"{"type":"play"}"#);
    for message in 0..60 {
        let wrong = if message % 2 == 0 { 29.0 } else { -29.0 };
        let ahead = host - page.script.time();
        assert!(message < 10 || ahead.abs() < 160.0, "{message}: {ahead}");
        hears(&mut page, ahead + wrong, false, r#""timed":true,"#);
        advances(&mut page, 5000);
        host += 5070.0;
    }
    // Then nothing more comes from it.
    advances(&mut page, 5000);
    assert_eq!(advances(&mut page, 5000).round(), 5000.0);

    // Nor does it matter where the last film was lined up in a pause.
    for film in [V5, &V5.replace("aaaa", "bbbb")] {
        page.script.go(page.now, film);
        page.later(3000);
        page.hears(r#"{"type":"pause","time":700}"#);
        assert_eq!(page.script.time(), 700.0);
    }
}

#[test]
fn our_own_script_stands_and_starts_with_the_room() {
    const WHERE: &str = "#/player/movie/tt0111161/tt0111161";
    let mut page = Page::playing(Shell::Five, V5);
    page.script.ours = true;
    page.hears(r#"{"type":"status","rsClock":"Ana","me":"Bea"}"#);
    let clock = |page: &mut Page, what: &str| {
        page.hears(&format!(
            r#"{{"type":"rs-clock","hash":"{WHERE}",{what},"receivedAt":{}}}"#,
            page.now
        ));
    };
    page.script.ahead(page.now, 1000.0);
    clock(&mut page, r#""what":"prepare","id":7,"time":50000"#);
    says(&page.later(1000), &[]);
    page.script.ahead(page.now, 3000.0);
    says(
        &page.later(500),
        &[r#"{"type":"rs-clock","what":"ready","id":7,"time":50000}"#],
    );
    page.hears(&format!(
        r#"{{"type":"go","hash":"{WHERE}","time":50000,"paused":false,"rsClock":{{"lead":300,"trip":80}},"receivedAt":{}}}"#,
        page.now
    ));
    page.later(290);
    assert_eq!((page.script.paused(), page.script.time()), (true, 50_000.0));
    // Who asks now hears the room's film, which plays, and not the pause.
    let state = page.script.eval(page.now, "window.__wt.state()");
    let Answer::Value(state) = state else {
        panic!("{state:?}")
    };
    assert!(
        fits(r#"{"hash":*,…"paused":false,"time":49990,…"#, &state),
        "{state}"
    );
    says(
        &page.later(1010),
        &[r#"{"type":"rs-clock","what":"started","lead":300,"trip":80,"gap":0}"#],
    );
    assert_eq!(page.script.time(), 51_000.0);

    // Whoever is ahead of the line stands until it is there, and that is not shared as a pause.
    clock(
        &mut page,
        r#""what":"meet","time":50400,"rsClock":{"lead":300,"trip":80}"#,
    );
    assert!(page.script.paused());
    page.later(890);
    assert!(page.script.paused());
    page.later(20);
    assert!(!page.script.paused());
    assert_eq!(page.script.time(), 51_010.0);
    // At most once a minute.
    clock(
        &mut page,
        r#""what":"meet","time":50400,"rsClock":{"lead":300,"trip":80}"#,
    );
    assert!(!page.script.paused());
    // Somebody at another film is not waited for.
    page.later(2000);
    page.hears(r##"{"type":"rs-clock","what":"prepare","id":8,"time":0,"hash":"#/player/movie/tt0068646/tt0068646"}"##);
    says(
        &page.later(0),
        &[r#"{"type":"rs-clock","what":"ready","id":8,"away":true}"#],
    );
}

/// So does the original's, whose pages undo it for up to five seconds.
#[test]
fn a_regular_message_on_its_way_undoes_nothing_with_our_own_script() {
    for ours in [false, true] {
        let mut page = Page::playing(Shell::Four, FILM);
        page.script.ours = ours;
        page.script.pause(page.now, true);
        for (said, late, paused) in [(100, 200, ours), (100, 3000, ours), (1600, 1700, false)] {
            page.now = 3000 + late;
            page.hears(&format!(
                r#"{{"type":"sync","hash":"{FILM}","paused":false,"time":0,"force":false,"receivedAt":{}}}"#,
                3000 + said
            ));
            assert_eq!(
                page.script.paused(),
                paused,
                "ours: {ours}, said after {said}"
            );
        }
    }
}

/// Stremio changes the address first, and loads the film a moment later.
#[test]
fn the_next_film_does_not_get_the_time_of_the_last_with_our_own_script() {
    for ours in [false, true] {
        let mut page = Page::playing(Shell::Five, V5);
        page.script.ours = ours;
        page.script
            .go(page.now, &V5.replace("tt0111161", "tt0068646"));
        page.now += 10;
        let state = (page.script).eval(page.now, "window.__wt && window.__wt.state()");
        assert_eq!(state == Answer::Value("null".into()), ours, "{state:?}");
        page.later(3000);
        let state = (page.script).eval(page.now, "window.__wt && window.__wt.state()");
        assert_ne!(state, Answer::Value("null".into()));
    }
}

#[test]
fn everyone_waits_and_goes_on_together() {
    let mut page = Page::playing(Shell::Four, FILM);
    page.hears(r#"{"type":"wait","names":["Bea"],"mine":false,"progress":{"Bea":0}}"#);
    assert!(page.script.paused());
    page.hears(&format!(
        r#"{{"type":"go","paused":false,"time":50000,"hash":"{FILM}","receivedAt":{}}}"#,
        page.now
    ));
    assert!(!page.script.paused());
    assert_eq!(page.script.time(), 50_000.0);
    says(&page.later(500), &[]);
}

#[test]
fn a_stall_is_told_once_and_its_end_too() {
    let mut page = Page::playing(Shell::Four, FILM);
    page.script.stall(page.now, true);
    says(&page.later(700), &[]);
    says(
        &page.later(2000),
        &[r#"{"type":"buffer","on":true,"progress":0,…"#],
    );
    page.script.stall(page.now, false);
    says(
        &page.later(500),
        &[r#"{"type":"buffer","on":false,"hash":"…"#],
    );
}

#[test]
fn a_film_is_watched_once_at_85_percent() {
    let mut page = Page::playing(Shell::Four, FILM);
    page.script.seek(page.now, 6_110_000.0);
    assert_eq!(page.later(1000).len(), 1);
    page.script.seek(page.now, 6_125_000.0);
    says(
        &page.later(1000),
        &[
            r#"{"type":"seek",…"#,
            r#"{"type":"watched","imdb":"tt0111161","kind":"movie"}"#,
        ],
    );
    says(&page.later(5000), &[]);
}

#[test]
fn without_the_script_the_page_says_nothing() {
    let mut page = Page::new(Shell::Four);
    page.script = Script::new(Shell::Four, 0);
    page.script.go(0, FILM);
    page.script.pause(page.now, true);
    says(&page.later(3000), &[]);
    assert_eq!(
        page.script
            .eval(page.now, "window.__wt && window.__wt.state()"),
        Answer::Undefined
    );
    page.script.eval(page.now, "somethingElse()");
    assert_eq!(page.script.unknown, ["somethingElse()"]);
}

#[test]
fn only_our_mpv_makes_a_reserve_when_waited_for() {
    for ours in [true, false] {
        let mut page = Page::playing(Shell::Five, V5);
        page.script.ours = ours;
        page.script.stall(page.now, true);
        page.later(2000);
        page.hears(r#"{"type":"wait","mine":true,"names":["toi"]}"#);
        page.script.ahead(page.now, 1500.0);
        page.script.stall(page.now, false);
        if ours {
            says(
                &page.later(500),
                &[r#"{"type":"buffer","on":true,"progress":50,…"#],
            );
            assert!(page.script.paused());
            page.script.ahead(page.now, 3000.0);
            says(
                &page.later(500),
                &[r#"{"type":"buffer","on":false,"time":…"#],
            );
        } else {
            says(
                &page.later(500),
                &[r#"{"type":"buffer","on":false,"hash":…"#],
            );
            assert!(!page.script.paused());
        }
    }
}
