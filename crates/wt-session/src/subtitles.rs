//! The subtitle one person shares with the room, see `docs/SUBTITLES.md`.
//!
//! The page does everything a subtitle itself needs: reading it, finding it in Stremio's list, comparing, showing it.
//! This does what the room needs: who shared what, the text in pieces for whoever lacks it, and those who come later.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;
use tokio::task::spawn_blocking;
use tokio::time::{Instant, sleep};
use tracing::{info, warn};
use wt_protocol::room::{Subtitle, SubtitleSource};
use wt_protocol::text::cut_utf16;
use wt_protocol::{Msg, page, room};

use crate::core::{Core, Unreadable, unix_ms};

/// Bytes of text. The page has the same limit.
const MAX_TEXT: usize = 1 << 20;
/// Characters of base64 in a piece, a multiple of four. The relay takes 8192 bytes, the message around it included.
const PIECE: usize = 7920;
/// Enough for a text of [`MAX_TEXT`] that does not get any smaller.
const MAX_PIECES: usize = 180;
/// How many pieces are sent before they must be asked for again. The relay keeps 200 messages for someone who does
/// not fetch them and drops the rest.
const WINDOW: usize = 16;
const QUIET: Duration = Duration::from_secs(5);
/// How often [`QUIET`] may pass without a new piece.
const TRIES: usize = 3;
/// Several people may ask for the same piece at about the same time. Everyone gets every piece.
const JUST_SENT: Duration = Duration::from_secs(3);
const HEARD_WITHIN: Duration = Duration::from_secs(15);
/// Seconds. A number from further ahead would win over all that is shared after it.
const CLOCKS_DIFFER: i64 = 24 * 60 * 60;

/// The last subtitle that was shared.
pub(crate) struct Shared {
    what: Subtitle,
    /// We shared it, in this session.
    mine: bool,
    /// We went back to our own.
    back: bool,
    text: Option<Arc<str>>,
    /// What we last told the room about it.
    answer: Option<(String, Option<String>)>,
    /// Who can give it to others, ourselves included.
    has: BTreeSet<String>,
    /// Who has not said a word about ours yet, and since when.
    silent: HashMap<String, Instant>,
    fetching: Option<Fetching>,
    pieces: Option<Arc<[String]>>,
    to_send: BTreeSet<usize>,
    sending: bool,
    sent: HashMap<usize, Instant>,
}

/// The text on its way to us.
struct Fetching {
    /// The one person asked. Pieces of two people need not fit together.
    from: Option<String>,
    pieces: Vec<Option<String>>,
    asked_to: usize,
    /// When the last new piece came.
    news: Instant,
}

impl Fetching {
    fn next(&self) -> usize {
        let missing = self.pieces.iter().position(Option::is_none);
        missing.unwrap_or(self.pieces.len())
    }
}

impl Shared {
    fn new(what: Subtitle, mine: bool, from: &str) -> Self {
        Shared {
            what,
            mine,
            back: false,
            text: None,
            answer: None,
            has: BTreeSet::from([from.to_owned()]),
            silent: HashMap::new(),
            fetching: None,
            pieces: None,
            to_send: BTreeSet::new(),
            sending: false,
            sent: HashMap::new(),
        }
    }

    /// Whom to ask: the person who shared it if they are still there, then the others in turn.
    fn holder(&self, members: &[String], turn: usize) -> Option<String> {
        let mut have: Vec<&String> = self.has.iter().filter(|h| members.contains(h)).collect();
        have.sort_by_key(|h| **h != self.what.by);
        have.get(turn % have.len().max(1)).map(|h| (*h).clone())
    }
}

impl Core {
    /// The last subtitle shared, if it is this one.
    fn with_subtitle<T>(&self, id: &str, work: impl FnOnce(&mut Shared) -> T) -> Option<T> {
        let mut state = self.state();
        let shared = state.subtitle.as_mut()?;
        (shared.what.id == id).then(|| work(shared))
    }

    // ---- From our page ----

    pub fn on_subtitle_page(self: &Arc<Self>, kind: &str, msg: &Msg) -> Result<(), Unreadable> {
        if kind == "subtitle-share" {
            return self.share_subtitle(msg);
        }
        let id = msg.str("id").ok_or(Unreadable)?;
        match kind {
            "subtitle-need" => self.need_subtitle(id),
            "subtitle-done" => self.subtitle_done(id, msg)?,
            "subtitle-back" => {
                self.with_subtitle(id, |shared| shared.back = true);
            }
            _ => {}
        }
        Ok(())
    }

    fn share_subtitle(self: &Arc<Self>, msg: &Msg) -> Result<(), Unreadable> {
        let mut what = read(msg, new_id(), self.name.clone())?;
        let text: Option<Arc<str>> = msg.str("text").map(Arc::from);
        match (&what.source, &text) {
            (SubtitleSource::Track { .. }, None) => {}
            (SubtitleSource::Text { .. }, Some(text)) if text.len() <= MAX_TEXT => {}
            _ => return Err(Unreadable),
        }
        let others = {
            let mut state = self.state();
            // The clock too, for someone who shares before hearing what was shared earlier.
            let last = state.subtitle.as_ref().map_or(0, |s| s.what.seq);
            what.seq = last.saturating_add(1).max(unix_ms() / 1000);
            let mut shared = Shared::new(what.clone(), true, &self.name);
            shared.text = text;
            state.subtitle = Some(shared);
            state.members.clone()
        };
        info!("sharing a subtitle");
        self.to_page(&page::subtitle(&what, true, false));
        self.announce_subtitle(&what, None, others);
        Ok(())
    }

    /// Tells the room, and our page after a while who did not react at all.
    fn announce_subtitle(self: &Arc<Self>, what: &Subtitle, to: Option<&str>, people: Vec<String>) {
        self.post(&room::subtitle(what, to));
        let id = what.id.clone();
        let mine = self.with_subtitle(&id, |shared| {
            if shared.mine {
                let since = Instant::now();
                let others = people.into_iter().filter(|p| *p != self.name);
                shared.silent.extend(others.map(|p| (p, since)));
            }
            shared.mine
        });
        if mine != Some(true) {
            return;
        }
        let core = self.clone();
        self.begin(async move {
            sleep(HEARD_WITHIN).await;
            let silent = core.with_subtitle(&id, |shared| {
                let long = |_: &String, since: &mut Instant| since.elapsed() >= HEARD_WITHIN;
                let mut silent: Vec<_> = shared.silent.extract_if(long).map(|s| s.0).collect();
                silent.sort();
                silent
            });
            for who in silent.unwrap_or_default() {
                core.to_page(&page::subtitle_got(&id, &who, "silent", None));
            }
        });
    }

    fn subtitle_done(&self, id: &str, msg: &Msg) -> Result<(), Unreadable> {
        let (how, why) = outcome(msg)?;
        let text = msg.str("text").filter(|text| text.len() <= MAX_TEXT);
        let known = self.with_subtitle(id, |shared| {
            if how == "no" {
                // What came may be the wrong text.
                if !shared.mine {
                    shared.text = None;
                }
            } else {
                shared.back = false;
                shared.has.insert(self.name.clone());
                if let Some(text) = text {
                    shared.text = Some(text.into());
                }
            }
            shared.answer = Some((how.clone(), why.clone()));
        });
        if known.is_some() {
            self.post(&room::subtitle_got(id, &how, why.as_deref()));
        }
        Ok(())
    }

    /// The page starts afresh: it was reloaded.
    pub fn remind_page_of_subtitle(&self) {
        let shared = {
            let state = self.state();
            let shared = state.subtitle.as_ref();
            shared.map(|s| page::subtitle(&s.what, s.mine, s.back))
        };
        if let Some(shared) = shared {
            self.to_page(&shared);
        }
    }

    // ---- From the room ----

    pub fn on_subtitle_room(self: &Arc<Self>, kind: &str, msg: &Msg) -> Result<(), Unreadable> {
        let id = msg.str("id").ok_or(Unreadable)?;
        match kind {
            "rs-subtitle" => self.on_shared(id, msg)?,
            "rs-subtitle-get" if msg.str("to") == Some(&self.name) => {
                self.send_text(id, index(msg, "next")?);
            }
            "rs-subtitle-part" => self.on_piece(id, msg)?,
            "rs-subtitle-got" => {
                let (how, why) = outcome(msg)?;
                let from = msg.from_name();
                let mine = self.with_subtitle(id, |shared| {
                    match how.as_str() {
                        "heard" => {}
                        "no" => drop(shared.has.remove(from)),
                        _ => drop(shared.has.insert(from.to_owned())),
                    }
                    shared.silent.remove(from);
                    shared.mine
                });
                if mine == Some(true) && how != "heard" {
                    self.to_page(&page::subtitle_got(id, from, &how, why.as_deref()));
                }
            }
            // Of a later version, or a question to someone else.
            _ => {}
        }
        Ok(())
    }

    fn on_shared(self: &Arc<Self>, id: &str, msg: &Msg) -> Result<(), Unreadable> {
        if id.len() != 16 || !is_hex(id) {
            return Err(Unreadable);
        }
        let to = msg.str("to");
        // Only when it is said again can it be someone else's.
        let by = to.and(msg.str("by")).unwrap_or(msg.from_name());
        let mut what = read(msg, id.to_owned(), name(by, 32))?;
        what.seq = msg.get("seq").ok_or(Unreadable)?.to_f64()? as i64;
        if what.seq > unix_ms() / 1000 + CLOCKS_DIFFER {
            return Err(Unreadable);
        }
        let for_me = to.is_none_or(|to| to == self.name);
        let answer = {
            let mut state = self.state();
            match &mut state.subtitle {
                Some(last) if last.what.id == what.id => {
                    last.has.insert(msg.from_name().to_owned());
                    if !for_me {
                        return Ok(());
                    }
                    let last = last.answer.clone();
                    Some(last.unwrap_or_else(|| ("heard".to_owned(), None)))
                }
                Some(last) if (last.what.seq, &last.what.id) > (what.seq, &what.id) => {
                    return Ok(());
                }
                last => {
                    *last = Some(Shared::new(what.clone(), false, msg.from_name()));
                    None
                }
            }
        };
        if let Some((how, why)) = answer {
            self.post(&room::subtitle_got(id, &how, why.as_deref()));
            return Ok(());
        }
        info!("{} shared a subtitle", what.by);
        self.post(&room::subtitle_got(id, "heard", None));
        self.to_page(&page::subtitle(&what, false, false));
        Ok(())
    }

    /// One person tells a newcomer: whoever shared it, or else the first of those who have it.
    pub fn subtitle_for_newcomer(self: &Arc<Self>, who: &str) {
        let what = {
            let mut state = self.state();
            let state = &mut *state;
            let Some(shared) = &mut state.subtitle else {
                return;
            };
            // Of an earlier visit.
            shared.has.remove(who);
            if shared.holder(&state.members, 0).as_ref() != Some(&self.name) {
                return;
            }
            shared.what.clone()
        };
        self.announce_subtitle(&what, Some(who), vec![who.to_owned()]);
    }

    pub fn forget_subtitle_of(&self, who: &str) {
        if let Some(shared) = &mut self.state().subtitle {
            shared.has.remove(who);
            shared.silent.remove(who);
        }
    }

    // ---- The text, for whoever does not have it in their own list ----

    fn need_subtitle(self: &Arc<Self>, id: &str) {
        let text = self.with_subtitle(id, |shared| {
            if shared.text.is_none() {
                if shared.fetching.is_some() {
                    return None;
                }
                shared.fetching = Some(Fetching {
                    from: None,
                    pieces: Vec::new(),
                    asked_to: 0,
                    news: Instant::now(),
                });
            }
            Some(shared.text.clone())
        });
        match text.flatten() {
            Some(Some(text)) => self.to_page(&page::subtitle_text(id, &text)),
            Some(None) => drop(self.begin(self.clone().fetch_text(id.to_owned()))),
            None => {}
        }
    }

    /// Asks until the text is there, or nobody answers any more.
    async fn fetch_text(self: Arc<Self>, id: String) {
        for turn in 0..TRIES {
            let ask = {
                let mut state = self.state();
                let state = &mut *state;
                let Some(shared) = state.subtitle.as_mut().filter(|s| s.what.id == id) else {
                    return;
                };
                let holder = shared.holder(&state.members, turn);
                let Some(fetching) = &mut shared.fetching else {
                    return;
                };
                if fetching.from != holder {
                    fetching.pieces.clear();
                    fetching.from = holder.clone();
                }
                let next = fetching.next();
                fetching.asked_to = next + WINDOW;
                holder.map(|holder| room::subtitle_get(&id, &holder, next as i32))
            };
            // Everybody who had it has left.
            let Some(ask) = ask else { break };
            self.post(&ask);
            let mut asked = Instant::now();
            loop {
                sleep(QUIET.saturating_sub(asked.elapsed())).await;
                let news = self.with_subtitle(&id, |s| s.fetching.as_ref().map(|f| f.news));
                match news {
                    Some(Some(news)) if news > asked => asked = news,
                    Some(Some(_)) => break,
                    // There, or another subtitle by now.
                    _ => return,
                }
            }
        }
        if self
            .with_subtitle(&id, |shared| shared.fetching = None)
            .is_some()
        {
            warn!("nobody sent the subtitle");
            self.to_page(&page::subtitle_lost(&id));
        }
    }

    fn on_piece(&self, id: &str, msg: &Msg) -> Result<(), Unreadable> {
        let (n, of) = (index(msg, "n")?, index(msg, "of")?);
        let data = msg.str("data").ok_or(Unreadable)?;
        if n >= of || of > MAX_PIECES || data.len() > PIECE {
            return Err(Unreadable);
        }
        enum Next {
            Ask(Msg),
            Unpack(String),
        }
        let next = self.with_subtitle(id, |shared| {
            let fetching = shared.fetching.as_mut()?;
            if fetching.from.as_deref() != Some(msg.from_name()) {
                return None;
            }
            if fetching.pieces.is_empty() {
                fetching.pieces.resize(of, None);
            }
            let slot = fetching.pieces.get_mut(n).filter(|slot| slot.is_none())?;
            *slot = Some(data.to_owned());
            fetching.news = Instant::now();
            let next = fetching.next();
            if next == fetching.pieces.len() {
                let pieces = std::mem::take(&mut fetching.pieces);
                shared.fetching = None;
                return Some(Next::Unpack(pieces.into_iter().flatten().collect()));
            }
            if next < fetching.asked_to {
                return None;
            }
            fetching.asked_to = next + WINDOW;
            Some(Next::Ask(room::subtitle_get(
                id,
                msg.from_name(),
                next as i32,
            )))
        });
        match next.flatten() {
            None => {}
            Some(Next::Ask(ask)) => drop(self.post(&ask)),
            Some(Next::Unpack(packed)) => match unpack(&packed) {
                // The page checks that it is the right one.
                Some(text) => {
                    self.with_subtitle(id, |shared| shared.text = Some(text.as_str().into()));
                    self.to_page(&page::subtitle_text(id, &text));
                }
                None => {
                    warn!("the subtitle cannot be read");
                    self.to_page(&page::subtitle_lost(id));
                }
            },
        }
        Ok(())
    }

    fn send_text(self: &Arc<Self>, id: &str, from: usize) {
        let text = self.with_subtitle(id, |shared| {
            // Of what we got ourselves, only what our page has checked.
            let checked = shared.has.contains(&self.name);
            let text = shared.text.clone().filter(|_| checked)?;
            for n in from..MAX_PIECES.min(from.saturating_add(WINDOW)) {
                let sent = shared.sent.get(&n);
                if sent.is_none_or(|at| at.elapsed() >= JUST_SENT) {
                    shared.to_send.insert(n);
                }
            }
            let start = !shared.to_send.is_empty() && !std::mem::replace(&mut shared.sending, true);
            start.then_some(text)
        });
        let Some(text) = text.flatten() else { return };
        let (core, id) = (self.clone(), id.to_owned());
        self.begin(async move {
            let known = core.with_subtitle(&id, |shared| shared.pieces.is_some());
            if known == Some(false) {
                // Beside the session's loop, which has a pause to pass on meanwhile.
                let Ok(pieces) = spawn_blocking(move || pack(&text)).await else {
                    return;
                };
                core.with_subtitle(&id, |shared| shared.pieces = Some(pieces));
            }
            while let Some(piece) = core.next_piece(&id) {
                let _ = core.post_long(&piece).await;
            }
        });
    }

    fn next_piece(&self, id: &str) -> Option<Msg> {
        self.with_subtitle(id, |shared| {
            let pieces = shared.pieces.as_ref()?;
            let Some(n) = shared.to_send.pop_first().filter(|n| *n < pieces.len()) else {
                // Nothing left, or only what lies behind the end.
                shared.to_send.clear();
                shared.sending = false;
                return None;
            };
            shared.sent.insert(n, Instant::now());
            let of = pieces.len() as i32;
            Some(room::subtitle_part(id, n as i32, of, &pieces[n]))
        })?
    }
}

/// Both our page's and someone else's: only what is known, and nothing longer than it has to be.
fn read(msg: &Msg, id: String, by: String) -> Result<Subtitle, Unreadable> {
    let number = |key: &str| msg.get(key).ok_or(Unreadable)?.to_i32().or(Err(Unreadable));
    let source = match msg.str("kind") {
        Some("text") => SubtitleSource::Text {
            item_hash: msg
                .str("itemHash")
                .filter(|h| h.len() == 4 && is_hex(h))
                .map(str::to_owned),
            text_hash: msg
                .str("textHash")
                .filter(|h| h.len() == 64 && is_hex(h))
                .ok_or(Unreadable)?
                .to_owned(),
        },
        Some("track") => SubtitleSource::Track {
            at: number("at")?,
            of: number("of")?,
        },
        _ => return Err(Unreadable),
    };
    Ok(Subtitle {
        id,
        seq: 0,
        by,
        video: msg
            .str("video")
            .filter(|video| video.starts_with("#/player/") && video.len() <= 300)
            .ok_or(Unreadable)?
            .to_owned(),
        length: msg.get("length").ok_or(Unreadable)?.to_f64()?,
        name: name(msg.str("name").unwrap_or(""), 80),
        lang: name(msg.str("lang").unwrap_or(""), 20),
        source,
    })
}

/// Never an address: the page leaves them out, this is the second lock.
fn name(text: &str, max: usize) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    let text = cut_utf16(&text, max);
    let mut plain = text.to_lowercase();
    // Escaped, perhaps more than once.
    while plain.contains("%25") {
        plain = plain.replace("%25", "%");
    }
    if plain
        .replace("%3a", ":")
        .replace("%2f", "/")
        .contains("://")
    {
        return String::new();
    }
    text
}

fn outcome(msg: &Msg) -> Result<(String, Option<String>), Unreadable> {
    let how = msg.str("how").ok_or(Unreadable)?;
    if !matches!(how, "heard" | "list" | "file" | "inside" | "no") {
        return Err(Unreadable);
    }
    let word = |w: &&str| w.len() <= 16 && w.bytes().all(|b| b.is_ascii_lowercase());
    let why = msg.str("why").filter(word).map(str::to_owned);
    Ok((how.to_owned(), why))
}

fn index(msg: &Msg, key: &str) -> Result<usize, Unreadable> {
    let number = msg.get(key).ok_or(Unreadable)?.to_i32()?;
    Ok(usize::try_from(number)?)
}

fn is_hex(text: &str) -> bool {
    text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn new_id() -> String {
    format!("{:016x}", rand::random::<u64>())
}

fn pack(text: &str) -> Arc<[String]> {
    let packed = URL_SAFE_NO_PAD.encode(compress_to_vec_zlib(text.as_bytes(), 6));
    let pieces = packed.as_bytes().chunks(PIECE);
    pieces
        .map(|piece| String::from_utf8_lossy(piece).into_owned())
        .collect()
}

fn unpack(packed: &str) -> Option<String> {
    let packed = URL_SAFE_NO_PAD.decode(packed).ok()?;
    let text = decompress_to_vec_zlib_with_limit(&packed, MAX_TEXT).ok()?;
    String::from_utf8(text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text that hardly gets smaller, and never the same: a small random number generator.
    fn noise(len: usize) -> String {
        let mut x: u32 = 7;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            char::from(b' ' + (x % 95) as u8)
        };
        (0..len).map(|_| next()).collect()
    }

    #[test]
    fn a_text_comes_out_as_it_went_in() {
        for text in [
            "",
            "1\n00:00:01,000 --> 00:00:02,000\n¿Qué? 你好\n",
            &noise(MAX_TEXT),
        ] {
            let pieces = pack(text);
            assert!(pieces.len() <= MAX_PIECES, "{}", pieces.len());
            assert!(pieces.iter().all(|p| p.len() <= PIECE));
            assert_eq!(unpack(&pieces.concat()).as_deref(), Some(text));
        }
    }

    #[test]
    fn a_piece_fits_in_what_the_relay_takes() {
        let piece = room::subtitle_part(&new_id(), 179, 180, &"A".repeat(PIECE));
        assert!(wt_protocol::json::write_msg(&piece).unwrap().len() <= 8192);
    }

    #[test]
    fn a_small_message_cannot_become_a_huge_text() {
        let bomb = compress_to_vec_zlib(&vec![b'a'; MAX_TEXT + 1], 9);
        assert!(bomb.len() < 10_000);
        assert_eq!(unpack(&URL_SAFE_NO_PAD.encode(bomb)), None);
        assert_eq!(unpack("no base64!"), None);
        assert_eq!(unpack(&URL_SAFE_NO_PAD.encode("not packed")), None);
    }

    #[test]
    fn no_address_gets_into_a_name() {
        for address in [
            "https://user:key@a.example/s.srt",
            "https%3A%2f%2Fuser:key@a.example",
            "https%25253A%252F/a.example",
        ] {
            assert_eq!(name(address, 80), "");
        }
        assert_eq!(name("Ana :/ 100%25", 80), "Ana :/ 100%25");
        assert_eq!(name("Some\u{7} film\n.srt", 80), "Some film.srt");
        assert_eq!(name("abcdef", 3), "abc");
    }
}
