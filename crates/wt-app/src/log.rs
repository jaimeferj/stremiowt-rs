//! The log: one file in the data folder, new at every start.
//!
//! People send logs to each other, so nothing that lets somebody into a room or into Stremio's server may be in it. The
//! code of this program does not write such things on purpose, but the relay names its rooms, and `cloudflared` names its
//! address when it has a problem. So every line is cleaned on its way into the file.

use std::borrow::Cow;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use regex::{Captures, Regex};
use tracing_subscriber::EnvFilter;

use crate::system::only_for_the_user;

/// An evening gives some kilobytes. Something that goes wrong in a loop must not fill the disk.
const FULL: usize = 5 << 20;

/// Everything `tracing` hears goes there from now on, and so do panics.
pub fn start(file: &Path) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    let file = only_for_the_user(&mut options).open(file)?;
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
            self.file.write_all(text.as_bytes())?;
            self.written += text.len();
            if self.written >= FULL {
                self.file.write_all(b"The log is full.\n")?;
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
        let size = path.metadata().unwrap().len() as usize;
        assert!((FULL..FULL + 2 * event.len()).contains(&size), "{size}");
    }
}
