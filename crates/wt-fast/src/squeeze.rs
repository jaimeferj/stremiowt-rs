//! One raw deflate stream for all messages to one guest. A message costs little when much of it was said before, and
//! ends where the reader can have all of it: with a sync flush, whose last four bytes are always the same and stay here.

use std::io;

use miniz_oxide::deflate::CompressionLevel;
use miniz_oxide::deflate::core::CompressorOxide;
use miniz_oxide::deflate::stream::deflate;
use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

const FLUSHED: [u8; 4] = [0, 0, 0xFF, 0xFF];
/// Nothing from a relay that keeps to 3.6 comes near it.
const MAX_TEXT: usize = 1 << 20;

pub(crate) struct Squeezer(Box<CompressorOxide>);

impl Squeezer {
    pub fn new() -> Self {
        let level = CompressionLevel::DefaultLevel;
        Self(Box::new(CompressorOxide::with_format_and_level(
            DataFormat::Raw,
            level,
        )))
    }

    pub fn squeeze(&mut self, text: &str) -> Vec<u8> {
        // Room for a text that does not get any smaller, so that one go is enough.
        let mut squeezed = vec![0; text.len() + text.len() / 8 + 128];
        let done = deflate(&mut self.0, text.as_bytes(), &mut squeezed, MZFlush::Sync);
        assert!(done.bytes_consumed == text.len() && done.bytes_written < squeezed.len());
        squeezed.truncate(done.bytes_written - FLUSHED.len());
        squeezed
    }
}

pub(crate) struct Unsqueezer(Box<InflateState>);

impl Unsqueezer {
    pub fn new() -> Self {
        Self(InflateState::new_boxed(DataFormat::Raw))
    }

    pub fn unsqueeze(&mut self, squeezed: &[u8]) -> io::Result<String> {
        let mut left = &[squeezed, &FLUSHED].concat()[..];
        let mut text = Vec::new();
        let mut piece = [0; 4096];
        loop {
            let done = inflate(&mut self.0, left, &mut piece, MZFlush::None);
            // `Buf` only says that there was nothing left to do.
            if !matches!(done.status, Ok(MZStatus::Ok) | Err(MZError::Buf)) {
                return Err(broken("not a deflate stream that goes on"));
            }
            left = &left[done.bytes_consumed..];
            text.extend_from_slice(&piece[..done.bytes_written]);
            if text.len() > MAX_TEXT {
                return Err(broken("a message that grows without end"));
            }
            if done.bytes_written < piece.len() {
                if left.is_empty() {
                    return String::from_utf8(text).map_err(|_| broken("not text"));
                }
                if done.bytes_consumed == 0 && done.bytes_written == 0 {
                    return Err(broken("nothing can be made of the rest"));
                }
            }
        }
    }
}

pub(crate) fn broken(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

#[cfg(test)]
mod tests {
    use rand::{Rng, SeedableRng, rngs::StdRng};

    use super::*;

    #[test]
    fn a_message_said_again_is_only_a_few_bytes() {
        let sync = |time: f64| {
            format!(
                r##"{{"hash":"#/player/eAEBnQBi/https%3A%2F%2Fv3-cinemeta.strem.io%2Fmanifest.json/movie/tt0111161","paused":false,"time":{time},"length":8520000,"type":"sync","force":false,"from":"Hote"}}"##
            )
        };
        let (mut out, mut back) = (Squeezer::new(), Unsqueezer::new());
        for (n, time) in [1234.567, 1239.571, 1244.58].into_iter().enumerate() {
            let squeezed = out.squeeze(&sync(time));
            assert_eq!(back.unsqueeze(&squeezed).unwrap(), sync(time));
            assert!(n == 0 || squeezed.len() < 30, "{}", squeezed.len());
        }
    }

    #[test]
    fn every_text_comes_back_one_by_one() {
        let mut dice = StdRng::seed_from_u64(3);
        let (mut out, mut back) = (Squeezer::new(), Unsqueezer::new());
        for round in 0..400 {
            let length = match round % 4 {
                0 => dice.random_range(0..40),
                1 => dice.random_range(4090..4100),
                2 => dice.random_range(8185..8200),
                _ => dice.random_range(0..60_000),
            };
            // From one letter to nearly anything, as what can be squeezed well and badly take different ways.
            let letters = dice.random_range(1..=95);
            let text: String = (0..length)
                .map(|_| char::from(32 + dice.random_range(0..letters)))
                .collect();
            let squeezed = out.squeeze(&text);
            assert!(squeezed.len() <= u16::MAX as usize - 4, "fits in a frame");
            assert_eq!(back.unsqueeze(&squeezed).unwrap(), text, "round {round}");
        }
    }

    #[test]
    fn what_is_not_ours_is_refused() {
        let bomb = Squeezer::new().squeeze(&"a".repeat(MAX_TEXT + 1));
        assert!(bomb.len() < 4000);
        assert!(Unsqueezer::new().unsqueeze(&bomb).is_err());
        assert!(Unsqueezer::new().unsqueeze(b"\x07\xFFnonsense").is_err());
        // One that says that nothing follows.
        let ended = miniz_oxide::deflate::compress_to_vec(b"end", 6);
        assert!(Unsqueezer::new().unsqueeze(&ended).is_err());
        let mut dice = StdRng::seed_from_u64(4);
        for _ in 0..500 {
            let noise: Vec<u8> = (0..dice.random_range(0..200))
                .map(|_| dice.random())
                .collect();
            let _ = Unsqueezer::new().unsqueeze(&noise);
        }
    }
}
