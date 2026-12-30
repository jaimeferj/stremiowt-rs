//! Our own camera. Sending the picture and looking at it are independent, but it only films while Stremio shows the
//! picture, or at least the sign that the camera is on.

use std::collections::BTreeSet;
use std::time::Duration;

use iroh::EndpointId;
use iroh_live::Node;
use iroh_live::media::spec::ParseSpecError;
use iroh_live::media::video::encode::Codec;
use iroh_live::media::video::{FrameRate, Size, capture};
use iroh_live::media::{
    Error, LocalBroadcast, NetworkSample, OpenOptions, PublishStatus, Rate, RenditionState,
    SlotState, VideoEncoding, VideoFormat, VideoFrames, VideoRendition, VideoSource,
    VideoSourceSpec,
};
use n0_watcher::Watcher;
use tokio::sync::watch;
use tokio::time::{Instant, timeout_at};

use crate::call::Wanted;
use crate::codec::{self, Offers};
use crate::memory::{Copying, in_memory};
use crate::own::{self, Own};
use crate::pictures::Pictures;
use crate::quality::{self, Rung, Uplink};
use crate::wire::{Is, Join, Quality, say};

/// How often the connection is looked at. The library measures it as often.
const LOOK_EVERY: Duration = Duration::from_millis(200);

/// What we offer the others at one moment.
#[derive(Clone, Debug, PartialEq)]
struct Plan {
    /// Each with the change since which it is on offer without a break.
    rungs: Vec<(Rung, u32)>,
    codec: Codec,
    fps: u32,
}

impl Plan {
    /// What is offered from the change number `change` on. A picture that is on offer already, in `live`, stays the same one.
    fn new(rungs: Vec<Rung>, codec: Codec, fps: u32, live: Option<&Self>, change: u32) -> Self {
        let live = live.filter(|live| live.codec == codec);
        let since = |rung: &Rung| {
            let mut before = live.into_iter().flat_map(|live| &live.rungs);
            before
                .find(|(offered, _)| offered == rung)
                .map_or(change, |(_, since)| *since)
        };
        let rungs = rungs.into_iter().map(|rung| (rung, since(&rung))).collect();
        Self { rungs, codec, fps }
    }

    /// H.265 has names of its own, so that a receiver knows which decoder failed. Another bitrate is another name: under
    /// the same one, the library goes on telling the receivers the old bitrate. And one that was taken away gets another
    /// name when it comes back: a receiver may still have its end, takes everything after that for a fault, and closes the
    /// connection, with the voice.
    fn name(&self, (rung, since): &(Rung, u32)) -> String {
        let codec = if self.codec == Codec::H265 {
            codec::HEVC
        } else {
            ""
        };
        format!("{}p-{}-{since}{codec}", rung.height, rung.kbps)
    }

    /// The largest one that somebody watches. The others are not even encoded.
    fn watched(&self, status: &PublishStatus) -> Option<&Rung> {
        let mut largest_first = self.rungs.iter().rev();
        let watched = largest_first.find(|offered| {
            matches!(
                status.renditions.get(&self.name(offered)),
                Some(RenditionState::Encoding { .. })
            )
        });
        watched.map(|(rung, _)| rung)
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

/// The size that is really sent. Intel's driver for Linux moves the colours 32 lines up in the pictures that it gets to
/// encode, unless the height rounded up to 16 is a multiple of 32. These are the nearest that are. Seen with iHD 26.1.2 on a
/// Core Ultra 7 355.
fn size(rung: &Rung) -> Size {
    let (width, height) = match rung.height {
        144 if cfg!(target_os = "linux") => (260, 146),
        240 if cfg!(target_os = "linux") => (430, 242),
        360 if cfg!(target_os = "linux") => (626, 352),
        height => (rung.width, height),
    };
    Size::new(width, height)
}

fn encoding(plan: &Plan, source: VideoFormat) -> VideoEncoding {
    let rate = frame_rate(plan.fps);
    VideoEncoding::ladder(plan.rungs.iter().map(|offered| {
        let (rung, _) = offered;
        let mut encoded = VideoRendition::new(plan.name(offered)).with_size(size(rung));
        encoded.config.codec = plan.codec;
        encoded.config.bitrate = Some(Rate::from_kbps(rung.kbps));
        if source.rate > rate {
            encoded = encoded.with_rate(rate);
        }
        encoded
    }))
}

/// What the camera is asked for. That only changes while it is closed.
fn opening(settings: Quality) -> (Size, FrameRate) {
    let size = if settings.height >= 480 {
        Size::new(854, 480)
    } else {
        Size::new(640, 360)
    };
    (size, frame_rate(settings.fps))
}

/// For so long nobody may watch while an encoder starts again.
const STARTS: Duration = Duration::from_secs(2);

/// What we have said that we send.
#[derive(Default)]
struct Sending {
    said: String,
    /// Since when nobody watches, without a word about it.
    nobody: Option<Instant>,
}

impl Sending {
    /// Whether `profile` is news, which is then said. With an empty one nobody watches, and `at_once` tells that it stays so.
    fn is_news(&mut self, profile: &str, at_once: bool, now: Instant) -> bool {
        if self.said == profile || at_once || !profile.is_empty() {
            self.nobody = None;
        } else if now.duration_since(*self.nobody.get_or_insert(now)) < STARTS {
            return false;
        }
        let is_news = self.said != profile;
        self.said = profile.into();
        is_news
    }
}

/// How long Stremio may take to show the sign, and then the first picture. The program waits 10 seconds for both.
const SHOWN_WITHIN: Duration = Duration::from_secs(4);

/// How long our camera may be closed because Stremio shows nothing, and still open again by itself.
const AWAY: Duration = Duration::from_secs(60);

pub struct Camera {
    node: Node,
    broadcast: LocalBroadcast,
    /// For tests.
    made_up: Option<VideoSourceSpec>,
    pictures: Pictures,
    on_page: bool,
    wanted: watch::Receiver<Wanted>,
    offers: watch::Receiver<Offers>,
    /// How many times what we offer has changed in this call.
    changes: u32,
}

impl Camera {
    pub fn new(
        node: Node,
        broadcast: LocalBroadcast,
        pictures: Pictures,
        join: &Join,
        wanted: watch::Receiver<Wanted>,
        offers: watch::Receiver<Offers>,
    ) -> Result<Self, ParseSpecError> {
        Ok(Self {
            node,
            broadcast,
            made_up: join.picture.as_deref().map(str::parse).transpose()?,
            pictures,
            on_page: join.windows.is_none(),
            wanted,
            offers,
            changes: 0,
        })
    }

    /// Shows our picture, or without `frames` only the sign, and waits until it was seen.
    async fn is_seen(&self, frames: Option<VideoFrames>, until: Instant) -> bool {
        let turn = self.pictures.film(self.node.id(), frames);
        let seen = self.pictures.seen(turn);
        if self.on_page {
            return timeout_at(until, seen).await.is_ok();
        }
        // The first window can take long to open. The person may stop it at any time.
        seen.await;
        true
    }

    async fn open(&self, (size, rate): (Size, FrameRate)) -> Result<VideoSource, Error> {
        let source = match &self.made_up {
            Some(picture) => picture.clone(),
            None => VideoSourceSpec::Camera(best().await),
        };
        let options = OpenOptions::default().with_size(size).with_framerate(rate);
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

    /// Sends it, as large as the settings and the connection allow, until that ends. Nobody is seen without seeing
    /// themselves, so it also ends with the `copying` for our own picture. The `source` was `opened` with that.
    async fn send(
        &mut self,
        mut opened: (Size, FrameRate),
        mut source: VideoSource,
        mut copying: Copying,
    ) -> Option<String> {
        let mut format = source.format();
        let mut status = self.broadcast.status();
        let mut tick = tokio::time::interval(LOOK_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut uplink = Uplink::default();
        // The camera can wait for the connection as long as it takes. If it ended, a program from before this would stop
        // looking for it.
        let (mut switch, mut sent) = VideoSource::switchable(format);
        switch.replace(source.clone());
        let mut films = switch.status();
        // What is sent ends with its switch, so the old ones stay until the new one has taken over.
        let mut before = Vec::new();
        let mut is_new = true;
        let mut waits = false;
        let mut hevc_failed = false;
        let mut live = None::<Plan>;
        let mut sending = Sending::default();
        loop {
            let (settings, people) = self.wanted();
            if opened != opening(settings) {
                opened = opening(settings);
                // Nothing else may have the camera when it opens again. Until then the last picture stays.
                switch.clear();
                drop(source);
                source = match self.open(opened).await {
                    Ok(source) => source,
                    Err(error) => return Some(own::why(&error)),
                };
                format = source.format();
                let frames;
                (frames, copying) = in_memory(source.frames());
                self.pictures.film(self.node.id(), Some(frames));
                before.push(switch);
                (switch, sent) = VideoSource::switchable(format);
                if !waits {
                    switch.replace(source.clone());
                }
                films = switch.status();
                is_new = true;
            }
            // In a group each receiver chooses for itself, and nobody gets less because of somebody else's connection.
            let only = people.first().copied();
            let only = only.filter(|_| settings.adaptive && people.len() == 1);
            if only.is_none() {
                uplink = Uplink::default();
            }
            let height = quality::within(settings.height, format.size.height);
            let mut rungs = quality::send(Quality { height, ..settings }, people.len());
            let Some(ceiling) = rungs.last().map(|top| top.kbps) else {
                return Some("budget".into());
            };
            uplink.apply(&mut rungs);
            hevc_failed &= settings.hevc;
            let prefer = settings.hevc && !hevc_failed;
            let codec = codec::choose(prefer, &people, &self.offers.borrow_and_update());
            let next = self.changes + 1;
            let plan = Plan::new(rungs, codec, settings.fps, live.as_ref(), next);
            if is_new || live.as_ref() != Some(&plan) {
                self.changes = next;
                let set = self
                    .broadcast
                    .set_video(sent.clone(), encoding(&plan, format));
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
                is_new = false;
                // Another change before this one has taken over would end what the others see.
                let is_over = |now: &PublishStatus| !matches!(now.video, SlotState::Starting);
                if status.wait_for(is_over).await.is_err() {
                    return Some("the call is over".into());
                }
            }
            if waits != uplink.waits() {
                waits = !waits;
                if waits {
                    switch.clear();
                } else {
                    switch.replace(source.clone());
                }
                say(&Is::Camera {
                    on: true,
                    paused: waits,
                    error: waits.then(|| "full".into()),
                });
            }
            match &*films.borrow_and_update() {
                SlotState::Ended => return Some("it is gone".into()),
                SlotState::Failed(error) => return Some(own::why(error)),
                _ => {}
            }
            let (active, profile) = {
                let status = status.borrow_and_update();
                let is_broken = plan.codec == Codec::H265
                    && status.renditions.iter().any(|(name, state)| {
                        name.ends_with(codec::HEVC) && matches!(state, RenditionState::Failed(_))
                    });
                match &status.video {
                    SlotState::Failed(error) if plan.codec != Codec::H265 => {
                        return Some(own::why(error));
                    }
                    SlotState::Failed(_) => hevc_failed = true,
                    _ => hevc_failed |= is_broken,
                }
                // What is still encoded has no pictures while the camera waits.
                let watched = plan.watched(&status).filter(|_| !waits);
                (
                    watched.map_or(0, |rung| rung.kbps),
                    watched.map_or_else(String::new, |rung| plan.describe(rung, format)),
                )
            };
            if hevc_failed && plan.codec == Codec::H265 {
                tracing::warn!("no H.265 here, going on with H.264");
                continue;
            }
            if matches!(status.borrow().video, SlotState::Running) {
                before.clear();
                if sending.is_news(&profile, waits, Instant::now()) {
                    say(&Is::Sending { profile });
                }
            }
            tokio::select! {
                changed = self.wanted.changed() => if changed.is_err() { return None; },
                Ok(()) = self.offers.changed() => {}
                Ok(()) = films.changed() => {}
                changed = status.changed() => if changed.is_err() { return Some("the call is over".into()); },
                why = copying.failed() => return Some(why),
                _ = tick.tick(), if only.is_some() || sending.nobody.is_some() => {
                    if let Some((link, estimate)) = only.and_then(|id| self.link(id)) {
                        uplink.record(Instant::now().into_std(), link, estimate, settings.upload, ceiling, active);
                    }
                }
            }
        }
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
        let pictures = self.pictures.clone();
        // The time for the sign goes on while the picture is tried again. Or a page that only shows the sign would open the
        // camera for ever.
        let mut until = Instant::now() + SHOWN_WITHIN;
        loop {
            // The sign is there before the camera opens.
            if self.on_page && !self.is_seen(None, until).await {
                return Some("unseen".into());
            }
            // Not before that: until Stremio is back, others can join, and the settings can change.
            let (settings, people) = self.wanted();
            if quality::send(settings, people.len()).is_empty() {
                return Some("budget".into());
            }
            let opened = opening(settings);
            let source = match self.open(opened).await {
                Ok(source) => source,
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
            tokio::select! {
                why = self.send(opened, source, copying) => return why,
                () = pictures.unseen() => self.broadcast.clear_video(),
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
        self.pictures.set(self.node.id(), None);
        self.broadcast.clear_video();
    }

    fn say(on: bool, _: Option<&str>, error: Option<String>) {
        let paused = false;
        say(&Is::Camera { on, paused, error });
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
        Plan::new(quality::send(settings, 1), codec, fps, None, 1)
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
        assert_eq!(high.size, Some(size(&plan.rungs[2].0)));
        assert_eq!(high.config.bitrate, Some(Rate::from_kbps(75)));
        assert_eq!(
            plan.describe(&plan.rungs[2].0, source),
            "H.264 \u{b7} 240p \u{b7} 8 fps \u{b7} 75 kbit/s"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn intel_gets_only_heights_that_it_gives_the_right_colours() {
        for (rung, _) in plan(5000, 480, 15, Codec::H264).rungs {
            let sent = size(&rung);
            assert_eq!(sent.height.next_multiple_of(16) % 32, 0, "{sent:?}");
            assert!(sent.height.abs_diff(rung.height) <= 8 && sent.width.is_multiple_of(2));
        }
    }

    /// Says nothing on a computer without such a card, or without its driver.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_graphics_card_leaves_the_colours_where_they_were() {
        use iroh_live::media::video::{Frame, I420, Output, Surface, decode, encode};
        use iroh_live::moq_net::Timestamp;

        for (codec, name) in [
            (Codec::H264, "avc3.42E01E"),
            (Codec::H265, "hev1.1.6.L93.B0"),
        ] {
            for (rung, _) in plan(5000, 480, 15, codec).rungs {
                let size = size(&rung);
                let mut settings = encode::Config::new(size.width, size.height, frame_rate(15));
                settings.codec = codec;
                settings.backend = encode::Backend::Hardware;
                settings.bitrate = Some(Rate::from_kbps(1000));
                let Ok(mut encoder) = encode::Encoder::new(&settings) else {
                    eprintln!("no graphics card that sends {codec:?}");
                    break;
                };
                let mut settings = decode::Config::new();
                settings.backend = decode::Backend::Hardware;
                settings.output = Output::Cpu;
                let catalog = serde_json::from_value(serde_json::json!({
                    "codec": name, "codedWidth": size.width, "codedHeight": size.height
                }));
                let Ok(mut decoder) = decode::Decoder::new(&catalog.unwrap(), &settings) else {
                    eprintln!("no graphics card that shows {codec:?}");
                    break;
                };

                // Grey, with colours that change from the top to the bottom.
                let (width, height) = (size.width as usize, size.height as usize);
                let blue = |row: usize| u8::try_from(60 + row * 130 / (height / 2)).unwrap();
                let mut pixels = vec![128; width * height];
                for row in 0..height / 2 {
                    pixels.extend(vec![blue(row); width / 2]);
                }
                for row in 0..height / 2 {
                    pixels.extend(vec![255 - blue(row); width / 2]);
                }
                let picture = I420::new(size, pixels).unwrap();

                let mut shown = 0;
                for at in 0..5 {
                    let at = Timestamp::from_millis(at * 66).unwrap();
                    let picture = Surface::I420(picture.clone());
                    encoder.encode(&Frame::new(at, picture)).unwrap();
                    while let Some(sent) = encoder.receive().unwrap() {
                        let (payload, at) = (&sent.payload, sent.timestamp);
                        decoder.decode(payload, at, sent.keyframe).unwrap();
                    }
                    while let Some(frame) = decoder.receive().unwrap() {
                        shown += 1;
                        let got = frame.surface.to_i420().unwrap();
                        assert_eq!(got.size(), size);
                        for row in 0..height / 2 {
                            let middle = row * width / 2 + width / 4;
                            let (u, v) = (got.u()[middle], got.v()[middle]);
                            assert!(
                                u.abs_diff(blue(row)) < 9 && v.abs_diff(255 - blue(row)) < 9,
                                "{codec:?} at {size}, row {row} of the colours: {u} and {v}"
                            );
                        }
                    }
                }
                assert!(shown > 0, "{codec:?} at {size} shows nothing");
            }
        }
    }

    /// Says nothing without Cisco's file, whose path is in STREMIOWT_CODEC.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_encoder_keeps_to_the_bitrate() {
        use iroh_live::media::video::{Frame, I420, Surface, encode};
        use iroh_live::moq_net::Timestamp;

        let Some(file) = std::env::var_os("STREMIOWT_CODEC") else {
            eprintln!("no codec from Cisco");
            return;
        };
        openh264_sys2::use_file(file.into());
        let (rung, _) = plan(256, 240, 15, Codec::H264).rungs[2];
        let size = size(&rung);
        for kbps in [48, 75, 300] {
            let mut settings = encode::Config::new(size.width, size.height, frame_rate(15));
            settings.codec = Codec::H264;
            settings.backend = encode::Backend::Software;
            settings.bitrate = Some(Rate::from_kbps(kbps));
            let mut encoder = encode::Encoder::new(&settings).unwrap();
            let mut bytes = 0;
            for at in 0..150 {
                let picture = I420::new(size, blocks(size, at)).unwrap();
                let at = Timestamp::from_millis(at as u64 * 1000 / 15).unwrap();
                let picture = Surface::I420(picture);
                encoder.encode(&Frame::new(at, picture)).unwrap();
                while let Some(sent) = encoder.receive().unwrap() {
                    bytes += sent.payload.len() as u64;
                }
            }
            let sent = bytes * 8 / 10_000;
            assert!(
                (kbps * 8 / 10..=kbps * 11 / 10).contains(&sent),
                "{sent} kbit/s instead of {kbps}"
            );
        }
    }

    /// Grey blocks that move slowly, with the noise of a camera. Enough for 300 kbit/s: the library's own made-up picture,
    /// a white square, never needs more than 70.
    #[cfg(target_os = "linux")]
    fn blocks(size: Size, at: usize) -> Vec<u8> {
        let dice = |x: usize, y: usize, z: usize| {
            let mixed = (x * 73_856_093) ^ (y * 19_349_663) ^ (z * 83_492_791);
            (mixed.wrapping_mul(2_654_435_761) >> 13) % 256
        };
        let (width, height) = (size.width as usize, size.height as usize);
        let mut pixels = Vec::with_capacity(width * height * 3 / 2);
        for y in 0..height {
            for x in 0..width {
                let grey = 40 + dice((x + at) / 6, y / 6, 0) / 2 + dice(x, y, at + 1) / 32;
                pixels.push(u8::try_from(grey).unwrap());
            }
        }
        pixels.resize(width * height * 3 / 2, 128);
        pixels
    }

    #[test]
    fn the_chosen_rate_and_codec_are_those_of_every_rendition() {
        for (fps, codec, name) in [
            (10, Codec::H264, "480p-300-1"),
            (15, Codec::H265, "480p-300-1-hevc"),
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
    fn a_picture_that_was_taken_away_comes_back_under_another_name() {
        let names = |plan: &Plan| -> Vec<_> { plan.rungs.iter().map(|r| plan.name(r)).collect() };
        let ladder = plan(256, 240, 15, Codec::H264).rungs;
        let all: Vec<_> = ladder.into_iter().map(|(rung, _)| rung).collect();
        let next = |rungs: &[Rung], codec, live: &Plan, change| {
            Plan::new(rungs.to_vec(), codec, 15, Some(live), change)
        };
        let first = Plan::new(all.clone(), Codec::H264, 15, None, 1);
        assert_eq!(names(&first), ["144p-48-1", "180p-60-1", "240p-75-1"]);
        assert_eq!(next(&all, Codec::H264, &first, 2), first);
        let less = next(&all[..1], Codec::H264, &first, 2);
        assert_eq!(names(&less), ["144p-48-1"]);
        let again = next(&all, Codec::H264, &less, 3);
        assert_eq!(names(&again), ["144p-48-1", "180p-60-3", "240p-75-3"]);
        let hevc = next(&all[..1], Codec::H265, &again, 4);
        assert_eq!(names(&hevc), ["144p-48-4-hevc"]);
        let back = next(&all[..1], Codec::H264, &hevc, 5);
        assert_eq!(names(&back), ["144p-48-5"]);
    }

    #[test]
    fn an_encoder_that_starts_again_is_no_news() {
        let mut sending = Sending::default();
        let start = Instant::now();
        let mut is_news = |seconds, profile, at_once| {
            sending.is_news(profile, at_once, start + Duration::from_secs(seconds))
        };
        assert!(!is_news(0, "", false));
        assert!(is_news(1, "240p", false));
        assert!(!is_news(9, "", false));
        assert!(!is_news(10, "240p", false));
        // Another one, and later nobody watches any more.
        assert!(!is_news(11, "", false));
        assert!(is_news(12, "480p", false));
        assert!(!is_news(20, "", false));
        assert!(!is_news(21, "", false));
        assert!(is_news(22, "", false));
        assert!(!is_news(23, "", false));
        // The camera waits for the connection.
        assert!(is_news(24, "480p", false));
        assert!(is_news(24, "", true));
    }

    /// Whoever watches goes on with the same picture. That part says nothing without Cisco's file.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_camera_that_is_on_opens_again_for_more() {
        use iroh::address_lookup::MemoryLookup;
        use tokio::time::{sleep, timeout};

        let join: Join = serde_json::from_value(serde_json::json!({
            "direct": true, "preview": true, "picture": "test:bounce"
        }))
        .unwrap();
        let (_endpoint, node) = crate::person::node_for_test(&MemoryLookup::new()).await;
        let pictures = Pictures::default();
        pictures.start(&join, node.id());
        let broadcast = LocalBroadcast::new();
        let (orders, wanted) = watch::channel(Wanted::default());
        let (_offers, offers) = watch::channel(Offers::new());
        let mut camera = Camera::new(
            node,
            broadcast.clone(),
            pictures.clone(),
            &join,
            wanted,
            offers,
        )
        .unwrap();

        let own = || pictures.follow().borrow().own().cloned();
        let page = async {
            loop {
                if let Some(film) = own() {
                    pictures.is_drawn(&film);
                }
                sleep(Duration::from_millis(20)).await;
            }
        };
        let films = async |size| loop {
            if let Some(mut frames) = own().and_then(|film| film.frames)
                && let Some(frame) = frames.next().await
                && frame.surface.to_i420().unwrap().size() == size
            {
                break;
            }
            sleep(Duration::from_millis(5)).await;
        };
        let names = async |count| {
            let mut status = broadcast.status();
            let is_on = |now: &PublishStatus| {
                matches!(now.video, SlotState::Running) && now.renditions.len() == count
            };
            let now = status.wait_for(is_on).await.unwrap();
            now.renditions.keys().cloned().collect::<Vec<_>>()
        };
        let test = async {
            films(Size::new(640, 360)).await;
            let before = names(3).await;
            let watched = async {
                let codec =
                    std::env::var_os("STREMIOWT_CODEC").filter(|_| cfg!(target_os = "linux"));
                let Some(file) = codec else {
                    eprintln!("no codec from Cisco");
                    return std::future::pending().await;
                };
                #[cfg(target_os = "linux")]
                openh264_sys2::use_file(file.into());
                let track = broadcast.consume().track(&before[0]).unwrap();
                let mut track = track.subscribe(None).await.unwrap();
                while track.recv_group().await.unwrap().is_some() {}
            };
            let more = async {
                sleep(Duration::from_millis(300)).await;
                orders.send_modify(|wanted| {
                    wanted.quality.height = 480;
                    wanted.quality.upload = 1000;
                });
                films(Size::new(854, 480)).await;
                let after = names(5).await;
                assert_eq!(after[..3], before);
                // Sooner than what is sent was handed over.
                for (height, wait) in [480, 360, 240].repeat(10).into_iter().zip(0..) {
                    orders.send_modify(|wanted| wanted.quality.height = height);
                    sleep(Duration::from_millis(wait)).await;
                }
                assert_eq!(names(3).await, before);
                sleep(Duration::from_millis(300)).await;
            };
            tokio::select! {
                () = watched => panic!("the picture ended for those who watch"),
                () = more => {}
            }
        };
        let test = timeout(Duration::from_secs(10), test);
        tokio::select! {
            why = camera.run(None) => panic!("{why:?}"),
            () = page => {}
            done = test => done.unwrap(),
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
            .insert("240p-75-1".into(), RenditionState::Idle);
        status.renditions.insert("144p-48-1".into(), encoding);
        assert_eq!(plan.watched(&status).map(|rung| rung.height), Some(144));
    }
}
