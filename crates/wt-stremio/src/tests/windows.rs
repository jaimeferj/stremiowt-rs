//! The link of Windows with the browser of `browser.mjs`, and its launcher with `fake-windows.sh` in the place of Stremio 5.
//! What only Windows can show is tried with the real Stremio, see `docs/WINDOWS.md`.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use tempfile::TempDir;
use tokio::time::{Instant, advance};
use wt_i18n::LANGUAGES;
use wt_ports::{Page, PageError};

use super::hook::Log;
use super::page::{FILM, Room};
use super::*;
use crate::devtools::{Coming, Script, pause_after};
use crate::launch::{Stremio, StremioError};

/// A folder with a Stremio 5. Files in it say what state it is in.
pub struct Place(TempDir);

impl Place {
    fn new(state: &[&str]) -> Place {
        let place = Place(TempDir::new().unwrap());
        let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tests/fake-windows.sh");
        std::os::unix::fs::symlink(fake, place.path("stremio")).unwrap();
        fs::create_dir_all(place.profile()).unwrap();
        for name in state {
            fs::write(place.path(name), "").unwrap();
        }
        place
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn profile(&self) -> PathBuf {
        self.path("stremio.WebView2/EBWebView")
    }

    fn stremio(&self) -> Stremio {
        Stremio::at(self.path("stremio"))
    }

    /// How often Stremio was started, and that it was always asked for the same.
    fn starts(&self) -> usize {
        let calls = fs::read_to_string(self.path("calls")).unwrap_or_default();
        assert!(calls.lines().all(|c| c == "--remote-debugging-port=0"));
        calls.lines().count()
    }

    /// It is no longer open.
    fn close(&self) {
        fs::remove_file(self.profile().join("lockfile")).unwrap();
    }

    /// Its page, outside of a link.
    async fn page(&self) -> Node {
        let page = Node::start("page.mjs", self.profile().to_str().unwrap(), "");
        let port = self.profile().join("DevToolsActivePort");
        let open = async {
            while !port.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        timeout(SOON, open).await.unwrap();
        page
    }
}

/// Our script is in the page and has not given up.
const HEARS: &str = "Object.keys(window).some(name => /^_[0-9a-f]{32}$/.test(name))";

/// What happens after the page has said all it had to say.
async fn after_messages(events: &mut mpsc::UnboundedReceiver<PageEvent>) -> PageEvent {
    loop {
        match next(events).await {
            PageEvent::Message(_) => {}
            other => return other,
        }
    }
}

fn script() -> Arc<Script> {
    Arc::new(Script::new(&Texts::new("en")))
}

impl Room {
    /// In a Stremio that was open before us, so that a test can be the person in its page.
    pub async fn on_windows() -> Room {
        let place = Place::new(&[]);
        let page = place.page().await;
        let mut room = Self::join(place, page).await;
        assert_eq!(room.page.run("page.loads").await, "2");
        room.page.run("page.loads = 1").await;
        room
    }

    async fn join(place: Place, page: Node) -> Room {
        let mut room = Self::start(place, page).await;
        assert_eq!(room.event().await, "attached");
        room
    }

    async fn start(place: Place, page: Node) -> Room {
        let (link, events) = link_on(no_desktop()).await;
        place.stremio().start_with(&link, script()).await.unwrap();
        Room {
            link,
            events,
            page,
            place: Some(place),
        }
    }

    /// The page loads again, and this is what it is answered with.
    async fn loads(&mut self, status: u32) {
        let load = format!("browser.status = {status}; location.reload()");
        self.page.run(&load).await;
        let event = match status {
            200 => "attached",
            _ => "detached false",
        };
        assert_eq!(self.event().await, event);
    }

    async fn asked(&mut self) -> String {
        self.page.run("browser.asked").await
    }
}

#[tokio::test]
async fn from_start_to_start_again() {
    let place = Place::new(&[]);
    let (stremio, script) = (place.stremio(), script());
    let (link, mut events) = link_on(no_desktop()).await;
    for starts in [1, 4] {
        stremio.start_with(&link, script.clone()).await.unwrap();
        assert_eq!(next(&mut events).await, PageEvent::Attached);
        assert_eq!(place.starts(), starts);
        assert!(link.eval("window.__wt.version").await.is_ok());

        // One is enough. Its window may be hidden, so it is asked to show itself.
        for again in 1..3 {
            stremio.start_with(&link, script.clone()).await.unwrap();
            while place.starts() < starts + again {
                tokio::task::yield_now().await;
            }
        }
        place.close();
        assert_eq!(after_messages(&mut events).await, GONE);
        assert_eq!(next(&mut events).await, CLOSED);
        assert_eq!(link.eval("1").await, Err(PageError::Detached));
    }
}

/// The original closes every Stremio and opens one of its own, whose browser has the same profile and a port we do not know.
#[tokio::test]
async fn another_program_takes_its_place() {
    let place = Place::new(&[]);
    let stremio = place.stremio();
    let (link, mut events) = link_on(no_desktop()).await;
    stremio.start_with(&link, script()).await.unwrap();
    assert_eq!(next(&mut events).await, PageEvent::Attached);

    let port = fs::read_to_string(place.profile().join("DevToolsActivePort")).unwrap();
    let ours = port.rsplit('/').next().unwrap();
    let killed = std::process::Command::new("kill").arg(ours).status();
    assert!(killed.unwrap().success());
    assert!(place.profile().join("lockfile").exists());
    assert_eq!(after_messages(&mut events).await, GONE);
    assert_eq!(next(&mut events).await, CLOSED);
    let start = stremio.start_with(&link, script()).await;
    assert!(matches!(start, Err(StremioError::AlreadyOpen)), "{start:?}");
}

#[tokio::test]
async fn a_start_that_fails_can_be_tried_again() {
    let place = Place::new(&["broken"]);
    let mut stremio = place.stremio();
    let (link, mut events) = link_on(no_desktop()).await;
    let start = stremio.start_with(&link, script()).await;
    assert!(matches!(start, Err(StremioError::Start(_))), "{start:?}");
    fs::remove_file(place.path("broken")).unwrap();

    // Somebody has opened it without us. An old file about a port does not make it ours.
    let lock = place.profile().join("lockfile");
    fs::write(&lock, "").unwrap();
    let port = place.profile().join("DevToolsActivePort");
    fs::write(&port, "1\n/devtools/browser/0").unwrap();
    let start = stremio.start_with(&link, script()).await;
    assert!(matches!(start, Err(StremioError::AlreadyOpen)), "{start:?}");
    fs::remove_file(lock).unwrap();

    fs::write(place.path("silent"), "").unwrap();
    stremio.answers_within = Duration::from_millis(500);
    let start = stremio.start_with(&link, script()).await;
    assert!(matches!(start, Err(StremioError::NoAnswer)), "{start:?}");
    fs::remove_file(place.path("silent")).unwrap();

    assert!(events.try_recv().is_err());
    stremio.answers_within = SOON;
    stremio.start_with(&link, script()).await.unwrap();
    assert_eq!(next(&mut events).await, PageEvent::Attached);
}

/// The debugger comes and goes while the page stays.
#[tokio::test]
async fn a_lost_connection_comes_back() {
    let mut room = Room::on_windows().await;
    room.play_film().await;
    room.told().await;
    room.page.run("drop()").await;
    assert_eq!(room.event().await, "detached false");
    assert_eq!(room.event().await, "attached");
    room.guest_does("{type: 'pause', time: 0}").await;
    let paused = r#"[["mpv-set-prop","pause",true]]"#;
    assert_eq!(room.told().await, paused);
    assert_eq!(room.page.run("[page.loads, page.clean]").await, "[1,null]");
}

#[tokio::test]
async fn the_program_dies_and_comes_back() {
    let mut room = Room::on_windows().await;
    room.play_film().await;
    room.told().await;
    // The old link ends here.
    room.link = link_on(no_desktop()).await.0;
    assert_eq!(room.page.run(HEARS).await, "true");
    // The page finds out by itself, and leaves the film alone.
    room.page.until(&format!("!{HEARS}")).await;
    assert_eq!(room.told().await, "[]");
    assert_eq!(room.page.run("[page.loads, page.clean]").await, "[1,null]");

    // The film is open when our script comes into the page again.
    let mut room = Room::join(room.place.unwrap(), room.page).await;
    let stopped = r#"[["mpv-set-prop","pause",true],["mpv-command","stop"]]"#;
    assert_eq!(room.told().await, stopped);
    assert_eq!(room.page.run("location.hash").await, format!("\"{FILM}\""));
    assert_eq!(room.page.run("page.loads").await, "2");
}

/// Held up for too long: the page has given the program up, which then comes back.
#[tokio::test]
async fn a_page_that_gave_up() {
    let mut room = Room::on_windows().await;
    room.page.run("browser.held = []; 0").await;
    room.page.until(&format!("!{HEARS}")).await;
    room.page.run("browser.release()").await;
    room.page.until("page.loads === 2").await;
    room.page.until(HEARS).await;
    let wait = async { while room.link.eval("1").await.is_err() {} };
    timeout(SOON, wait).await.unwrap();
}

/// The network was away for a moment while the page loaded again. Nobody can load it once more in the app.
#[tokio::test]
async fn a_page_that_did_not_come_is_asked_for_again() {
    let (log, _guard) = Log::start();
    let mut room = Room::on_windows().await;
    let home = room.page.run("location.hash").await;
    // Without an answer, and with one from a server on the way. Our connection to the browser may break in between.
    for (status, and) in [(0, ""), (502, "; drop()")] {
        room.page.run("browser.asked = 0").await;
        room.loads(status).await;
        room.page.until("browser.asked === 1").await;
        room.page.run(&format!("browser.status = 200{and}")).await;
        assert_eq!(room.event().await, "attached");
        assert_eq!(room.asked().await, "2");
        assert_eq!(room.page.run("location.hash").await, home);
    }
    let lines = log.text();
    for status in ["no answer", "502"] {
        for pause in [1, 2] {
            let line =
                format!("Stremio's page did not come ({status}, asked for again in {pause} s)");
            assert_eq!(lines.matches(&line).count(), 1, "{line}\n{lines}");
        }
    }
}

/// Stremio does it by itself until its page has said that it is up, and would show one message more for every time that we ask.
#[tokio::test]
async fn a_page_that_was_not_up_yet_is_left_to_stremio() {
    let (log, _guard) = Log::start();
    let place = Place::new(&[]);
    let mut page = place.page().await;
    page.run("browser.status = 0; location.reload()").await;
    let mut room = Room::start(place, page).await;
    // First nothing has come. Then the document has, and the network is gone before the rest of the page is there.
    for _ in 0..2 {
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(room.asked().await, "0");
        room.loads(200).await;
        room.loads(0).await;
    }
    assert!(!log.text().contains("did not come"), "{}", log.text());
    room.loads(200).await;
    room.page.run("person('app-ready')").await;
    room.loads(0).await;
    room.page.until("browser.asked === 1").await;
}

/// It was there before our script, so nobody has heard it say that it is up. What it shows tells.
#[tokio::test]
async fn a_page_that_was_there_before_us() {
    for is_drawn in [false, true] {
        let place = Place::new(&[]);
        let mut page = place.page().await;
        let away = format!("stremio.isDrawn = {is_drawn}; browser.status = 0");
        page.run(&away).await;
        let mut room = Room::start(place, page).await;
        room.page.until("page.loads === 2").await;
        if is_drawn {
            room.page.until("browser.asked === 1").await;
        } else {
            tokio::time::sleep(Duration::from_secs(3)).await;
            assert_eq!(room.asked().await, "0");
        }
    }
}

/// The answer takes longer than the next pause, and our connection to the browser breaks meanwhile.
#[tokio::test]
async fn a_page_on_its_way_is_not_asked_for_twice() {
    let mut room = Room::on_windows().await;
    room.page.run("browser.mood = 'wait'").await;
    room.loads(0).await;
    room.page.until("browser.asked === 1").await;
    room.page.run("drop()").await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(room.asked().await, "1");
    room.loads(200).await;
}

#[tokio::test]
async fn a_browser_that_refuses_is_asked_again() {
    let mut room = Room::on_windows().await;
    room.page.run("browser.mood = 'refuse'").await;
    room.loads(0).await;
    room.page.until("browser.asked === 1").await;
    room.page
        .run("browser.mood = null; browser.status = 200")
        .await;
    assert_eq!(room.event().await, "attached");
    assert_eq!(room.asked().await, "2");
}

/// The program leaves in the very second in which it would ask.
#[tokio::test]
async fn nobody_asks_after_the_release() {
    let (log, _guard) = Log::start();
    let mut room = Room::on_windows().await;
    room.loads(0).await;
    log.wait_for("asked for again in 1 s").await;
    room.page.run("browser.held = []; 0").await;
    room.page.until("browser.held.length > 0").await;
    room.link.release().await;
    room.page.run("browser.release()").await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(room.asked().await, "0");
}

/// It came while our connection to the browser was broken, so without our script. Then it has to be loaded again, and that fails.
#[tokio::test]
async fn a_page_that_came_meanwhile_starts_the_pauses_again() {
    let (log, _guard) = Log::start();
    let mut room = Room::on_windows().await;
    room.page.run("browser.mood = 'wait'").await;
    room.loads(0).await;
    room.page.until("browser.asked === 1").await;
    // Our program is back after half a second.
    let came = "browser.status = 200; browser.come(); browser.status = 0";
    let meanwhile = format!("drop(); setTimeout(() => {{ {came} }}, 50); 0");
    room.page.run(&meanwhile).await;
    room.page.until("browser.asked === 2").await;
    let first = "asked for again in 1 s";
    assert_eq!(log.text().matches(first).count(), 2, "{}", log.text());
}

/// Every new connection to the browser looks at the page at once.
#[tokio::test(start_paused = true)]
async fn only_time_ends_a_pause_or_a_slow_load() {
    let now = Instant::now();
    let mut coming = Coming {
        pause: Some((now, Duration::from_secs(4))),
        asked: Some(("the old one".to_owned(), now)),
        ..Coming::default()
    };
    for (seconds, is_due, is_leaving) in [(0, false, true), (3, false, true), (1, true, true)] {
        advance(Duration::from_secs(seconds)).await;
        for _ in 0..100 {
            assert_eq!(coming.is_due(), is_due);
            assert_eq!(coming.is_leaving("the old one"), is_leaving);
        }
    }
    advance(Duration::from_secs(56)).await;
    assert!(!coming.is_leaving("the old one"));

    coming.asked = Some(("the old one".to_owned(), Instant::now()));
    assert!(!coming.is_leaving("a new one"));
    coming.pause = Some((now, Duration::ZERO));
    assert!(!coming.is_due(), "it was the last time");
}

#[test]
fn it_is_not_asked_for_for_ever() {
    let pauses = (0..14).map(pause_after).collect::<Vec<_>>();
    assert_eq!(pauses, [1, 2, 4, 8, 16, 30, 30, 30, 30, 30, 30, 30, 0, 0]);
}

#[test]
fn every_error_has_its_texts() {
    let errors = [
        StremioError::NotInstalled,
        StremioError::AlreadyOpen,
        StremioError::NoAnswer,
        StremioError::Start(std::io::ErrorKind::Other.into()),
    ];
    for (lang, _) in LANGUAGES {
        let table = Texts::new(lang).for_page();
        for error in &errors {
            let has_it = table.iter().any(|(french, _)| *french == error.text());
            assert!(has_it, "{error}");
        }
    }
}
