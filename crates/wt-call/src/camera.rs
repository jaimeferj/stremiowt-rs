//! Our own camera. Whoever turns it on also sees themselves, for as long as it is on.

use iroh::EndpointId;
use iroh_live::media::spec::ParseSpecError;
use iroh_live::media::video::{FrameRate, Size, capture};
use iroh_live::media::{
    Error, LocalBroadcast, OpenOptions, VideoEncoding, VideoFrames, VideoRendition, VideoSourceSpec,
};

use crate::own::{self, Own};
use crate::pictures::Pictures;
use crate::wire::{Is, say};

/// Small, like the window: eight of them have to fit through the host's connection beside the film.
const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;
/// Half of what most cameras give. Every computer in the call works on every picture, while it plays a film.
const PICTURES_A_SECOND: u32 = 15;

pub struct Camera {
    me: EndpointId,
    broadcast: LocalBroadcast,
    made_up: Option<VideoSourceSpec>,
    pictures: Pictures,
}

impl Camera {
    /// `made_up` is a picture for tests, instead of the camera.
    pub fn new(
        me: EndpointId,
        broadcast: LocalBroadcast,
        pictures: Pictures,
        made_up: Option<&str>,
    ) -> Result<Self, ParseSpecError> {
        Ok(Self {
            me,
            broadcast,
            made_up: made_up.map(str::parse).transpose()?,
            pictures,
        })
    }

    async fn open(&self) -> Result<VideoFrames, Error> {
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
        let frames = source.frames();
        self.broadcast
            .set_video(source, VideoEncoding::single(encoded))?;
        Ok(frames)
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
        let own = match self.open().await {
            Ok(frames) => frames,
            Err(error) => return Some(own::why(&error)),
        };
        Self::say(true, None, None);
        self.pictures.set(self.me, Some(own));
        self.pictures.want(true);
        let mut seen = self.pictures.follow();
        tokio::select! {
            error = own::failed(&self.broadcast, |status| &status.video, || {}) => Some(error),
            // Nobody should be filmed without seeing it: closing the window turns the camera off.
            _ = seen.wait_for(|seen| !seen.are_wanted) => None,
        }
    }

    fn close(&mut self) {
        self.pictures.set(self.me, None);
        self.broadcast.clear_video();
    }

    fn say(on: bool, _: Option<&str>, error: Option<String>) {
        say(&Is::Camera { on, error });
    }
}
