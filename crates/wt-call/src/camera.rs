//! Our own camera. Whoever turns it on also sees themselves, for as long as it is on.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use iroh::EndpointId;
use iroh_live::Node;
use iroh_live::media::spec::ParseSpecError;
use iroh_live::media::video::encode::Codec;
use iroh_live::media::video::{FrameRate, Size, capture};
use iroh_live::media::{
    Error, LocalBroadcast, NetworkSample, OpenOptions, PublishStatus, Rate, RenditionState,
    SlotState, VideoEncoding, VideoFormat, VideoRendition, VideoSource, VideoSourceSpec,
};
use n0_watcher::Watcher;
use tokio::sync::watch;

use crate::call::Wanted;
use crate::codec::{self, Offers};
use crate::memory::in_memory;
use crate::own::{self, Own};
use crate::pictures::Pictures;
use crate::quality::{self, Rung, Uplink};
use crate::wire::{Is, Quality, say};

/// How often the connection is looked at. The library measures it as often.
const LOOK_EVERY: Duration = Duration::from_millis(200);

/// What we offer the others at one moment.
#[derive(Clone, Debug, PartialEq)]
struct Plan {
    rungs: Vec<Rung>,
    codec: Codec,
    fps: u32,
}

impl Plan {
    /// H.265 has names of its own, so that a receiver knows which decoder failed. Another bitrate is another name: under
    /// the same one, the library goes on telling the receivers the old bitrate.
    fn name(&self, rung: &Rung) -> String {
        let codec = if self.codec == Codec::H265 {
            codec::HEVC
        } else {
            ""
        };
        format!("{}p-{}{codec}", rung.height, rung.kbps)
    }

    /// The largest one that somebody watches. The others are not even encoded.
    fn watched(&self, status: &PublishStatus) -> Option<&Rung> {
        self.rungs.iter().rev().find(|rung| {
            matches!(
                status.renditions.get(&self.name(rung)),
                Some(RenditionState::Encoding { .. })
            )
        })
    }

    fn describe(&self, rung: &Rung, source: VideoFormat) -> String {
        let codec = if self.codec == Codec::H265 {
            "H.265"
        } else {
            "H.264"
        };
        let fps = source.rate.as_f64().min(f64::from(self.fps)).round();
        format!(
            "{codec} \u{b7} {}p \u{b7} {fps} fps \u{b7} {} kbit/s",
            rung.height, rung.kbps
        )
    }
}

fn frame_rate(fps: u32) -> FrameRate {
    FrameRate::new(fps.clamp(1, 30), 1).expect("not zero")
}

fn encoding(plan: &Plan, source: VideoFormat) -> VideoEncoding {
    let rate = frame_rate(plan.fps);
    VideoEncoding::ladder(plan.rungs.iter().map(|rung| {
        let mut encoded =
            VideoRendition::new(plan.name(rung)).with_size(Size::new(rung.width, rung.height));
        encoded.config.codec = plan.codec;
        encoded.config.bitrate = Some(Rate::from_kbps(rung.kbps));
        if source.rate > rate {
            encoded = encoded.with_rate(rate);
        }
        encoded
    }))
}

pub struct Camera {
    node: Node,
    broadcast: LocalBroadcast,
    made_up: Option<VideoSourceSpec>,
    pictures: Pictures,
    wanted: watch::Receiver<Wanted>,
    offers: watch::Receiver<Offers>,
}

impl Camera {
    /// `made_up` is a picture for tests, instead of the camera.
    pub fn new(
        node: Node,
        broadcast: LocalBroadcast,
        pictures: Pictures,
        made_up: Option<&str>,
        wanted: watch::Receiver<Wanted>,
        offers: watch::Receiver<Offers>,
    ) -> Result<Self, ParseSpecError> {
        Ok(Self {
            node,
            broadcast,
            made_up: made_up.map(str::parse).transpose()?,
            pictures,
            wanted,
            offers,
        })
    }

    async fn open(&self, settings: Quality) -> Result<VideoSource, Error> {
        let source = match &self.made_up {
            Some(picture) => picture.clone(),
            None => VideoSourceSpec::Camera(best().await),
        };
        let size = if settings.height >= 480 {
            Size::new(854, 480)
        } else {
            Size::new(640, 360)
        };
        let options = OpenOptions::default()
            .with_size(size)
            .with_framerate(frame_rate(settings.fps));
        source.open(&options).await
    }

    fn wanted(&mut self) -> (Quality, BTreeSet<EndpointId>) {
        let wanted = self.wanted.borrow_and_update();
        (wanted.quality, wanted.people.clone())
    }

    /// The connection that carries our picture to `id`, and what it could carry. Both of us may have opened one.
    fn link(&self, id: EndpointId) -> Option<(NetworkSample, Option<u64>)> {
        let sessions = self.node.sessions().get();
        let theirs = sessions.iter().filter(|session| session.peer() == id);
        let (sample, session) = theirs
            .map(|session| (session.sample(), session))
            .max_by_key(|(sample, _)| sample.send_rate)?;
        let estimate = session.moq().stats().estimated_send_rate;
        Some((sample, estimate.map(Rate::as_bps)))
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
        let (settings, people) = self.wanted();
        if quality::send(settings, people.len()).is_empty() {
            return Some("budget".into());
        }
        let source = match self.open(settings).await {
            Ok(opened) => opened,
            Err(error) => return Some(own::why(&error)),
        };
        let format = source.format();
        let (frames, mut copying) = in_memory(source.frames());
        // Nobody is seen without seeing themselves.
        tokio::select! {
            () = self.pictures.preview(self.node.id(), frames) => {}
            why = copying.failed() => return Some(why),
        }
        let mut status = self.broadcast.status();
        let mut tick = tokio::time::interval(LOOK_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut uplink = Uplink::default();
        let mut hevc_failed = false;
        let mut live = None;
        let mut said = String::new();
        loop {
            let (settings, people) = self.wanted();
            // In a group each receiver chooses for itself, and nobody gets less because of somebody else's connection.
            let only = people.first().copied();
            let only = only.filter(|_| settings.adaptive && people.len() == 1);
            if only.is_none() {
                uplink = Uplink::default();
            }
            let mut rungs = quality::send(settings, people.len());
            let ceiling = rungs.last().map_or(0, |top| top.kbps);
            uplink.apply(&mut rungs);
            if rungs.is_empty() {
                return Some("budget".into());
            }
            hevc_failed &= settings.hevc;
            let prefer = settings.hevc && !hevc_failed;
            let plan = Plan {
                rungs,
                codec: codec::choose(prefer, &people, &self.offers.borrow_and_update()),
                fps: settings.fps,
            };
            if live.as_ref() != Some(&plan) {
                let set = self
                    .broadcast
                    .set_video(source.clone(), encoding(&plan, format));
                match set {
                    Err(_) if plan.codec == Codec::H265 => {
                        hevc_failed = true;
                        continue;
                    }
                    Err(error) => return Some(own::why(&error)),
                    Ok(()) if live.is_none() => Self::say(true, None, None),
                    Ok(()) => {}
                }
                live = Some(plan.clone());
            }
            let (active, profile) = {
                let status = status.borrow_and_update();
                let is_broken = plan.codec == Codec::H265
                    && status.renditions.iter().any(|(name, state)| {
                        name.ends_with(codec::HEVC) && matches!(state, RenditionState::Failed(_))
                    });
                match &status.video {
                    SlotState::Ended => return Some("it is gone".into()),
                    SlotState::Failed(error) if plan.codec != Codec::H265 => {
                        return Some(own::why(error));
                    }
                    SlotState::Failed(_) => hevc_failed = true,
                    _ => hevc_failed |= is_broken,
                }
                let watched = plan.watched(&status);
                (
                    watched.map_or(0, |rung| rung.kbps),
                    watched.map_or_else(String::new, |rung| plan.describe(rung, format)),
                )
            };
            if hevc_failed && plan.codec == Codec::H265 {
                tracing::warn!("no H.265 here, going on with H.264");
                continue;
            }
            // While an encoder starts again nothing is watched for a moment. That is no news.
            let is_settled = matches!(status.borrow().video, SlotState::Running);
            if is_settled && said != profile {
                said.clone_from(&profile);
                say(&Is::Sending { profile });
            }
            tokio::select! {
                changed = self.wanted.changed() => if changed.is_err() { return None; },
                Ok(()) = self.offers.changed() => {}
                changed = status.changed() => if changed.is_err() { return Some("the call is over".into()); },
                why = copying.failed() => return Some(why),
                _ = tick.tick(), if only.is_some() => {
                    if let Some((link, estimate)) = only.and_then(|id| self.link(id)) {
                        uplink.record(Instant::now(), link, estimate, settings.upload, ceiling, active);
                    }
                }
            }
        }
    }

    fn close(&mut self) {
        self.pictures.set(self.node.id(), None);
        self.broadcast.clear_video();
    }

    fn say(on: bool, _: Option<&str>, error: Option<String>) {
        say(&Is::Camera { on, error });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(upload: u32, height: u32, fps: u32, codec: Codec) -> Plan {
        let settings = Quality {
            upload,
            height,
            fps,
            ..Quality::default()
        };
        Plan {
            rungs: quality::send(settings, 1),
            codec,
            fps,
        }
    }

    fn camera(width: u32, height: u32, fps: u32) -> VideoFormat {
        VideoFormat {
            size: Size::new(width, height),
            rate: FrameRate::new(fps, 1).unwrap(),
        }
    }

    #[test]
    fn a_slow_camera_is_not_asked_for_frames_it_does_not_have() {
        let plan = plan(256, 240, 15, Codec::H264);
        let source = camera(640, 360, 8);
        let encoded = encoding(&plan, source);
        assert_eq!(encoded.renditions.len(), 3);
        let low = &encoded.renditions[0];
        assert_eq!(low.rate, None);
        assert_eq!(low.config.bitrate, Some(Rate::from_kbps(48)));
        let high = &encoded.renditions[2];
        assert_eq!(high.rate, None);
        assert_eq!(high.size, Some(Size::new(426, 240)));
        assert_eq!(high.config.bitrate, Some(Rate::from_kbps(75)));
        assert_eq!(
            plan.describe(&plan.rungs[2], source),
            "H.264 \u{b7} 240p \u{b7} 8 fps \u{b7} 75 kbit/s"
        );
    }

    #[test]
    fn the_chosen_rate_and_codec_are_those_of_every_rendition() {
        for (fps, codec, name) in [
            (10, Codec::H264, "480p-300"),
            (15, Codec::H265, "480p-300-hevc"),
        ] {
            let encoded = encoding(&plan(512, 480, fps, codec), camera(1280, 720, 30));
            assert_eq!(encoded.renditions.len(), 5);
            assert_eq!(encoded.renditions[4].name, name);
            for rendition in encoded.renditions {
                assert_eq!(rendition.rate, FrameRate::new(fps, 1).ok());
                assert_eq!(rendition.config.codec, codec);
            }
        }
    }

    #[test]
    fn only_what_somebody_watches_counts_as_sent() {
        let plan = plan(256, 240, 15, Codec::H264);
        let mut status = PublishStatus::default();
        assert_eq!(plan.watched(&status), None);
        let encoding = RenditionState::Encoding {
            encoder: "openh264".into(),
        };
        status
            .renditions
            .insert("240p-75".into(), RenditionState::Idle);
        status.renditions.insert("144p-48".into(), encoding);
        assert_eq!(plan.watched(&status).map(|rung| rung.height), Some(144));
    }
}
