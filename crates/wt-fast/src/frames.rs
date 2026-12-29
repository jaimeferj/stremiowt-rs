//! What goes over a stream: one byte for the kind, two for the length, then the contents.
//!
//! Everything that waits here can be dropped halfway and called again: no byte is read or written twice.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf, split};
use wt_protocol::{MAX_BODY, Msg, Value, json};

use crate::notes::{Place, read_visit};
use crate::squeeze::{Squeezer, Unsqueezer, broken};
/// Only streams carry the clock agreements. Polls keep the previous version, including the first probe to 3.6.
pub const VERSION: u32 = 3;

const HELLO: u8 = 0;
const MESSAGE: u8 = 1;
const BEAT: u8 = 2;

/// Both answers to it are no longer than this either.
const MAX_HELLO: usize = 2048;

/// The first frame of a guest.
#[derive(Clone, Debug, PartialEq)]
pub struct Hello {
    /// The version of 3.6's messages.
    pub protocol: String,
    pub room: String,
    pub id: String,
    pub name: String,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// The guest is in the room. `got` is the number of its last message that the relay has.
    Welcome {
        visit: u64,
        got: u32,
        time: u32,
    },
    Refused(Refused),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    /// The room is full.
    Full,
    /// The room speaks this version of 3.6's messages, and not the guest's.
    Version(String),
    /// Too many streams. A poll may still work.
    Busy,
    /// A newer poll or stream of the same guest was here first.
    Late,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FromGuest {
    /// `said` is on the relay's clock.
    Message {
        said: u32,
        body: Vec<u8>,
    },
    Beat {
        seen: u32,
        clock: u32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum FromRelay {
    /// `said` is on the relay's clock.
    Message { said: u32, text: String },
    /// `clock` is what the guest said that its own was, `time` is the relay's.
    Beat { got: u32, clock: u32, time: u32 },
}

/// The guest's side of a stream.
pub fn guest_side<S: AsyncRead + AsyncWrite>(stream: S) -> (RelayReader<S>, RelayWriter<S>) {
    let (input, out) = split(stream);
    let reader = RelayReader {
        frames: Frames::new(input),
        unsqueezer: Unsqueezer::new(),
    };
    (reader, RelayWriter(Out::new(out)))
}

/// The relay's side of a stream.
pub fn relay_side<S: AsyncRead + AsyncWrite>(stream: S) -> (GuestReader<S>, GuestWriter<S>) {
    let (input, out) = split(stream);
    let writer = GuestWriter {
        out: Out::new(out),
        squeezer: None,
    };
    (GuestReader(Frames::new(input)), writer)
}

/// What a guest reads.
pub struct RelayReader<S> {
    frames: Frames<S>,
    unsqueezer: Unsqueezer,
}

impl<S: AsyncRead> RelayReader<S> {
    pub async fn answer(&mut self) -> io::Result<Answer> {
        let most = |kind| (kind == HELLO).then_some(MAX_HELLO);
        let (_, contents) = self.frames.next(most).await?;
        read_answer(&contents).ok_or_else(|| broken("not an answer to a hello"))
    }

    pub async fn next(&mut self) -> io::Result<FromRelay> {
        let most = |kind| match kind {
            MESSAGE => Some(u16::MAX.into()),
            BEAT => Some(12),
            _ => None,
        };
        let (kind, contents) = self.frames.next(most).await?;
        let mut numbers = Numbers(&contents);
        Ok(if kind == MESSAGE {
            FromRelay::Message {
                said: numbers.next()?,
                text: self.unsqueezer.unsqueeze(numbers.0)?,
            }
        } else {
            FromRelay::Beat {
                got: numbers.next()?,
                clock: numbers.next()?,
                time: numbers.next()?,
            }
        })
    }
}

/// What the relay reads.
pub struct GuestReader<S>(Frames<S>);

impl<S: AsyncRead> GuestReader<S> {
    pub async fn hello(&mut self) -> io::Result<Hello> {
        let most = |kind| (kind == HELLO).then_some(MAX_HELLO);
        let (_, contents) = self.0.next(most).await?;
        read_hello(&contents).ok_or_else(|| broken("not a hello"))
    }

    pub async fn next(&mut self) -> io::Result<FromGuest> {
        let most = |kind| match kind {
            MESSAGE => Some(4 + MAX_BODY as usize),
            BEAT => Some(8),
            _ => None,
        };
        let (kind, contents) = self.0.next(most).await?;
        let mut numbers = Numbers(&contents);
        Ok(if kind == MESSAGE {
            FromGuest::Message {
                said: numbers.next()?,
                body: numbers.0.to_vec(),
            }
        } else {
            FromGuest::Beat {
                seen: numbers.next()?,
                clock: numbers.next()?,
            }
        })
    }
}

/// What a guest writes. Nothing leaves before [`push`](Self::push).
pub struct RelayWriter<S>(Out<S>);

impl<S: AsyncWrite> RelayWriter<S> {
    pub fn hello(&mut self, hello: &Hello) {
        self.0.put_json(&write_hello(hello));
    }

    pub fn say(&mut self, said: u32, body: &str) {
        self.0.put(MESSAGE, &[&said.to_be_bytes(), body.as_bytes()]);
    }

    pub fn beat(&mut self, seen: u32, clock: u32) {
        self.0
            .put(BEAT, &[&seen.to_be_bytes(), &clock.to_be_bytes()]);
    }

    pub async fn push(&mut self) -> io::Result<()> {
        self.0.push().await
    }

    /// Whether everything has left.
    pub fn is_idle(&self) -> bool {
        self.0.is_idle()
    }
}

/// What the relay writes. Nothing leaves before [`push`](Self::push).
pub struct GuestWriter<S> {
    out: Out<S>,
    /// Made for the first message: it is large, and not every stream gets that far.
    squeezer: Option<Squeezer>,
}

impl<S: AsyncWrite> GuestWriter<S> {
    pub fn answer(&mut self, answer: &Answer) {
        self.out.put_json(&write_answer(answer));
    }

    pub fn tell(&mut self, said: u32, text: &str) {
        let squeezed = self
            .squeezer
            .get_or_insert_with(Squeezer::new)
            .squeeze(text);
        self.out.put(MESSAGE, &[&said.to_be_bytes(), &squeezed]);
    }

    pub fn beat(&mut self, got: u32, clock: u32, time: u32) {
        let [got, clock, time] = [got, clock, time].map(u32::to_be_bytes);
        self.out.put(BEAT, &[&got, &clock, &time]);
    }

    pub async fn push(&mut self) -> io::Result<()> {
        self.out.push().await
    }

    /// Whether everything has left.
    pub fn is_idle(&self) -> bool {
        self.out.is_idle()
    }

    /// How many bytes have not.
    pub fn waiting(&self) -> usize {
        self.out.waiting.len()
    }

    /// Closes the stream after what was written, so that it arrives.
    pub async fn finish(mut self) -> io::Result<()> {
        self.out.push().await?;
        self.out.stream.shutdown().await
    }
}

fn number(value: Option<&Value>) -> Option<u32> {
    match value? {
        Value::Int(n) => u32::try_from(*n).ok(),
        _ => None,
    }
}

fn read_json(contents: &[u8]) -> Option<Msg> {
    json::parse_msg(std::str::from_utf8(contents).ok()?).ok()?
}

fn version(msg: &Msg) -> Option<u32> {
    let theirs = number(msg.get("fast"))?;
    (theirs >= 1).then(|| theirs.min(VERSION))
}

fn of_version(version: u32) -> Msg {
    Msg::new().with("fast", i64::from(version))
}

fn write_hello(hello: &Hello) -> Msg {
    let Place {
        version,
        visit,
        turn,
        seen,
    } = hello.place;
    let msg = of_version(version)
        .with("v", hello.protocol.as_str())
        .with("room", hello.room.as_str())
        .with("id", hello.id.as_str())
        .with("name", hello.name.as_str())
        .with("turn", i64::from(turn));
    match visit {
        Some(visit) => msg
            .with("visit", format!("{visit:x}"))
            .with("seen", i64::from(seen)),
        None => msg,
    }
}

fn read_hello(contents: &[u8]) -> Option<Hello> {
    let msg = read_json(contents)?;
    let text = |key| msg.str(key).map(str::to_owned);
    Some(Hello {
        protocol: text("v")?,
        room: text("room")?,
        id: text("id")?,
        name: text("name")?,
        place: Place {
            version: version(&msg)?,
            visit: msg.str("visit").and_then(read_visit),
            turn: number(msg.get("turn"))?,
            seen: number(msg.get("seen")).unwrap_or(0),
        },
    })
}

fn write_answer(answer: &Answer) -> Msg {
    let ours = of_version(VERSION);
    match answer {
        Answer::Welcome { visit, got, time } => ours
            .with("visit", format!("{visit:x}"))
            .with("got", i64::from(*got))
            .with("time", i64::from(*time)),
        Answer::Refused(why) => match why {
            Refused::Full => ours.with("refused", "full"),
            Refused::Version(v) => ours.with("refused", "version").with("v", v.as_str()),
            Refused::Busy => ours.with("refused", "busy"),
            Refused::Late => ours.with("refused", "late"),
        },
    }
}

fn read_answer(contents: &[u8]) -> Option<Answer> {
    let msg = read_json(contents)?;
    version(&msg)?;
    Some(match msg.str("refused") {
        None => Answer::Welcome {
            visit: read_visit(msg.str("visit")?)?,
            got: number(msg.get("got"))?,
            time: number(msg.get("time"))?,
        },
        Some("full") => Answer::Refused(Refused::Full),
        Some("version") => Answer::Refused(Refused::Version(msg.str("v")?.to_owned())),
        Some("busy") => Answer::Refused(Refused::Busy),
        Some("late") => Answer::Refused(Refused::Late),
        Some(_) => return None,
    })
}

struct Numbers<'a>(&'a [u8]);

impl Numbers<'_> {
    fn next(&mut self) -> io::Result<u32> {
        let (first, rest) = self
            .0
            .split_first_chunk()
            .ok_or_else(|| broken("a frame that is too short"))?;
        self.0 = rest;
        Ok(u32::from_be_bytes(*first))
    }
}

struct Frames<S> {
    stream: ReadHalf<S>,
    /// What has arrived of the next ones.
    arrived: Vec<u8>,
}

impl<S: AsyncRead> Frames<S> {
    fn new(stream: ReadHalf<S>) -> Self {
        Self {
            stream,
            arrived: Vec::new(),
        }
    }

    /// `most` is how long the contents of a kind may be, or None for one that has no business here. The end of the
    /// stream is an error too.
    async fn next(&mut self, most: impl Fn(u8) -> Option<usize>) -> io::Result<(u8, Vec<u8>)> {
        loop {
            if let Some(&[kind, a, b]) = self.arrived.first_chunk() {
                let length = usize::from(u16::from_be_bytes([a, b]));
                if most(kind).is_none_or(|most| length > most) {
                    return Err(broken("a frame that does not belong here"));
                }
                if self.arrived.len() >= 3 + length {
                    let contents = self.arrived[3..3 + length].to_vec();
                    self.arrived.drain(..3 + length);
                    return Ok((kind, contents));
                }
            }
            if self.stream.read_buf(&mut self.arrived).await? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
    }
}

struct Out<S> {
    stream: WriteHalf<S>,
    waiting: Vec<u8>,
    flushed: bool,
}

impl<S: AsyncWrite> Out<S> {
    fn new(stream: WriteHalf<S>) -> Self {
        Self {
            stream,
            waiting: Vec::new(),
            flushed: true,
        }
    }

    fn put_json(&mut self, msg: &Msg) {
        let text = json::write_msg(msg).expect("only text and whole numbers");
        self.put(HELLO, &[text.as_bytes()]);
    }

    fn put(&mut self, kind: u8, contents: &[&[u8]]) {
        let length: usize = contents.iter().map(|part| part.len()).sum();
        let length = u16::try_from(length).expect("no message of 3.6 is that long");
        self.waiting.push(kind);
        self.waiting.extend_from_slice(&length.to_be_bytes());
        for part in contents {
            self.waiting.extend_from_slice(part);
        }
        self.flushed = false;
    }

    async fn push(&mut self) -> io::Result<()> {
        while !self.waiting.is_empty() {
            let written = self.stream.write(&self.waiting).await?;
            if written == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            self.waiting.drain(..written);
        }
        if !self.flushed {
            self.stream.flush().await?;
            self.flushed = true;
        }
        Ok(())
    }

    fn is_idle(&self) -> bool {
        self.flushed
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::duplex;
    use tokio::time::timeout;

    use super::*;

    fn hello() -> Hello {
        Hello {
            protocol: "3.6".into(),
            room: "ABCDEFGH23".into(),
            id: "0123456789abcdef".into(),
            name: "Zoé \u{1F37F}".into(),
            place: Place {
                visit: Some(0xfeed),
                turn: 4,
                seen: 77,
                ..Place::default()
            },
        }
    }

    #[test]
    fn hellos_and_answers_read_back() {
        let first = Hello {
            place: Place {
                turn: 1,
                ..Place::default()
            },
            ..hello()
        };
        for hello in [hello(), first] {
            let text = json::write_msg(&write_hello(&hello)).unwrap();
            assert_eq!(read_hello(text.as_bytes()), Some(hello));
        }
        let welcome = Answer::Welcome {
            visit: u64::MAX,
            got: 3,
            time: u32::MAX,
        };
        let refused = [
            Refused::Full,
            Refused::Version("3.5".into()),
            Refused::Busy,
            Refused::Late,
        ];
        for answer in refused.map(Answer::Refused).into_iter().chain([welcome]) {
            let text = json::write_msg(&write_answer(&answer)).unwrap();
            assert_eq!(read_answer(text.as_bytes()), Some(answer));
        }
    }

    /// Whoever knows a higher version says so and uses ours.
    #[test]
    fn a_newer_version_is_understood() {
        let hello = |fast| {
            format!(
                r#"{{"fast":{fast},"v":"3.6","room":"R","id":"i","name":"n","turn":1,"hat":[1]}}"#
            )
        };
        for (theirs, both) in [(1, 1), (2, 2), (VERSION, VERSION), (VERSION + 1, VERSION)] {
            let hello = read_hello(hello(theirs).as_bytes()).unwrap();
            assert_eq!(hello.place.version, both);
        }
        let welcome = br#"{"fast":9,"visit":"a","got":0,"time":5,"hat":true}"#;
        assert!(matches!(
            read_answer(welcome),
            Some(Answer::Welcome { visit: 10, .. })
        ));
        for nonsense in [
            &br#"{"fast":0,"visit":"a","got":0,"time":5}"#[..],
            br#"{"visit":"a","got":0,"time":5}"#,
            br#"{"fast":1,"refused":"because"}"#,
            br#"{"fast":1,"visit":"a","got":-1,"time":5}"#,
            b"[]",
            b"null",
            b"\xFF",
            b"",
        ] {
            assert_eq!(read_answer(nonsense), None);
        }
    }

    #[tokio::test]
    async fn a_talk_over_a_thin_pipe() {
        let (here, there) = duplex(5);
        let guest = async {
            let (mut read, mut write) = guest_side(here);
            write.hello(&hello());
            write.push().await.unwrap();
            assert!(matches!(
                read.answer().await.unwrap(),
                Answer::Welcome { got: 2, .. }
            ));
            write.say(1000, r#"{"type":"chat","text":"é"}"#);
            write.beat(9, 1001);
            write.push().await.unwrap();
            for n in 0..50 {
                let FromRelay::Message { said, text } = read.next().await.unwrap() else {
                    panic!("a message");
                };
                assert_eq!(
                    (said, text),
                    (n, format!("message {n} {}", "x".repeat(300)))
                );
            }
            let beat = FromRelay::Beat {
                got: 3,
                clock: 1001,
                time: 8,
            };
            assert_eq!(read.next().await.unwrap(), beat);
            let end = read.next().await.unwrap_err();
            assert_eq!(end.kind(), io::ErrorKind::UnexpectedEof);
        };
        let relay = async {
            let (mut read, mut write) = relay_side(there);
            assert_eq!(read.hello().await.unwrap(), hello());
            write.answer(&Answer::Welcome {
                visit: 1,
                got: 2,
                time: 0,
            });
            assert!(!write.is_idle());
            write.push().await.unwrap();
            assert!(write.is_idle());
            let message = FromGuest::Message {
                said: 1000,
                body: r#"{"type":"chat","text":"é"}"#.into(),
            };
            assert_eq!(read.next().await.unwrap(), message);
            let beat = FromGuest::Beat {
                seen: 9,
                clock: 1001,
            };
            assert_eq!(read.next().await.unwrap(), beat);
            for n in 0..50 {
                write.tell(n, &format!("message {n} {}", "x".repeat(300)));
            }
            assert!(write.waiting() < 2000, "squeezed together");
            write.beat(3, 1001, 8);
            write.finish().await.unwrap();
        };
        tokio::join!(guest, relay);
    }

    /// Both sides wait for several things at once, and drop what did not happen first.
    #[tokio::test(start_paused = true)]
    async fn giving_up_halfway_loses_nothing() {
        let (here, there) = duplex(7);
        let (_guest_read, mut write) = guest_side(here);
        let (mut read, _relay_write) = relay_side(there);
        for n in 0..20 {
            write.say(n, "a message that takes several goes");
        }
        let (mut arrived, mut gave_up) = (0, 0);
        while arrived < 20 {
            if timeout(Duration::ZERO, write.push()).await.is_err() {
                gave_up += 1;
            }
            if let Ok(next) = timeout(Duration::ZERO, read.next()).await {
                let FromGuest::Message { said, body } = next.unwrap() else {
                    panic!("a message");
                };
                assert_eq!((said, body.len()), (arrived, 33));
                arrived += 1;
            }
        }
        assert!(gave_up > 20);
    }

    #[tokio::test]
    async fn what_does_not_belong_ends_the_stream() {
        let long = [&[HELLO, 0x08, 0x01][..], &[b' '; 2049]].concat();
        let cases: [(&[u8], bool); 6] = [
            (&long, true),
            (&[MESSAGE, 0, 4, 0, 0, 0, 0], true),
            (&[HELLO, 0, 2, b'{', b'}'], true),
            (&[HELLO, 0, 1, 0], false),
            (&[BEAT, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0], false),
            (&[MESSAGE, 0x20, 0x05], false),
        ];
        for (bytes, first) in cases {
            let (mut here, there) = duplex(4096);
            let (mut read, _write) = relay_side(there);
            here.write_all(bytes).await.unwrap();
            let why = if first {
                read.hello().await.unwrap_err()
            } else {
                read.next().await.unwrap_err()
            };
            assert_eq!(why.kind(), io::ErrorKind::InvalidData, "{bytes:?}");
        }
        for short in [&[MESSAGE, 0, 3, 0, 0, 0][..], &[BEAT, 0, 4, 0, 0, 0, 0]] {
            let (mut here, there) = duplex(64);
            let (mut read, _write) = relay_side(there);
            here.write_all(short).await.unwrap();
            assert!(read.next().await.is_err());
        }
    }
}
