//! Our own camera. Whoever turns it on also sees themselves, for as long as it is on.

use iroh::EndpointId;
use iroh_live::media::spec::ParseSpecError;
use iroh_live::media::video::Size;
use iroh_live::media::{
    LocalBroadcast, MediaSpec, OpenOptions, VideoEncoding, VideoRendition, VideoSourceSpec,
};

use crate::own::{self, Own};
use crate::pictures::Pictures;
use crate::wire::{Is, say};

/// Small, like the window: eight of them have to fit through the host's connection beside the film.
const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;

pub struct Camera {
    me: EndpointId,
    broadcast: LocalBroadcast,
    source: VideoSourceSpec,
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
            source: match made_up {
                Some(picture) => picture.parse()?,
                None => VideoSourceSpec::Camera(None),
            },
            pictures,
        })
    }
}

impl Own for Camera {
    async fn run(&mut self) -> Option<String> {
        let spec = MediaSpec::default()
            .with_video(self.source.clone())
            .with_video_encoding(VideoEncoding::single(VideoRendition::p360()))
            .with_options(OpenOptions::default().with_size(Size::new(WIDTH, HEIGHT)));
        if let Err(error) = self.broadcast.set_media(spec).await {
            return Some(error.to_string());
        }
        Self::say(true, None);
        let own = self.broadcast.video_source().map(|source| source.frames());
        self.pictures.set(self.me, own);
        self.pictures.want(true);
        let mut seen = self.pictures.follow();
        tokio::select! {
            error = own::failed(&self.broadcast, |status| &status.video) => Some(error),
            // Nobody should be filmed without seeing it: closing the window turns the camera off.
            _ = seen.wait_for(|seen| !seen.are_wanted) => None,
        }
    }

    fn close(&mut self) {
        self.pictures.set(self.me, None);
        self.broadcast.clear_video();
    }

    fn say(on: bool, error: Option<String>) {
        say(&Is::Camera { on, error });
    }
}
