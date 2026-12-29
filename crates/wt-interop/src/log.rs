//! What everyone saw, in order, and waiting for something to be seen.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::time::Instant;
use wt_protocol::{Msg, json};

use crate::text::{fits, fits_with_clock, plain};

/// Why a scenario failed.
pub type Outcome<T = ()> = Result<T, String>;

/// How long something may take when a scenario does not say. The slowest ordinary thing is a video loading (about 2 s)
/// after leaving the player (1.5 s).
const PATIENCE: Duration = Duration::from_secs(8);

/// Everything that happened in a scenario, for reading afterwards.
pub struct Book {
    started: Instant,
    lines: Mutex<Vec<String>>,
    step: AtomicUsize,
    live: Option<Live>,
    /// Everyone in the room has a clock, see [`fits_with_clock`].
    pub(crate) clock: bool,
}

/// Told at once of everything in a [`Log`]: the log's name, and the text.
pub type Live = Box<dyn Fn(&str, &str) + Send + Sync>;

impl Book {
    #[expect(clippy::new_without_default, reason = "it starts a clock")]
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            lines: Mutex::default(),
            step: AtomicUsize::new(0),
            live: None,
            clock: false,
        }
    }

    /// For someone outside this program who has to follow along.
    pub fn live(tell: Live) -> Self {
        Self {
            live: Some(tell),
            ..Self::new()
        }
    }

    pub fn write(&self, line: &str) {
        let at = self.started.elapsed().as_secs_f64();
        self.lines.lock().unwrap().push(format!("{at:8.3}  {line}"));
    }

    /// From here on, only what comes later counts.
    pub fn step(&self, what: &str) {
        self.write(&format!("== {what}"));
        self.step.fetch_add(1, Ordering::SeqCst);
    }

    pub fn text(&self) -> String {
        self.lines.lock().unwrap().join("\n") + "\n"
    }
}

struct Entry {
    step: usize,
    text: String,
    used: bool,
}

/// One stream of JSON texts, such as what one page received.
pub struct Log {
    name: String,
    book: Arc<Book>,
    entries: Mutex<Vec<Entry>>,
}

impl Log {
    pub fn new(book: &Arc<Book>, name: String) -> Self {
        Self {
            name,
            book: book.clone(),
            entries: Mutex::default(),
        }
    }

    pub fn add(&self, text: &str) {
        let text = plain(text);
        self.book.write(&format!("{:<22} {text}", self.name));
        if let Some(tell) = &self.book.live {
            tell(&self.name, &text);
        }
        self.entries.lock().unwrap().push(Entry {
            step: self.book.step.load(Ordering::SeqCst),
            text,
            used: false,
        });
    }

    /// Waits for a text like this one (see [`fits`]) since the current step began. Each is found once.
    pub async fn gets(&self, pattern: &str) -> Outcome<Msg> {
        self.gets_within(PATIENCE, pattern).await
    }

    pub async fn gets_within(&self, patience: Duration, pattern: &str) -> Outcome<Msg> {
        let until = Instant::now() + patience;
        loop {
            if let Some(found) = self.take(pattern) {
                return Ok(found);
            }
            if Instant::now() >= until {
                return Err(format!(
                    "{} never got\n      {pattern}\n    in {patience:?}. Since this step:\n{}",
                    self.name,
                    self.recent()
                ));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn fits(&self, pattern: &str, text: &str) -> bool {
        fits(pattern, text) || self.book.clock && fits_with_clock(pattern, text)
    }

    fn take(&self, pattern: &str) -> Option<Msg> {
        let step = self.book.step.load(Ordering::SeqCst);
        let mut entries = self.entries.lock().unwrap();
        let entry = entries
            .iter_mut()
            .find(|e| e.step >= step && !e.used && self.fits(pattern, &e.text))?;
        entry.used = true;
        Some(
            json::parse_msg(&entry.text)
                .ok()
                .flatten()
                .unwrap_or_default(),
        )
    }

    /// Nothing like this since the current step began. Wait first for whatever would have come after it.
    pub fn never(&self, pattern: &str) -> Outcome {
        match self.all(pattern).first() {
            None => Ok(()),
            Some(text) => Err(format!("{} should not have got\n      {text}", self.name)),
        }
    }

    /// Everything like this since the current step began, found already or not.
    pub fn all(&self, pattern: &str) -> Vec<String> {
        let step = self.book.step.load(Ordering::SeqCst);
        let entries = self.entries.lock().unwrap();
        entries
            .iter()
            .filter(|e| e.step >= step && self.fits(pattern, &e.text))
            .map(|e| e.text.clone())
            .collect()
    }

    /// The same, since the scenario began.
    pub fn ever(&self, pattern: &str) -> Vec<String> {
        let entries = self.entries.lock().unwrap();
        let texts = entries.iter().map(|e| &e.text);
        texts.filter(|t| self.fits(pattern, t)).cloned().collect()
    }

    fn recent(&self) -> String {
        let all = self.all("…");
        if all.is_empty() {
            return "      nothing".to_owned();
        }
        all.iter()
            .rev()
            .take(25)
            .rev()
            .map(|t| format!("      {}", t.chars().take(400).collect::<String>()))
            .collect::<Vec<_>>()
            .join("\n")
    }
}
