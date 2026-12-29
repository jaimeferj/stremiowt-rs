//! It ends in order, and `cloudflared` never outlives it.

use std::fs;
use std::path::Path;

use crate::{Person, Running, until};

const SIGNALS: [&str; 3] = ["-INT", "-TERM", "-HUP"];

/// With a tunnel that says it is open, but whose address does not work.
fn hosting(person: &Person) -> Running {
    person.has_cloudflared();
    let mut program = person.starts("host");
    program.says("Your friends can't get in yet");
    program
}

fn is_gone(cloudflared: &Path) {
    until("the end of cloudflared", || {
        // A process nobody has asked about yet is still there, without a command.
        let command = fs::read(cloudflared.join("cmdline")).unwrap_or_default();
        command.is_empty().then_some(())
    });
}

#[test]
fn signals_end_it() {
    for signal in SIGNALS {
        let ana = Person::new("Ana");
        let program = ana.starts("");
        ana.status_when("Stremio", |status| status.str("stremio") == Some("open"));
        program.signal(signal);
        assert_eq!(program.ends().code(), Some(0), "{signal}");
        assert!(!ana.socket().exists());
    }
}

#[test]
fn signals_end_a_room_and_its_tunnel() {
    for signal in SIGNALS {
        let ana = Person::new("Ana");
        let program = hosting(&ana);
        let cloudflared = ana.cloudflared();
        assert!(cloudflared.exists());
        program.signal(signal);
        assert_eq!(program.ends().code(), Some(0), "{signal}");
        is_gone(&cloudflared);
    }
}

#[test]
fn leaving_ends_the_tunnel() {
    let ana = Person::new("Ana");
    let _program = hosting(&ana);
    let cloudflared = ana.cloudflared();
    assert_eq!(ana.gets("leave"), "You left the room.\n");
    is_gone(&cloudflared);
}

/// It cannot clean up, and still: no tunnel stays open, and the next one starts.
#[test]
fn killed() {
    let ana = Person::new("Ana");
    let program = hosting(&ana);
    let cloudflared = ana.cloudflared();
    program.signal("-KILL");
    program.ends();
    is_gone(&cloudflared);
    assert!(ana.socket().exists());

    let _next = ana.starts("");
    ana.status_when("Stremio", |status| status.str("stremio") == Some("open"));
}

#[test]
fn a_second_signal_does_not_wait() {
    let ana = Person::new("Ana");
    let mut program = hosting(&ana);
    let cloudflared = ana.cloudflared();
    program.stremio("stuck");
    program.signal("-INT");
    until("the room is closed", || {
        fs::read(cloudflared.join("cmdline"))
            .unwrap_or_default()
            .is_empty()
            .then_some(())
    });
    assert!(program.child.try_wait().unwrap().is_none(), "it waits");
    program.signal("-INT");
    assert_eq!(program.ends().code(), Some(130));
}

#[test]
fn stremio_is_closed() {
    let ana = Person::new("Ana");
    let mut program = ana.starts("");
    ana.status_when("Stremio", |status| status.str("stremio") == Some("open"));
    program.stremio("close");
    program.says("Stremio was closed.");
    assert_eq!(program.ends().code(), Some(0));
}
