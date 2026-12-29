//! The loudspeaker, which is on for the whole call, and our own microphone.

use std::time::Duration;

use iroh_live::media::audio::playback::{Config, Engine};
use iroh_live::media::spec::ParseSpecError;
use iroh_live::media::{
    AudioEncoding, AudioSourceSpec, LocalBroadcast, MediaSpec, OpenOptions, Rate, audio,
};
use tokio::sync::watch;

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
                None => AudioSourceSpec::Microphone(MICROPHONE.map(Into::into)),
            },
            speaker,
            options: OpenOptions::default(),
            cancels_echo: false,
        })
    }
}

fn speech() -> AudioEncoding {
    let frame = Duration::from_millis(40);
    let mut encoding = AudioEncoding::voice().with_group_span(frame);
    encoding.config.kind = Some(audio::encode::Kind::Voice);
    encoding.config.bitrate = Some(Rate::from_kbps(20));
    encoding.config.frame_duration = frame;
    encoding
}

impl Own for Microphone {
    async fn run(&mut self) -> Option<String> {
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
            .with_audio_encoding(speech())
            .with_options(self.options.clone());
        if let Err(error) = self.broadcast.set_media(spec).await {
            return Some(own::why(&error));
        }
        Self::say(true, None);
        Some(own::failed(&self.broadcast, |status| &status.audio).await)
    }

    fn close(&mut self) {
        self.broadcast.clear_audio();
    }

    fn say(on: bool, error: Option<String>) {
        say(&Is::Mic { on, error });
    }
}

#[test]
fn speech_allows_silence_and_one_frame_per_group() {
    let encoding = speech();
    assert_eq!(encoding.config.kind, Some(audio::encode::Kind::Voice));
    assert_eq!(encoding.config.bitrate, Some(Rate::from_kbps(20)));
    assert_eq!(encoding.config.frame_duration, Duration::from_millis(40));
    assert_eq!(encoding.group_span, encoding.config.frame_duration);
}

#[test]
fn opus_detects_silence_and_encodes_the_first_frame_back() {
    let mut encoder = audio::encode::Encoder::new(&speech().config).unwrap();
    let silence = vec![0.0; encoder.frame_size()];
    let tone: Vec<_> = (0..encoder.frame_size())
        .map(|sample| 0.4 * (sample as f32 * std::f32::consts::TAU / 96.0).sin())
        .collect();
    let mut silent = |samples: &[f32]| {
        encoder.encode(samples).unwrap();
        encoder.receive().unwrap().unwrap().activity.is_dtx()
    };
    assert!(!silent(&tone));
    assert!((0..50).filter(|_| silent(&silence)).count() > 25);
    assert!(!silent(&tone));
}
