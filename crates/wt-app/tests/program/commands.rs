//! One copy at a time, and the commands that are handed to it.

use std::fs;
use std::io::{Read, Write};
use std::process::Stdio;

use crate::{Person, text, until};

const NOT_RUNNING: &str = "stremiowt-rs is not running.";

#[test]
fn nobody_there() {
    let ana = Person::new("Ana");
    for command in ["status", "leave", "controls on", "quit"] {
        assert_eq!(ana.is_refused(command), NOT_RUNNING, "{command}");
    }
    let json = ana.types("status --json");
    assert_eq!(json.status.code(), Some(1));
    assert_eq!(text(&json.stdout), "{\"running\":false}\n");
    assert_eq!(text(&json.stderr), "");

    assert_eq!(ana.types("party").status.code(), Some(2));
    assert!(ana.gets("--help").contains("stremiowt-rs join <invite>"));
    assert!(ana.gets("--version").contains("3.6"));
    // On Windows, the lock is in the folder with everything else.
    if cfg!(target_os = "linux") {
        let left = fs::read_dir(ana.home()).unwrap().count();
        assert_eq!(left, 0, "asking leaves something behind");
    }
}

#[test]
fn logs_survive_one_restart_and_asking_never_replaces_them() {
    let ana = Person::new("Ana");
    let current = ana.data().join("stremiowt-rs.log");
    let previous = ana.data().join("stremiowt-rs.previous.log");
    let paths = ana.gets("logs");
    assert!(paths.contains(&current.display().to_string()));
    assert!(paths.contains(&previous.display().to_string()));
    assert!(!current.exists() && !previous.exists());

    let (program, _) = ana.hosts();
    assert!(!ana.gets("logs").contains("INFO"));
    assert!(!previous.exists());
    ana.gets("quit");
    assert!(program.ends().success());
    let first = fs::read_to_string(&current).unwrap();
    assert!(first.contains("connected=true"), "{first}");
    assert!(!ana.gets("logs").contains("INFO"));
    assert!(!previous.exists());

    let mut last = first;
    for _ in 0..2 {
        let next = ana.starts("");
        ana.status_when("Stremio", |status| status.str("stremio") == Some("open"));
        assert_eq!(fs::read_to_string(&previous).unwrap(), last);
        ana.gets("quit");
        assert!(next.ends().success());
        last = fs::read_to_string(&current).unwrap();
        assert!(!last.contains("connected=true"));
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(previous).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[test]
fn a_room_can_open_without_a_log() {
    let ana = Person::new("Ana");
    fs::create_dir_all(ana.data().join("stremiowt-rs.log")).unwrap();
    let (program, _) = ana.hosts();
    ana.gets("quit");
    assert!(program.ends().success());
}

#[test]
fn the_log_shows_changes_not_every_update_or_what_people_say() {
    let ana = Person::new("PrivateName");
    let (mut program, invite) = ana.hosts();
    program.stremio(r#"{"type":"chat","text":"PrivateChat"}"#);
    program.stremio(r#"{"type":"panel","action":"PrivateAction"}"#);
    program.stremio(r#"{"type":"pause","time":123.456,"title":"PrivateFilm"}"#);
    program.stremio(r#"{"type":"buffer","on":true}"#);
    ana.status_when("loading", |status| {
        !status.arr("loading").unwrap().is_empty()
    });
    program.stremio(r#"{"type":"buffer","on":true,"progress":50}"#);
    program.stremio(r#"{"type":"buffer","on":false}"#);
    ana.status_when("ready", |status| status.arr("loading").unwrap().is_empty());
    ana.gets("leave");
    ana.is_refused("join PrivateInvite");
    ana.gets("quit");
    assert!(program.ends().success());

    let log = fs::read_to_string(ana.data().join("stremiowt-rs.log")).unwrap();
    for event in [
        "protocol=3.6",
        "stremio=Open",
        "host=true",
        "friends=Welcome",
        "local pause",
        "left the room",
        "invalid or disabled invite",
    ] {
        assert!(log.contains(event), "missing {event}: {log}");
    }
    assert_eq!(log.matches("loading=1").count(), 1, "{log}");
    assert!(log.split_once("loading=1").unwrap().1.contains("loading=0"));
    for secret in [
        "PrivateName",
        "PrivateChat",
        "PrivateAction",
        "PrivateFilm",
        "PrivateInvite",
        &invite[3..],
        "10.77.0.1",
    ] {
        assert!(!log.contains(secret), "{secret} in {log}");
    }
}

#[test]
fn a_second_copy_talks_to_the_first() {
    let ana = Person::new("Ana");
    let mut program = ana.starts("");
    program.says("Starting Stremio");
    ana.status_when("Stremio", |status| status.str("stremio") == Some("open"));
    assert_eq!(
        ana.gets(""),
        "Stremio is already open, with Watch Together.\n"
    );
    assert_eq!(ana.is_refused("leave"), "No room at the moment.");
    assert_eq!(ana.gets("quit"), "");
    assert_eq!(program.ends().code(), Some(0));
    assert_eq!(ana.is_refused("status"), NOT_RUNNING);
}

#[test]
fn several_started_at_once_are_one() {
    let ana = Person::new("Ana");
    let start = |_| {
        let mut command = ana.command("");
        command.stdout(Stdio::piped()).spawn().unwrap()
    };
    let mut all: Vec<_> = (0..5).map(start).collect();
    // Four hand over their command and end.
    until("one that is left", || {
        all.retain_mut(|copy| match copy.try_wait().unwrap() {
            Some(end) => {
                assert!(end.success());
                false
            }
            None => true,
        });
        (all.len() == 1).then_some(())
    });
    ana.gets("status");
    ana.gets("quit");
    assert!(all.remove(0).wait().unwrap().success());
}

/// `quit` answers when everything is over. What comes next may still meet the old one, and then takes its place.
#[test]
fn the_next_one_can_start_right_away() {
    let ana = Person::new("Ana");
    let mut program = ana.starts("");
    for _ in 0..5 {
        ana.status_when("the program", |status| status.flag("running"));
        ana.gets("quit");
        let next = ana.starts("");
        assert!(program.ends().success());
        program = next;
    }
}

#[test]
fn two_people_in_a_room() {
    let (ana, bea) = (Person::new("Ana"), Person::new("Bea"));
    let (mut hers, invite) = ana.hosts();
    hers.says("Local network only mode.");
    // As somebody else would send it.
    let _his = bea.starts(&format!("join come and see: {invite} --name Beatriz"));
    let both = |status: &wt_protocol::Msg| status.arr("people").is_some_and(|all| all.len() == 2);
    ana.status_when("Bea", both);
    let status = bea.status_when("Ana", both);
    assert!(!status.flag("host") && !status.flag("controls"));
    assert_eq!(status.str("invite"), None, "it is not theirs to give");

    assert!(ana.gets("controls on").starts_with("On:"));
    bea.status_when("the host's controls", |status| status.flag("controls"));
    assert_eq!(
        bea.is_refused("controls off"),
        "Only the host can change this."
    );
    ana.gets("controls off");
    bea.status_when("everybody's controls", |status| !status.flag("controls"));
    let status = ana.gets("status");
    assert!(status.contains("Participants: Ana, Beatriz"), "{status}");
    assert!(status.contains("Host controls: No"), "{status}");
    assert!(status.contains(&invite), "{status}");
    assert!(
        ana.is_refused(&format!("join {invite}"))
            .starts_with("You are already in a room")
    );

    bea.gets("leave");
    assert_eq!(bea.status().str("place"), Some("start"));
    assert_eq!(bea.gets(&format!("join {invite}")).lines().count(), 1);
    // The name was kept.
    let settings = fs::read_to_string(bea.data().join("settings.json")).unwrap();
    assert!(settings.contains("\"name\":\"Beatriz\""), "{settings}");
}

#[test]
fn only_the_user_can_look() {
    let ana = Person::new("Ana");
    let (_program, invite) = ana.hosts();
    let log = ana.data().join("stremiowt-rs.log");
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(ana.socket()), 0o600);
        assert_eq!(mode(ana.data()), 0o700);
        assert_eq!(mode(log.clone()), 0o600);
    }

    let log = fs::read_to_string(log).unwrap();
    assert!(log.contains("INFO"), "nothing in the log");
    let status = ana.status();
    for secret in [&invite[3..], status.str("room").unwrap(), "10.77.0.1"] {
        assert!(!log.contains(secret), "{secret} in the log:\n{log}");
    }
}

/// Whatever comes in, it goes on.
#[test]
fn nonsense_at_the_door() {
    let ana = Person::new("Ana");
    let _program = ana.starts("");
    ana.status_when("Stremio", |status| status.str("stremio") == Some("open"));
    for nonsense in [
        "\n",
        "{}\n",
        "party\n",
        "{\"args\":[1]}\n",
        "{\"args\":[\"-h\"]}\n",
    ] {
        let mut stream = ana.door();
        stream.write_all(nonsense.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(!answer.is_empty(), "{nonsense}");
    }
    // One that leaves without a word, and one that never says anything.
    drop(ana.door());
    let _silent = ana.door();
    ana.gets("status");
    ana.gets("quit");
}

/// It cannot clean up, and still the next one starts.
#[test]
fn a_killed_one_is_not_in_the_way() {
    let ana = Person::new("Ana");
    let (mut program, _) = ana.hosts();
    program.child.kill().unwrap();
    program.ends();
    assert_eq!(ana.is_refused("status"), NOT_RUNNING);
    let _next = ana.starts("");
    ana.status_when("Stremio", |status| status.str("stremio") == Some("open"));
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
