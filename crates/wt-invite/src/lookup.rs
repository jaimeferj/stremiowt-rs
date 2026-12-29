//! Short codes without a server of our own: iroh's public address lookup keeps the invite, encrypted, under a key made
//! from the code. Why, what the lookup learns and what can go wrong: docs/adr/short-codes-in-irohs-lookup.md

use std::fmt;
use std::io;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use iroh_base::SecretKey;
use iroh_dns::pkarr::{SignedPacket, Timestamp};
use rand::Rng;
use regex::Regex;
use reqwest::{Client, StatusCode, redirect};
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use tokio::task::spawn_blocking;
use tokio::time::sleep;

use crate::short::ALPHABET;
use crate::{BASE64, Invite, InviteError};

/// Keeps small signed records for some days, for anyone and without an account. Each is found by the key that signed it.
pub const LOOKUP: &str = "https://dns.iroh.link/pkarr";

/// The name of the text in a record. Whoever has the key can read it.
const NAME: &str = "r";
/// For those who ask over DNS, which we never do.
const TTL: u32 = 30;
/// What a DNS text can hold in one piece.
const PIECE: usize = 255;
/// What a guest waits at most.
const ANSWERS_WITHIN: Duration = Duration::from_secs(8);

/// An open room writes its record again every half hour, so an older one is from a program that died, or a lie of the
/// lookup. This long, because a computer's clock can be wrong by hours.
const FRESH_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// The slow function's memory in KiB and its rounds. Every program has to use the same.
const SLOW: (u32, u32) = (64 * 1024, 3);

/// Ten characters that stand for a room, and all that protects its record: what they lead to is public, only encrypted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomCode(String);

impl RoomCode {
    const LENGTH: usize = 10;

    pub fn random() -> Self {
        let mut rng = rand::rng();
        loop {
            let code: String = (0..Self::LENGTH)
                .map(|_| char::from(ALPHABET[rng.random_range(0..ALPHABET.len())]))
                .collect();
            // Now and then one looks like the other kind.
            if let Some(code) = Self::read(&code) {
                return code;
            }
        }
    }

    /// What someone typed, if it is a code and nothing else.
    pub fn read(text: &str) -> Option<Self> {
        let code: String = text
            .chars()
            // Some programs turn a hyphen into a longer dash.
            .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '\u{2010}'..='\u{2015}'))
            .map(|c| match c.to_ascii_uppercase() {
                // What people mix up when they read or say it.
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            })
            .collect();
        let is_code = code.len() == Self::LENGTH && code.bytes().all(|b| ALPHABET.contains(&b));
        // `WT` and eight more is how the original writes its own.
        (is_code && !code.starts_with("WT")).then_some(Self(code))
    }
}

impl fmt::Display for RoomCode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (first, second) = self.0.split_at(Self::LENGTH / 2);
        write!(f, "{first}-{second}")
    }
}

/// `stremiowt-rs://join/CODE`, with a code of either kind. Never `stremiowt://`, which is the original's.
pub fn link(code: &str) -> String {
    format!("stremiowt-rs://join/{code}")
}

/// The code in the first such link in a text. Anybody can write a link, so it still has to be read as a code.
pub fn code_in_link(text: &str) -> Option<&str> {
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("(?i:stremiowt-rs://join)/([A-Za-z0-9_-]+)").unwrap());
    Some(LINK.captures(text)?.get(1)?.as_str())
}

/// What a code stands for. [`InviteError::Unknown`] also when the room is closed.
pub async fn look_up(address: &str, code: &RoomCode) -> Result<Invite, InviteError> {
    let place = Place::new(address, code).await;
    let record = place.get().await?.ok_or(InviteError::Unknown)?;
    let invite = place.open(&record).ok_or_else(unusable)?;
    let age = (Timestamp::now().as_micros()).saturating_sub(record.timestamp().as_micros());
    if invite.is_empty() || u128::from(age) > FRESH_FOR.as_micros() {
        return Err(InviteError::Unknown);
    }
    Invite::from_json(&invite).ok_or_else(unusable)
}

/// The record of a room that is open here, under a new code.
pub struct Record {
    pub code: RoomCode,
    place: Place,
    may_be_there: AtomicBool,
}

struct Pauses {
    /// A record that is there is written again, in case it got lost or somebody changed it.
    again: Duration,
    /// After a failure, and twice as long each time.
    retry: Duration,
    longest_retry: Duration,
}

impl Record {
    /// Sends nothing yet.
    pub async fn new(address: &str) -> Self {
        let code = RoomCode::random();
        Self {
            place: Place::new(address, &code).await,
            code,
            may_be_there: AtomicBool::new(false),
        }
    }

    /// Keeps the invite there for as long as this runs, and says whether friends find it: at the first answer, and
    /// when that changes. Started again with another invite, the same code leads to that one.
    pub async fn keep(&self, invite: &Invite, tell: impl Fn(bool)) {
        let pauses = Pauses {
            again: Duration::from_secs(30 * 60),
            retry: Duration::from_secs(5),
            longest_retry: Duration::from_secs(2 * 60),
        };
        self.keep_with(invite, tell, &pauses).await;
    }

    async fn keep_with(&self, invite: &Invite, tell: impl Fn(bool), pauses: &Pauses) {
        let mut told = None;
        let mut say = |found| {
            if told.replace(found) != Some(found) {
                tell(found);
            }
        };
        let mut retry = pauses.retry;
        let mut was_found = false;
        loop {
            match self.write(&invite.json()).await {
                Ok(true) => {
                    was_found = true;
                    say(true);
                    retry = pauses.retry;
                    sleep(pauses.again).await;
                    continue;
                }
                Ok(false) => {
                    tracing::warn!("our short code does not lead here");
                    say(false);
                }
                Err(e) => {
                    tracing::warn!("short code: {e}");
                    // Once it is there it stays for days, also if we can't write it again now.
                    if !was_found {
                        say(false);
                    }
                }
            }
            sleep(retry).await;
            retry = (retry * 2).min(pauses.longest_retry);
        }
    }

    /// The code leads nowhere from now on. After [`Record::keep`] has been stopped.
    pub async fn close(&self) -> Result<(), InviteError> {
        if self.may_be_there.load(Ordering::Relaxed) {
            self.place.put(&self.place.seal(&[])?).await?;
        }
        Ok(())
    }

    /// Whether it is found there afterwards. The lookup says nothing when it does not keep it, as when somebody else who
    /// has the code wrote something with a later time.
    async fn write(&self, text: &str) -> Result<bool, InviteError> {
        let record = self.place.seal(text.as_bytes())?;
        self.may_be_there.store(true, Ordering::Relaxed);
        self.place.put(&record).await?;
        Ok(self.place.get().await? == Some(record))
    }
}

/// Where the record of one code is, and what it takes to read and write it.
struct Place {
    url: String,
    client: Client,
    sign: SecretKey,
    seal: LessSafeKey,
}

impl Place {
    async fn new(address: &str, code: &RoomCode) -> Self {
        let code = code.0.clone();
        // A tenth of a second of work: not on a thread that serves a room.
        let keys = spawn_blocking(move || slow(&code)).await;
        let keys = keys.expect("it does not panic, and nothing cancels it");
        let (sign, seal) = keys.split_at(32);
        let sign = SecretKey::from_bytes(sign.try_into().expect("half of 64"));
        Self {
            url: format!("{address}/{}", sign.public().to_z32()),
            client: Client::builder()
                .timeout(ANSWERS_WITHIN)
                .redirect(redirect::Policy::none())
                .build()
                .expect("as `Client::new`"),
            sign,
            seal: LessSafeKey::new(UnboundKey::new(&AES_256_GCM, seal).expect("half of 64")),
        }
    }

    fn seal(&self, text: &[u8]) -> Result<SignedPacket, InviteError> {
        let nonce: [u8; NONCE_LEN] = rand::random();
        let mut sealed = text.to_vec();
        let key = Nonce::assume_unique_for_key(nonce);
        self.seal
            .seal_in_place_append_tag(key, Aad::empty(), &mut sealed)
            .expect("an invite is not gigabytes long");
        let text = BASE64.encode([nonce.as_slice(), &sealed].concat());
        let pieces = text.as_bytes().chunks(PIECE);
        let pieces = pieces.map(|piece| str::from_utf8(piece).expect("base64 is ASCII"));
        SignedPacket::from_txt_strings(&self.sign, NAME, pieces, TTL)
            .map_err(|e| io::Error::other(e.to_string()).into())
    }

    /// Only what somebody with the code has sealed.
    fn open(&self, record: &SignedPacket) -> Option<Vec<u8>> {
        let mut sealed = BASE64.decode(record.txt_records(NAME).concat()).ok()?;
        let nonce = Nonce::try_assume_unique_for_key(sealed.get(..NONCE_LEN)?).ok()?;
        let text = self
            .seal
            .open_within(nonce, Aad::empty(), &mut sealed, NONCE_LEN..);
        Some(text.ok()?.to_vec())
    }

    async fn put(&self, record: &SignedPacket) -> Result<(), InviteError> {
        let request = self.client.put(&self.url).body(record.to_relay_payload());
        request.send().await?.error_for_status()?;
        Ok(())
    }

    async fn get(&self) -> Result<Option<SignedPacket>, InviteError> {
        let answer = self.client.get(&self.url).send().await?;
        if answer.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let mut answer = answer.error_for_status()?;
        let mut body = Vec::new();
        while let Some(chunk) = answer.chunk().await? {
            body.extend_from_slice(&chunk);
            if body.len() > SignedPacket::MAX_BYTES {
                return Err(unusable());
            }
        }
        SignedPacket::from_relay_payload(&self.sign.public(), &body)
            .map(Some)
            .map_err(|_| unusable())
    }
}

/// So slow, and with so much memory, that nobody can try all codes. The memory is given back at once.
fn slow(code: &str) -> [u8; 64] {
    let (memory, rounds) = SLOW;
    let mut keys = [0; 64];
    let params = Params::new(memory, rounds, 1, Some(keys.len())).expect("within the limits");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(code.as_bytes(), b"a room by its short code", &mut keys)
        .expect("within the limits");
    keys
}

fn unusable() -> InviteError {
    let text = "the address lookup gave an unusable answer";
    io::Error::new(io::ErrorKind::InvalidData, text).into()
}

#[cfg(test)]
#[path = "../tests/stand_in/mod.rs"]
mod stand_in;

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use tokio::time::{Instant, timeout};
    use wt_protocol::Msg;

    use super::stand_in::StandIn;
    use super::*;

    const SOON: Pauses = Pauses {
        again: Duration::from_millis(20),
        retry: Duration::from_millis(5),
        longest_retry: Duration::from_millis(20),
    };

    fn invite(name: &str) -> Invite {
        Invite {
            server: Some(format!("https://{name}.trycloudflare.com")),
            room: "A1B2C3".into(),
            direct: Some(Msg::new().with("i", "a-key")),
        }
    }

    /// Keeps the invite there until `done`, and returns what was told.
    async fn keep(record: &Record, name: &str, done: impl Fn(&[bool]) -> bool) -> Vec<bool> {
        let invite = invite(name);
        let told = Mutex::new(Vec::new());
        let is_done = async {
            while !done(&told.lock().unwrap()) {
                sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::select! {
            () = record.keep_with(&invite, |found| told.lock().unwrap().push(found), &SOON) => {}
            done = timeout(Duration::from_secs(20), is_done) => done.unwrap(),
        }
        told.into_inner().unwrap()
    }

    const HOUR: u64 = 3_600_000_000;

    /// What is in this record, signed at another time, as https://bittorrent.org/beps/bep_0044.html says.
    fn signed_at(micros: u64, place: &Place, record: &[u8]) -> Vec<u8> {
        let text = &record[72..];
        let signed = format!("3:seqi{micros}e1:v{}:", text.len());
        let signature = place.sign.sign(&[signed.as_bytes(), text].concat());
        let time = micros.to_be_bytes();
        [signature.to_bytes().as_slice(), &time, text].concat()
    }

    fn is_there(told: &[bool]) -> bool {
        told.last() == Some(&true)
    }

    fn is_unknown(found: Result<Invite, InviteError>) -> bool {
        matches!(found, Err(InviteError::Unknown))
    }

    #[test]
    fn a_code_is_read_however_it_was_typed() {
        for text in [
            "K7MQ2-X9F01",
            "k7mq2x9f01",
            " K7MQ2 X9F01\n",
            "k7-mq-2x-9f-01",
            "K7MQ2–X9FOL",
            "k7mq2x9foi",
        ] {
            let code = RoomCode::read(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(code.to_string(), "K7MQ2-X9F01", "{text}");
        }
        for text in [
            "",
            "K7MQ2-X9F0",
            "K7MQ2-X9F012",
            "K7MQ2-X9F0U",
            "K7MQ2-X9F0é",
            "K7MQ2_X9F01",
            // Eight characters, as the original writes and as people paste them.
            "WT-K7MQ-2X9F",
            "wtk7mq2x9f",
            "WT-eyJzIjoiaHR0",
        ] {
            assert_eq!(RoomCode::read(text), None, "{text}");
        }
    }

    #[test]
    fn every_room_gets_a_code_of_its_own() {
        let codes: Vec<_> = (0..500).map(|_| RoomCode::random().to_string()).collect();
        for code in &codes {
            assert_eq!(RoomCode::read(code).unwrap().to_string(), *code);
        }
        let mut different = codes.clone();
        different.sort();
        different.dedup();
        assert_eq!(different.len(), codes.len());
    }

    #[test]
    fn a_link_carries_a_code() {
        for (text, code) in [
            ("stremiowt-rs://join/K7MQ2-X9F01", Some("K7MQ2-X9F01")),
            ("Stremiowt-RS://Join/WT-aBc_9-/", Some("WT-aBc_9-")),
            ("Come: stremiowt-rs://join/K7MQ2X9F01.", Some("K7MQ2X9F01")),
            // What follows the code is left behind.
            ("stremiowt-rs://join/a%20b", Some("a")),
            ("stremiowt-rs://join/$(id)", None),
            ("stremiowt-rs://join/", None),
            ("stremiowt-rs://host/K7MQ2-X9F01", None),
            ("stremiowt://join/K7MQ2-X9F01", None),
        ] {
            assert_eq!(code_in_link(text), code, "{text}");
        }
        assert_eq!(code_in_link(&link("K7MQ2-X9F01")), Some("K7MQ2-X9F01"));
    }

    /// Friends may have another version, so what the function gives must never change.
    #[test]
    fn a_code_always_gives_the_same_keys() {
        let start = |keys: [u8; 64]| BASE64.encode(&keys[..12]);
        // The same as from OpenSSL.
        assert_eq!(start(slow("K7MQ2X9F01")), "R2UURsSlSVWAdqvz");
        assert_ne!(slow("K7MQ2X9F01"), slow("K7MQ2X9F02"));
    }

    #[tokio::test]
    async fn a_code_leads_to_the_room_until_it_closes() {
        let lookup = StandIn::start().await;
        let record = Record::new(&lookup.address).await;
        let find = || look_up(&lookup.address, &record.code);
        assert!(is_unknown(find().await));
        // Nothing was sent, so there is nothing to take back.
        record.close().await.unwrap();
        assert_eq!(lookup.state().asked.len(), 1);

        assert_eq!(keep(&record, "one", is_there).await, [true]);
        assert_eq!(find().await.unwrap(), invite("one"));
        // The room has moved, and the code goes with it.
        keep(&record, "two", is_there).await;
        assert_eq!(find().await.unwrap(), invite("two"));

        // Who has no code learns nothing.
        for record in lookup.state().records.values() {
            let text = String::from_utf8_lossy(record);
            assert!(!text.contains("cloudflare") && !text.contains("A1B2C3"));
        }
        let other = RoomCode::random();
        assert!(is_unknown(look_up(&lookup.address, &other).await));

        record.close().await.unwrap();
        assert!(is_unknown(find().await));
        assert_eq!(lookup.state().records.len(), 1);
    }

    #[tokio::test]
    async fn a_lookup_that_does_not_answer_is_asked_again() {
        let lookup = StandIn::start().await;
        lookup.state().fails = Some(503);
        let record = Record::new(&lookup.address).await;
        let told = keep(&record, "one", |told| {
            if !told.is_empty() {
                lookup.state().fails = None;
            }
            is_there(told)
        });
        assert_eq!(told.await, [false, true]);

        // Once it is there, nobody needs to hear about a bad moment. It is written again and again.
        let from = lookup.state().asked.len();
        let told = keep(&record, "one", |_| {
            let mut state = lookup.state();
            state.fails = (state.asked.len() == from + 2).then_some(503);
            state.asked.len() > from + 8
        });
        assert_eq!(told.await, [true]);

        // That does not mean that there is no such code.
        lookup.state().fails = Some(503);
        let found = look_up(&lookup.address, &record.code).await;
        assert!(matches!(found, Err(InviteError::Http(_))), "{found:?}");
    }

    /// In paused time, which stands still while the keys are made: only the wait for an answer counts.
    #[tokio::test(start_paused = true)]
    async fn a_lookup_that_says_nothing_is_given_up() {
        let lookup = StandIn::start().await;
        lookup.state().is_silent = true;
        let code = RoomCode::random();
        let start = Instant::now();
        let found = timeout(ANSWERS_WITHIN * 2, look_up(&lookup.address, &code)).await;
        let found = found.expect("it gives up by itself");
        assert!(matches!(found, Err(InviteError::Http(e)) if e.is_timeout()));
        assert_eq!(start.elapsed().as_secs(), 8);
    }

    /// Everything but the checks at the end is open to whoever has the code.
    #[tokio::test]
    async fn what_is_found_is_checked_like_a_pasted_invite() {
        let lookup = StandIn::start().await;
        let code = RoomCode::random();
        let place = Place::new(&lookup.address, &code).await;
        let mut key = place.url.rsplit('/');
        let key = key.next().unwrap().to_owned();
        let find = async |record: Vec<u8>| {
            lookup.state().records.insert(key.clone(), record);
            look_up(&lookup.address, &code).await
        };
        let sealed = |text: &str| place.seal(text.as_bytes()).unwrap().to_relay_payload();

        let good = sealed(&invite("one").json());
        assert_eq!(find(good.clone()).await.unwrap(), invite("one"));
        let now = Timestamp::now().as_micros();
        let hours_ago = |hours| signed_at(now - hours * HOUR, &place, &good);
        assert_eq!(find(hours_ago(20)).await.unwrap(), invite("one"));
        assert!(is_unknown(find(hours_ago(25)).await), "that room is gone");

        let mut changed = good.clone();
        *changed.last_mut().unwrap() ^= 1;
        let signed = |sign: &SecretKey, text: &str| {
            let record = SignedPacket::from_txt_strings(sign, NAME, [text], TTL).unwrap();
            record.to_relay_payload()
        };
        for bad in [
            Vec::new(),
            b"<html>".to_vec(),
            changed,
            [good.clone(), vec![0; 5000]].concat(),
            good[..good.len() - 1].to_vec(),
            // By someone without the code, and something we did not seal.
            signed(&SecretKey::from_bytes(&[7; 32]), "text"),
            signed(&place.sign, "text"),
            signed(&place.sign, ""),
            sealed("not JSON"),
            sealed("{}"),
            sealed(r#"{"s":"https://evil.example","r":"A1B2C3"}"#),
            sealed(r#"{"s":"http://127.0.0.1:80","r":"A1B2C3"}"#),
            sealed(r#"{"s":"https://abc.trycloudflare.com","r":"../../x"}"#),
        ] {
            let found = find(bad).await;
            assert!(matches!(found, Err(InviteError::Io(_))), "{found:?}");
        }
    }

    /// Someone who has the code can do that with a clock that is ahead.
    #[tokio::test]
    async fn a_code_that_was_taken_over_is_not_given_to_friends() {
        let lookup = StandIn::start().await;
        let record = Record::new(&lookup.address).await;
        let in_an_hour = Timestamp::now().as_micros() + HOUR;
        let told = keep(&record, "one", |told| {
            if told == [true] {
                for theirs in lookup.state().records.values_mut() {
                    *theirs = signed_at(in_an_hour, &record.place, theirs);
                }
            }
            told.len() == 2
        });
        assert_eq!(told.await, [true, false]);
    }
}
