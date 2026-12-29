//! Our own camera. Sending the picture and looking at it are independent, but it only films while Stremio shows the
//! picture, or at least the sign that the camera is on.

use std::time::Duration;

use iroh::EndpointId;
use iroh_live::media::spec::ParseSpecError;
use iroh_live::media::video::{FrameRate, Size, capture};
use iroh_live::media::{
    Error, LocalBroadcast, OpenOptions, VideoEncoding, VideoFrames, VideoRendition, VideoSource,
    VideoSourceSpec,
};

use tokio::time::{Instant, timeout_at};

use crate::memory::in_memory;
use crate::own::{self, Own};
use crate::pictures::Pictures;
use crate::wire::{Is, Join, say};

/// Small, like the window: eight of them have to fit through the host's connection beside the film.
const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;
/// Half of what most cameras give. Every computer in the call works on every picture, while it plays a film.
const PICTURES_A_SECOND: u32 = 15;

/// How long Stremio may take to show the sign, and then the first picture. The program waits 10 seconds for both.
const SHOWN_WITHIN: Duration = Duration::from_secs(4);

/// How long our camera may be closed because Stremio shows nothing, and still open again by itself.
const AWAY: Duration = Duration::from_secs(60);

pub struct Camera {
    me: EndpointId,
    broadcast: LocalBroadcast,
    /// For tests.
    made_up: Option<VideoSourceSpec>,
    pictures: Pictures,
    on_page: bool,
}

impl Camera {
    pub fn new(
        me: EndpointId,
        broadcast: LocalBroadcast,
        pictures: Pictures,
        join: &Join,
    ) -> Result<Self, ParseSpecError> {
        Ok(Self {
            me,
            broadcast,
            made_up: join.picture.as_deref().map(str::parse).transpose()?,
            pictures,
            on_page: join.windows.is_none(),
        })
    }

    /// Shows our picture, or without `frames` only the sign, and waits until it was seen.
    async fn is_seen(&self, frames: Option<VideoFrames>, until: Instant) -> bool {
        let turn = self.pictures.film(self.me, frames);
        let seen = self.pictures.seen(turn);
        if self.on_page {
            return timeout_at(until, seen).await.is_ok();
        }
        // The first window can take long to open. The person may stop it at any time.
        seen.await;
        true
    }

    async fn open(&self) -> Result<(VideoSource, VideoEncoding), Error> {
        let source = match &self.made_up {
            Some(picture) => picture.clone(),
            None => VideoSourceSpec::Camera(best().await),
        };
        let rate = FrameRate::new(PICTURES_A_SECOND, 1).expect("not zero");
        let options = OpenOptions::default()
            .with_size(Size::new(WIDTH, HEIGHT))
            .with_framerate(rate);
        let source = source.open(&options).await?;
        let mut encoded = VideoRendition::p360();
        // Many cameras only know 30 at this size. One that is slower stays as it is.
        if source.format().rate > rate {
            encoded = encoded.with_rate(rate);
        }
        Ok((source, VideoEncoding::single(encoded)))
    }
}

/// The camera with the largest picture, or `None` for the system's first. Many laptops have a second one that only sees
/// infrared, to recognise a face, and either can be the first.
async fn best() -> Option<String> {
    let mut best = None;
    let mut largest = 0;
    for camera in capture::cameras().await.unwrap_or_default() {
        let modes = capture::camera_modes(Some(&camera.id))
            .await
            .unwrap_or_default();
        let size = modes
            .iter()
            .map(|mode| u64::from(mode.width) * u64::from(mode.height))
            .max();
        if let Some(size) = size.filter(|size| *size > largest) {
            largest = size;
            best = Some(camera.id);
        }
    }
    best
}

impl Own for Camera {
    async fn run(&mut self, _: Option<&str>) -> Option<String> {
        self.pictures.want(true);
        // The time for the sign goes on while the picture is tried again. Or a page that only shows the sign would open the
        // camera for ever.
        let mut until = Instant::now() + SHOWN_WITHIN;
        loop {
            // The sign is there before the camera opens.
            if self.on_page && !self.is_seen(None, until).await {
                return Some("unseen".into());
            }
            let (source, encoding) = match self.open().await {
                Ok(opened) => opened,
                Err(error) => return Some(own::why(&error)),
            };
            let (frames, mut copying) = in_memory(source.frames());
            let is_seen = tokio::select! {
                is_seen = self.is_seen(Some(frames), Instant::now() + SHOWN_WITHIN) => is_seen,
                why = copying.failed() => return Some(why),
            };
            if !is_seen {
                continue;
            }
            if let Err(error) = self.broadcast.set_video(source, encoding) {
                return Some(own::why(&error));
            }
            Self::say(true, None, None);
            tokio::select! {
                error = own::failed(&self.broadcast, |status| &status.video, || {}) => return Some(error),
                // Nobody is seen without seeing themselves.
                why = copying.failed() => return Some(why),
                () = self.pictures.unseen() => self.broadcast.clear_video(),
            }
            until = Instant::now() + AWAY;
            say(&Is::Camera {
                on: true,
                paused: true,
                error: None,
            });
        }
    }

    fn close(&mut self) {
        self.pictures.set(self.me, None);
        self.broadcast.clear_video();
    }

    fn say(on: bool, _: Option<&str>, error: Option<String>) {
        let paused = false;
        say(&Is::Camera { on, paused, error });
    }
}
