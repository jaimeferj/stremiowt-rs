//! The loudspeaker, which is on for the whole call, and the microphone, which is off until the person turns it on.

use std::time::Duration;

use iroh_live::media::audio::playback::{Config, Engine};
use iroh_live::media::spec::ParseSpecError;
use iroh_live::media::{AudioSourceSpec, LocalBroadcast, MediaSpec, OpenOptions, SlotState};
use tokio::sync::watch;

use crate::wire::{Is, say};

const TRY_AGAIN: Duration = Duration::from_secs(5);

/// `None` while there is none. Without one we still are in the call, and the others hear us.
pub type Speaker = watch::Receiver<Option<Engine>>;

pub async fn open_speaker(speaker: watch::Sender<Option<Engine>>) {
    let mut told = false;
    loop {
        match Engine::open(Config::default()).await {
            Ok(engine) => {
                say(&Is::Speaker {
                    on: true,
                    error: None,
                });
                // From here on it opens the device again by itself if that goes away.
                let _ = speaker.send(Some(engine));
                return;
            }
            Err(error) if !told => {
                told = true;
                say(&Is::Speaker {
                    on: false,
                    error: Some(error.to_string()),
                });
            }
            Err(_) => {}
        }
        tokio::time::sleep(TRY_AGAIN).await;
    }
}

pub struct Microphone {
    broadcast: LocalBroadcast,
    source: AudioSourceSpec,
    speaker: Speaker,
    options: OpenOptions,
    cancels_echo: bool,
}

impl Microphone {
    /// `made_up` is a sound for tests, instead of the microphone.
    pub fn new(
        broadcast: LocalBroadcast,
        speaker: Speaker,
        made_up: Option<&str>,
    ) -> Result<Self, ParseSpecError> {
        Ok(Self {
            broadcast,
            source: match made_up {
                Some(sound) => sound.parse()?,
                None => AudioSourceSpec::Microphone(None),
            },
            speaker,
            options: OpenOptions::default(),
            cancels_echo: false,
        })
    }

    /// Follows `on` until its other end is gone. Off means closed: the system's own sign for it goes out too.
    pub async fn follow(mut self, mut on: watch::Receiver<bool>) {
        loop {
            if !*on.borrow_and_update() {
                if on.changed().await.is_err() {
                    return;
                }
                continue;
            }
            let error = tokio::select! {
                changed = on.changed() => {
                    self.broadcast.clear_audio();
                    say(&Is::Mic { on: false, error: None });
                    match changed {
                        Ok(()) => continue,
                        Err(_) => return,
                    }
                }
                error = self.run() => error,
            };
            self.broadcast.clear_audio();
            say(&Is::Mic {
                on: false,
                error: Some(error),
            });
            // It stays off until the person tries again.
            if on.changed().await.is_err() {
                return;
            }
        }
    }

    /// Opens it and waits until it fails.
    async fn run(&mut self) -> String {
        if !self.cancels_echo {
            let speaker = self.speaker.borrow().clone();
            match self
                .options
                .clone()
                .with_echo_cancellation(speaker.as_ref())
            {
                Ok(options) => {
                    self.options = options;
                    self.cancels_echo = speaker.is_some();
                }
                Err(error) => tracing::warn!(%error, "the others may hear themselves"),
            }
        }
        let spec = MediaSpec::default()
            .with_audio(self.source.clone())
            .with_options(self.options.clone());
        if let Err(error) = self.broadcast.set_media(spec).await {
            return error.to_string();
        }
        say(&Is::Mic {
            on: true,
            error: None,
        });
        let mut status = self.broadcast.status();
        loop {
            match &status.borrow_and_update().audio {
                SlotState::Failed(error) => return error.to_string(),
                SlotState::Ended => return "the microphone is gone".into(),
                _ => {}
            }
            if status.changed().await.is_err() {
                return "the call is over".into();
            }
        }
    }
}
