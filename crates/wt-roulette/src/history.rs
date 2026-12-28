//! What someone watched, read from Stremio's library in the page.

use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use jiff::civil::{Date, DateTime, date};
use jiff::tz::{Offset, TimeZone};
use jiff::{SignedDuration, Timestamp};
use miniz_oxide::inflate::{TINFLStatus, decompress_to_vec};
use wt_protocol::Value;
use wt_protocol::text::{cut_utf16, len_utf16, parse_i32};

/// Runs in Stremio's page. Copied from the original.
pub const SCRIPT: &str = r"(()=>{const out=[],seen=new Set();
            const add=it=>{if(!it||!/^tt\d+$/.test(it._id||'')||seen.has(it._id))return;const s=it.state||{};
              if(it.type==='movie'){if(!(s.flaggedWatched||s.timesWatched>0||(s.duration>0&&s.timeOffset/s.duration>=0.85)))return;}
              else if(it.type==='series'){if(!(s.watched||s.timesWatched>0||s.flaggedWatched))return;}
              else return;
              seen.add(it._id);
              out.push({id:it._id,type:it.type,name:it.name||'',year:String(it.year||''),poster:it.poster||'',last:s.lastWatched||it._mtime||'',
                watched:s.watched||'',video:s.video_id||''});};
            for(const key of Object.keys(localStorage)){if(/^lib_[^_]+_tt\d+$/.test(key)){try{add(JSON.parse(localStorage.getItem(key)))}catch(e){}}}
            for(const key of ['library_recent','library']){try{const b=JSON.parse(localStorage.getItem(key)||'null');const items=b&&(b.items||b);
              if(items&&typeof items==='object')for(const id of Object.keys(items))add(items[id]);}catch(e){}}
            return out})()";

/// A title of the library.
#[derive(Clone, Debug, PartialEq)]
pub struct Watched {
    pub imdb: String,
    /// `movie`, `series`, or whatever the page said.
    pub kind: String,
    pub title: String,
    /// The first four characters for a film, everything for a series. Empty when unknown.
    pub year: String,
    pub poster: Option<String>,
    /// When it was last watched, in our own time zone.
    pub date: Date,
    pub episodes: i32,
    /// `S1 É2`
    pub last_episode: Option<String>,
}

/// An entry lacks a field that [`SCRIPT`] always writes. The original then gives up on the whole history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Incomplete;

impl std::fmt::Display for Incomplete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("an entry of the history is incomplete")
    }
}
impl std::error::Error for Incomplete {}

/// Reads what [`SCRIPT`] returned. Titles without a readable date count as watched `today`.
pub fn parse(page: &Value, today: Date, zone: &TimeZone) -> Result<Vec<Watched>, Incomplete> {
    let Value::Arr(entries) = page else {
        return Ok(Vec::new());
    };
    let mut history = Vec::new();
    for entry in entries.iter().filter_map(Value::as_obj) {
        let text = |key| entry.get(key).map(Value::as_str).ok_or(Incomplete);
        let Some(imdb) = text("id")? else { continue };
        let kind = entry.str("type").unwrap_or("movie");
        let year = text("year")?.unwrap_or("");
        let date = text("last")?
            .and_then(|last| local_date(last, zone))
            .unwrap_or(today);
        let series = kind == "series";
        history.push(Watched {
            imdb: imdb.to_owned(),
            kind: kind.to_owned(),
            title: text("name")?.unwrap_or(imdb).to_owned(),
            year: if kind == "movie" && len_utf16(year) >= 4 {
                cut_utf16(year, 4)
            } else {
                year.to_owned()
            },
            poster: text("poster")?.map(str::to_owned),
            date,
            episodes: if series {
                entry.str("watched").map_or(0, episodes_watched)
            } else {
                0
            },
            last_episode: entry.str("video").filter(|_| series).and_then(episode),
        });
    }
    Ok(history)
}

/// `tt123:1:8:8:<base64 of zlib>`: one bit per episode, set once watched. Unreadable is 0, but data that just stops
/// counts up to there.
fn episodes_watched(watched: &str) -> i32 {
    const BASE64: GeneralPurpose = GeneralPurpose::new(
        &STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(DecodePaddingMode::RequireCanonical),
    );
    let bits = watched.rsplit(':').next().unwrap_or(watched);
    let bits: String = bits
        .chars()
        .filter(|c| !matches!(c, ' ' | '\t' | '\r' | '\n'))
        .collect();
    let Ok(zlib) = BASE64.decode(bits) else {
        return 0;
    };
    // Two bytes of zlib header, which nobody checks.
    let Some(deflated) = zlib.get(2..) else {
        return 0;
    };
    let episodes = match decompress_to_vec(deflated) {
        Ok(episodes) => episodes,
        Err(stopped) if stopped.status == TINFLStatus::FailedCannotMakeProgress => stopped.output,
        Err(_) => return 0,
    };
    episodes.iter().map(|b| b.count_ones() as i32).sum()
}

/// `tt123:1:2` is `S1 É2`.
fn episode(video: &str) -> Option<String> {
    let mut parts = video.split(':').skip(1);
    let season = parse_i32(parts.next()?)?;
    let episode = parse_i32(parts.next()?)?;
    Some(format!("S{season} É{episode}"))
}

/// The day of an ISO 8601 date and time in `zone`; UTC when it does not say. None when unreadable.
///
/// `DateTime.TryParse` reads many more ways to write a date. JavaScript only writes these.
fn local_date(text: &str, zone: &TimeZone) -> Option<Date> {
    let mut rest = text.trim_ascii();
    let year = digits(&mut rest, 4, 4)?;
    let month = literal(&mut rest, '-').then(|| digits(&mut rest, 1, 2))??;
    let day = if literal(&mut rest, '-') {
        digits(&mut rest, 1, 2)?
    } else {
        1
    };
    let day = Date::new(year as i16, month as i8, day as i8).ok()?;
    // Year 0 exists for us, not there.
    if year == 0 {
        return None;
    }
    let mut time = day.at(0, 0, 0, 0);
    let mut offset = 0;
    if !rest.is_empty() {
        if !(literal(&mut rest, 'T') || literal(&mut rest, 't') || spaces(&mut rest)) {
            return None;
        }
        time = clock(&mut rest, day)?;
        spaces(&mut rest);
        if !(literal(&mut rest, 'Z') || literal(&mut rest, 'z') || rest.is_empty()) {
            offset = utc_offset(&mut rest)?;
        }
        if !rest.is_empty() {
            return None;
        }
    }
    let first = date(1, 1, 1);
    let last = date(9999, 12, 31);
    let shift = |time: DateTime, seconds: i32| {
        time.checked_add(SignedDuration::from_secs(seconds.into()))
            .ok()
    };
    // In UTC, a time after the last year is unreadable, but .NET takes one before the first year for a time of day.
    let mut utc = shift(time, -offset)?;
    if utc.date() < first {
        utc = shift(utc, 24 * 3600)?;
    }
    // jiff's last timestamp is a day short of the last year.
    let at = Offset::UTC.to_timestamp(utc).unwrap_or(Timestamp::MAX);
    // In our own time zone the date stays at the limit.
    let local = shift(utc, zone.to_offset(at).seconds());
    Some(local.map_or(last, |time| time.date().clamp(first, last)))
}

/// `HH:mm`, then maybe seconds and a fraction, which is rounded to seven digits as .NET does.
fn clock(rest: &mut &str, day: Date) -> Option<DateTime> {
    let hour = digits(rest, 2, 2)?;
    let minute = literal(rest, ':').then(|| digits(rest, 2, 2))??;
    let mut second = 0;
    let mut round_up = false;
    if literal(rest, ':') {
        second = digits(rest, 2, 2)?;
        if literal(rest, '.') || literal(rest, ',') {
            let fraction = run(rest);
            if fraction.is_empty() {
                return None;
            }
            // Only a carry into the next second can change the day.
            round_up = fraction.len() > 7
                && fraction[..7].bytes().all(|b| b == b'9')
                && fraction.as_bytes()[7] >= b'5';
        }
    }
    let time = jiff::civil::Time::new(hour as i8, minute as i8, second as i8, 0).ok()?;
    let time = day.to_datetime(time);
    if round_up {
        time.checked_add(jiff::SignedDuration::from_secs(1)).ok()
    } else {
        Some(time)
    }
}

/// `+02:00`, `-0500`, `-05`, in seconds; up to 14 hours.
fn utc_offset(rest: &mut &str) -> Option<i32> {
    let sign = if literal(rest, '-') {
        -1
    } else if literal(rest, '+') {
        1
    } else {
        return None;
    };
    let hhmm = run(rest);
    let (hours, minutes): (i32, i32) = match hhmm.len() {
        2 if literal(rest, ':') => (hhmm.parse().ok()?, digits(rest, 2, 2)?),
        2 => (hhmm.parse().ok()?, 0),
        4 => (hhmm[..2].parse().ok()?, hhmm[2..].parse().ok()?),
        _ => return None,
    };
    let seconds = (hours * 60 + minutes) * 60;
    (minutes < 60 && seconds <= 14 * 3600).then_some(sign * seconds)
}

fn literal(rest: &mut &str, c: char) -> bool {
    match rest.strip_prefix(c) {
        Some(after) => {
            *rest = after;
            true
        }
        None => false,
    }
}

fn spaces(rest: &mut &str) -> bool {
    let before = rest.len();
    *rest = rest.trim_ascii_start();
    rest.len() < before
}

/// Every ASCII digit at the start.
fn run<'a>(rest: &mut &'a str) -> &'a str {
    let len = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (found, after) = rest.split_at(len);
    *rest = after;
    found
}

/// A number of `min` to `max` digits, and no more after them.
fn digits(rest: &mut &str, min: usize, max: usize) -> Option<i32> {
    let found = run(rest);
    (min..=max)
        .contains(&found.len())
        .then(|| found.parse().ok())
        .flatten()
}
