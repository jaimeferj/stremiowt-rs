//! .NET text rules that show on the wire: lengths in UTF-16 units, URL escaping, integer parsing, name order.

use icu_collator::{Collator, CollatorBorrowed, options::CollatorOptions};
use std::sync::OnceLock;

/// `s.Length`
pub fn len_utf16(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// `s.Substring(0, max)` when `s` is longer. Cutting a pair in half leaves U+FFFD, which is what the original
/// writes for the half it keeps.
pub fn cut_utf16(s: &str, max: usize) -> String {
    let mut used = 0;
    for (at, c) in s.char_indices() {
        if used + c.len_utf16() > max {
            let half = used < max;
            return if half {
                format!("{}\u{fffd}", &s[..at])
            } else {
                s[..at].to_owned()
            };
        }
        used += c.len_utf16();
    }
    s.to_owned()
}

/// `string.IsNullOrWhiteSpace`
pub fn is_blank(s: &str) -> bool {
    s.chars().all(char::is_whitespace)
}

/// `int.Parse`: spaces around, one sign, trailing NULs. None where it throws and `int.TryParse` leaves 0.
pub fn parse_i32(s: &str) -> Option<i32> {
    let space = |c: char| matches!(c, '\t'..='\r' | ' ');
    let t = s.trim_end_matches('\0').trim_matches(space);
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse().ok()
}

/// `Uri.EscapeDataString`
pub fn escape_url(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `Uri.UnescapeDataString`: escapes that are not valid, or not valid UTF-8, stay as they were written.
pub fn unescape_url(s: &str) -> String {
    let bytes = s.as_bytes();
    let escaped = |at: usize| -> Option<u8> {
        let hex = |b: u8| char::from(b).to_digit(16);
        (bytes.get(at) == Some(&b'%')).then_some(())?;
        Some((hex(*bytes.get(at + 1)?)? * 16 + hex(*bytes.get(at + 2)?)?) as u8)
    };
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    while at < s.len() {
        let Some(first) = escaped(at) else {
            let c = s[at..].chars().next().expect("on a character boundary");
            out.push(c);
            at += c.len_utf8();
            continue;
        };
        let len = match first {
            0..0x80 => 1,
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => 0,
        };
        let run: Option<Vec<u8>> = (0..len).map(|i| escaped(at + i * 3)).collect();
        match run.as_deref().map(std::str::from_utf8) {
            Some(Ok(c)) if !c.is_empty() => {
                out.push_str(c);
                at += len * 3;
            }
            _ => {
                out.push_str(&s[at..at + 3]);
                at += 3;
            }
        }
    }
    out
}

/// The order `OrderBy(name => name)` gives. .NET follows the host's language; this uses the root order, which is the
/// same for English and French. Names that compare equal keep their order.
pub fn sort_names(names: &mut [String]) {
    static COLLATOR: OnceLock<CollatorBorrowed<'static>> = OnceLock::new();
    let collator = COLLATOR.get_or_init(|| {
        Collator::try_new(Default::default(), CollatorOptions::default())
            .expect("the root order is built in")
    });
    names.sort_by(|a, b| collator.compare(a, b));
}

/// `Math.Round(x, 1)`
pub fn round1(x: f64) -> f64 {
    (x * 10.0).round_ties_even() / 10.0
}
