//! The log of this run and the one before it, in the data folder.
//!
//! People send logs to each other, so nothing that lets somebody into a room or into Stremio's server may be in it. The
//! code of this program does not write such things on purpose, but the relay names its rooms, and `cloudflared` names its
//! address when it has a problem. So every line is cleaned on its way into the file.

use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use regex::{Captures, Regex};
use tracing_subscriber::EnvFilter;

use crate::settings::new_file;
use crate::system::only_for_the_user;
use crate::view::{Room, View};

/// An evening gives some kilobytes. Something that goes wrong in a loop must not fill the disk.
const FULL: usize = 5 << 20;

pub fn paths(data: &Path) -> [PathBuf; 2] {
    ["stremiowt-rs.log", "stremiowt-rs.previous.log"].map(|name| data.join(name))
}

fn open(data: &Path) -> io::Result<File> {
    let [current, previous] = paths(data);
    match current.symlink_metadata() {
        Ok(meta) if meta.is_file() && meta.len() > 0 => fs::rename(&current, previous)?,
        Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
        _ => {}
    }
    let file = new_file(&current)?;
    only_for_the_user(&file)?;
    Ok(file)
}

/// Everything `tracing` hears goes there from now on, and so do panics.
pub fn start(data: &Path) -> io::Result<()> {
    let file = open(data)?;
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn,wt_=info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(Mutex::new(Log { file, written: 0 }))
        .try_init()
        .map_err(io::Error::other)?;
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        tracing::error!("{panic}");
        print(panic);
    }));
    Ok(())
}

pub fn changes(before: &View, now: &View) {
    if now.stremio != before.stremio {
        tracing::info!(stremio = ?now.stremio, "page");
    }
    let was = before.room();
    let Some(room) = now.room() else {
        if was.is_some() {
            tracing::info!("left the room");
        }
        return;
    };

    let state = |room: &Room| {
        let state = &room.state;
        (
            state.connected,
            state.is_host,
            state.admin,
            state.members.len(),
            state.loading.len(),
            state.not_waited.len(),
        )
    };
    let current = state(room);
    if was.map(state) != Some(current) {
        let (connected, host, controls, people, loading, skipped) = current;
        tracing::info!(connected, host, controls, people, loading, skipped, "room");
    }

    let access = |room: &Room| {
        room.hosted
            .as_ref()
            .map(|ours| (ours.friends, ours.short().is_some()))
    };
    if let Some((friends, short_code)) = access(room)
        && was.and_then(access) != Some((friends, short_code))
    {
        tracing::info!(?friends, short_code, "invite");
    }

    let call = |room: &Room| {
        room.call
            .as_ref()
            .map(|call| (call.joined, call.mic, call.camera, call.people.len()))
    };
    let current = call(room);
    if current != was.and_then(call)
        && let Some((joined, mic, camera, others)) = current
    {
        tracing::info!(?joined, mic, camera, others, "call");
    }
}

struct Log {
    file: File,
    written: usize,
}

impl Write for Log {
    /// Gets a whole event at a time.
    fn write(&mut self, event: &[u8]) -> io::Result<usize> {
        if self.written < FULL {
            let text = String::from_utf8_lossy(event);
            let text = without_ways_in(&text);
            let end = b"The log is full.\n";
            if text.len() + end.len() > FULL - self.written {
                self.file.write_all(end)?;
                self.written = FULL;
            } else {
                self.file.write_all(text.as_bytes())?;
                self.written += text.len();
            }
        }
        Ok(event.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Invites, their addresses, the names of rooms, and the secrets in the addresses of `wt-stremio`. Those look like the
/// number of a torrent, which is nobody's business either.
fn without_ways_in(text: &str) -> Cow<'_, str> {
    static WAYS_IN: LazyLock<Regex> = LazyLock::new(|| {
        let ways = [
            r"\bWT-[A-Za-z0-9_-]{4,}",
            r"\b[A-Za-z0-9-]+\.trycloudflare\.com",
            r"\b(?:10|127|169\.254|172\.(?:1[6-9]|2\d|3[01])|192\.168)(?:\.\d{1,3}){2,3}:\d+",
            r#"\broom[=:/ ]+"?[0-9A-Fa-f]{6}\b"?"#,
            r"/r/[0-9A-Fa-f]{6}\b",
            r"\b[0-9A-Fa-f]{32,}\b",
        ];
        Regex::new(&ways.join("|")).unwrap()
    });
    WAYS_IN.replace_all(text, |found: &Captures| match &found[0] {
        // Where `cloudflared` asks for a tunnel, and this computer.
        known if known == "api.trycloudflare.com" || known.starts_with("127.") => known.to_owned(),
        _ => "[hidden]".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_every_way_into_a_room() {
        for (line, kept) in [
            ("got WT-eyJzIjoiaHR0cHM6 from her", "got [hidden] from her"),
            ("WT-K7MQ-2X9F", "[hidden]"),
            (
                "GET https://quiet-fake-name.trycloudflare.com/r/A1B2C3 failed",
                "GET https://[hidden][hidden] failed",
            ),
            (
                "ws://192.168.1.20:8787/r/a1b2c3?name=Ana",
                "ws://[hidden][hidden]?name=Ana",
            ),
            ("http://10.0.0.2:8787", "http://[hidden]"),
            ("http://172.20.0.2:8787", "http://[hidden]"),
            (
                r#"wt_relay::rooms: joined room="A1B2C3" name="Ana""#,
                r#"wt_relay::rooms: joined [hidden] name="Ana""#,
            ),
            ("room=A1B2C3", "[hidden]"),
            (
                "error for url (http://127.0.0.1:40123/0123456789abcdef0123456789abcdef/x/0/stats.json)",
                "error for url (http://127.0.0.1:40123/[hidden]/x/0/stats.json)",
            ),
        ] {
            assert_eq!(without_ways_in(line), kept);
        }
    }

    #[test]
    fn keeps_the_rest() {
        for line in [
            r#"Post "https://api.trycloudflare.com/tunnel": no such host"#,
            "the relay does not answer on port 8787, using another port",
            "http://127.0.0.1:11470/stats.json",
            "a room for 20 people, version 10.2.3",
        ] {
            assert_eq!(without_ways_in(line), line);
        }
    }

    #[test]
    fn has_an_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log");
        let mut log = Log {
            file: File::create(&path).unwrap(),
            written: 0,
        };
        let event = [b'x'; 1 << 16];
        for _ in 0..200 {
            assert_eq!(log.write(&event).unwrap(), event.len());
        }
        let contents = fs::read_to_string(path).unwrap();
        assert!((FULL - event.len()..=FULL).contains(&contents.len()));
        assert!(contents.ends_with("The log is full.\n"));
    }

    #[test]
    fn call_changes_do_not_include_names_or_repeat_for_every_speaker() {
        use crate::view::{Call, Caller, Joined, Place, StremioIs, Way};

        let dir = tempfile::tempdir().unwrap();
        let file = open(dir.path()).unwrap();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(Mutex::new(file))
            .finish();
        let view = |mic, talks| View {
            name: "PrivateName".into(),
            always_tunnel: false,
            stremio: StremioIs::Open,
            place: Place::Room(Box::new(Room {
                state: Default::default(),
                hosted: None,
                direct: false,
                call: Some(Call {
                    joined: Joined::Yes,
                    mic,
                    people: vec![Caller {
                        n: 1,
                        volume: None,
                        name: "PrivateCaller".into(),
                        way: Way::Relay,
                        talks,
                        camera: false,
                    }],
                    ..Call::default()
                }),
            })),
        };
        tracing::subscriber::with_default(subscriber, || {
            changes(&view(false, false), &view(true, false));
            changes(&view(true, false), &view(true, true));
        });
        let text = fs::read_to_string(&paths(dir.path())[0]).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("mic=true") && text.contains("others=1"));
        assert!(!text.contains("Private"));
    }

    #[test]
    fn a_failed_rotation_does_not_erase_the_evidence() {
        let dir = tempfile::tempdir().unwrap();
        let [current, previous] = paths(dir.path());
        fs::write(&current, "last run").unwrap();
        fs::create_dir(previous).unwrap();
        assert!(open(dir.path()).is_err());
        assert_eq!(fs::read_to_string(current).unwrap(), "last run");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn links_are_neither_followed_nor_kept_as_the_previous_log() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let [current, previous] = paths(dir.path());
        let other = dir.path().join("other");
        fs::write(&other, "not ours").unwrap();
        symlink(&other, &current).unwrap();
        open(dir.path()).unwrap().write_all(b"ours").unwrap();
        assert!(!previous.exists());
        symlink(&other, &previous).unwrap();
        open(dir.path()).unwrap();
        assert_eq!(fs::read_to_string(previous).unwrap(), "ours");
        assert_eq!(fs::read_to_string(other).unwrap(), "not ours");
    }
}
