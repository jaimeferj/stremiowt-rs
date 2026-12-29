//! The loudspeaker, which is on for the whole call, and our own microphone.

use std::time::Duration;

use iroh_live::media::audio::playback::{Config, Engine};
use iroh_live::media::spec::ParseSpecError;
use iroh_live::media::{AudioSourceSpec, LocalBroadcast, MediaSpec, OpenOptions};
use tokio::sync::watch;

use crate::microphones::List;
use crate::own::{self, Own};
use crate::wire::{Is, say};

const TRY_AGAIN: Duration = Duration::from_secs(5);

/// On Linux through ALSA, which PipeWire and PulseAudio answer too. Asked directly, both hand over a microphone in
/// blocks of two seconds unless told otherwise, the library does not tell them, and a call throws such blocks away.
const MICROPHONE: Option<&str> = if cfg!(target_os = "linux") {
    Some("alsa:default")
} else {
    None
};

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
    list: List,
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
        list: List,
    ) -> Result<Self, ParseSpecError> {
        Ok(Self {
            broadcast,
            list,
            source: match made_up {
                Some(sound) => sound.parse()?,
                None => AudioSourceSpec::Microphone(MICROPHONE.map(Into::into)),
            },
            speaker,
            options: OpenOptions::default(),
            cancels_echo: false,
        })
    }
}

impl Own for Microphone {
    async fn run(&mut self, id: Option<&str>) -> Option<String> {
        let mut list = self.list.clone();
        let device = if let Some(id) = id {
            let found = list
                .wait_for(Option::is_some)
                .await
                .ok()
                .and_then(|devices| devices.as_ref()?.iter().find(|d| d.id == id).cloned());
            let Some(device) = found else {
                return Some("missing".into());
            };
            Some(device)
        } else {
            None
        };
        let source = match &device {
            None => self.source.clone(),
            Some(device) => match device.input().await {
                Ok(input) => AudioSourceSpec::Microphone(Some(input)),
                Err(error) => return Some(error),
            },
        };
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
            .with_audio(source)
            .with_options(self.options.clone());
        if let Err(error) = self.broadcast.set_media(spec).await {
            return Some(own::why(&error));
        }
        let failed = own::failed(
            &self.broadcast,
            |status| &status.audio,
            || Self::say(true, id, None),
        );
        let Some(device) = device else {
            return Some(failed.await);
        };
        tokio::select! {
            biased;
            _ = list.wait_for(|now| now.as_ref().is_some_and(|all| {
                !all.iter().any(|d| d.same_input(&device))
            })) => Some("missing".into()),
            error = failed => Some(error),
        }
    }

    fn close(&mut self) {
        self.broadcast.clear_audio();
    }

    fn say(on: bool, id: Option<&str>, error: Option<String>) {
        say(&Is::Mic {
            on,
            id: id.map(str::to_owned),
            error,
        });
    }
}
