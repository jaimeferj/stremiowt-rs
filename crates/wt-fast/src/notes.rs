//! What one of our apps adds to the requests of 3.6. To find out who answers it is a header, because the original reads
//! none but `Content-Length`. After that it is in the address. And the first line of what a relay of ours answers to
//! its polls.

use std::fmt;

use crate::{VERSION, in_common};

pub const HEADER: &str = "X-WT-Fast";
/// The name of the same in the address of a request.
pub const KEY: &str = "fast";

/// A note as the last part of an address. Someone between the two may drop headers they do not know, and a poll
/// without its numbers is one of 3.6: what it brings counts as arrived.
pub fn in_address(note: &impl fmt::Display) -> String {
    format!("&{KEY}={}", note.to_string().replace(' ', ""))
}

/// Where a guest is, on a poll and in the first frame of a stream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The one that both sides know.
    pub version: u32,
    /// None before the relay has given one.
    pub visit: Option<u64>,
    /// Counts the guest's polls and streams. The highest gets the messages.
    pub turn: u32,
    /// The last message that arrived.
    pub seen: u32,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            version: VERSION,
            visit: None,
            turn: 0,
            seen: 0,
        }
    }
}

/// Before the messages in the answer to a poll, each of which has a line of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Answered {
    pub visit: u64,
    /// The number of the last message in this answer, or of the last one the guest has.
    pub last: u32,
    /// How long ago each message in this answer was said, in milliseconds.
    pub ago: Vec<u32>,
}

/// On a `send`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbered {
    pub visit: u64,
    pub number: u32,
    /// How long this message waited for its turn, in milliseconds.
    pub ago: u32,
}

/// Whether the note says that the other side is one of our apps.
pub fn is_ours(note: &str) -> bool {
    Fields::read(note).is_some()
}

struct Fields<'a> {
    version: u32,
    fields: &'a str,
}

impl<'a> Fields<'a> {
    fn read(note: &'a str) -> Option<Self> {
        let (version, fields) = note.split_once(';').unwrap_or((note, ""));
        let version = in_common(version.trim().parse().ok()?)?;
        Some(Self { version, fields })
    }

    fn get(&self, key: &str) -> Option<&'a str> {
        self.fields
            .split(';')
            .filter_map(|field| field.trim().split_once('='))
            .find(|(k, _)| *k == key)
            .map(|(_, value)| value)
    }

    fn number(&self, key: &str) -> Option<u32> {
        self.get(key)?.parse().ok()
    }

    fn visit(&self) -> Option<u64> {
        read_visit(self.get("visit")?)
    }
}

pub(crate) fn read_visit(text: &str) -> Option<u64> {
    u64::from_str_radix(text, 16).ok()
}

impl Place {
    pub fn read(note: &str) -> Option<Self> {
        let fields = Fields::read(note)?;
        Some(Self {
            version: fields.version,
            visit: fields.visit(),
            turn: fields.number("turn")?,
            seen: fields.number("seen").unwrap_or(0),
        })
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}; turn={}", self.version, self.turn)?;
        match self.visit {
            Some(visit) => write!(f, "; visit={visit:x}; seen={}", self.seen),
            None => Ok(()),
        }
    }
}

impl Answered {
    pub fn read(note: &str) -> Option<Self> {
        let fields = Fields::read(note)?;
        let ago = fields.get("ago").unwrap_or("");
        Some(Self {
            visit: fields.visit()?,
            last: fields.number("last")?,
            ago: ago.split(',').filter_map(|n| n.parse().ok()).collect(),
        })
    }
}

impl fmt::Display for Answered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{VERSION}; visit={:x}; last={}", self.visit, self.last)?;
        for (at, ago) in self.ago.iter().enumerate() {
            write!(f, "{}{ago}", if at == 0 { "; ago=" } else { "," })?;
        }
        Ok(())
    }
}

impl Numbered {
    pub fn read(note: &str) -> Option<Self> {
        let fields = Fields::read(note)?;
        Some(Self {
            visit: fields.visit()?,
            number: fields.number("number")?,
            ago: fields.number("ago").unwrap_or(0),
        })
    }
}

impl fmt::Display for Numbered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { visit, number, ago } = self;
        write!(f, "{VERSION}; visit={visit:x}; number={number}; ago={ago}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back() {
        let first = Place {
            turn: 1,
            ..Place::default()
        };
        assert_eq!(first.to_string(), "2; turn=1");
        assert_eq!(Place::read("2; turn=1"), Some(first));
        let later = Place {
            visit: Some(0xab12),
            turn: 7,
            seen: 57,
            ..first
        };
        assert_eq!(later.to_string(), "2; turn=7; visit=ab12; seen=57");
        assert_eq!(Place::read(&later.to_string()), Some(later));
        for ago in [vec![], vec![12], vec![20_000, 0]] {
            let answered = Answered {
                visit: u64::MAX,
                last: 3,
                ago,
            };
            assert_eq!(Answered::read(&answered.to_string()), Some(answered));
        }
        let numbered = Numbered {
            visit: 0,
            number: 9,
            ago: 1500,
        };
        assert_eq!(Numbered::read(&numbered.to_string()), Some(numbered));
        assert_eq!(in_address(&later), "&fast=2;turn=7;visit=ab12;seen=57");
        assert_eq!(Place::read("2;turn=7;visit=ab12;seen=57"), Some(later));
    }

    #[test]
    fn both_use_the_lower_version_and_nonsense_is_not_understood() {
        for (note, version) in [
            ("1; turn=4", 1),
            ("2; turn=4", 2),
            ("3; turn=4; shoe=43", 2),
        ] {
            assert_eq!(Place::read(note).unwrap().version, version);
        }
        assert!(is_ours("1") && is_ours("3; hat") && !is_ours("0") && !is_ours(""));
        for nonsense in ["", "0; turn=1", "x; turn=1", "1", "1; turn=-1", "1; turn"] {
            assert_eq!(Place::read(nonsense), None, "{nonsense}");
        }
        assert_eq!(Answered::read("1; visit=zz; last=1"), None);
        assert_eq!(Numbered::read("1; visit=1"), None);
    }
}
