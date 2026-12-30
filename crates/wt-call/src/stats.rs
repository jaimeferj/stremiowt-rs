//! What the call really sends and receives, whenever the panel asks. See docs/adr/live-numbers.md.
//!
//! The library keeps all of it anyway, so nothing is measured for this.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use iroh::{EndpointId, Watcher as _};
use iroh_live::Node;
use iroh_live::media::{
    LocalBroadcast, NetworkSample, PublishStats, VideoPlaybackStats, video::Size,
};
use tokio::sync::{Notify, watch};

use crate::call::Wanted;
use crate::codec::HEVC;
use crate::person::{self, Downloads};
use crate::wire::{Is, Measured, Numbers, Theirs, say};

/// Says it once each time that somebody `asked`.
pub async fn follow(
    node: Node,
    ours: LocalBroadcast,
    wanted: watch::Receiver<Wanted>,
    downloads: Downloads,
    asked: Arc<Notify>,
) {
    loop {
        asked.notified().await;
        let people = wanted.borrow().people.clone();
        let sessions = node.sessions().get();
        let links: Vec<_> = (sessions.iter())
            .map(|session| {
                // The library keeps the last sample while the connection has no way to go.
                let goes = session.network_paths().iter().any(|path| path.selected);
                let sample = goes.then(|| session.sample());
                (session.peer(), sample.unwrap_or_default())
            })
            .collect();
        let shown = person::playing(&downloads);
        say(&Is::Numbers(numbers(
            &people,
            &links,
            &ours.stats(),
            &shown,
        )));
    }
}

/// `links` has two for a person if both called each other.
fn numbers(
    people: &BTreeSet<EndpointId>,
    links: &[(EndpointId, NetworkSample)],
    ours: &PublishStats,
    shown: &BTreeMap<EndpointId, VideoPlaybackStats>,
) -> Numbers {
    let theirs = |id: EndpointId| {
        let links = links.iter().filter(move |(peer, _)| *peer == id);
        links.map(|(_, link)| link)
    };
    let camera = ours.renditions.iter().filter_map(|(name, encoder)| {
        let kbps = encoder.bitrate.map(|rate| kbit(rate.as_bps()));
        // Hardly any picture is measured at exactly 15 each second.
        let fps = encoder.fps.map(|fps| fps.round() as u32);
        measured(name, encoder.size, fps, kbps)
    });
    let people = people.iter().map(|id| Theirs {
        id: id.to_string(),
        down: sum(theirs(*id).map(|link| link.throughput)),
        // Of the one that brings their picture. The other has nothing to do.
        rtt: theirs(*id)
            .max_by_key(|link| link.throughput)
            .and_then(|link| link.rtt)
            .map(|rtt| rtt.as_millis() as u64),
        picture: shown
            .get(id)
            .and_then(|video| measured(&video.rendition, video.size, video.fps, None)),
    });
    Numbers {
        up: sum(links.iter().map(|(_, link)| link.send_rate)),
        down: sum(links.iter().map(|(_, link)| link.throughput)),
        camera: camera.collect(),
        people: people.collect(),
    }
}

/// The library keeps the last size when no more pictures come. Only those that still do have `fps`.
fn measured(
    rendition: &str,
    size: Option<Size>,
    fps: Option<u32>,
    kbps: Option<u64>,
) -> Option<Measured> {
    let (size, fps) = size.zip(fps)?;
    Some(Measured {
        width: size.width,
        height: size.height,
        fps,
        hevc: rendition.contains(HEVC),
        kbps,
    })
}

/// In kbit/s. If one of them is not known, neither is the sum. The same if there is none.
fn sum(rates: impl Iterator<Item = Option<u64>>) -> Option<u64> {
    let rates = rates.collect::<Option<Vec<u64>>>()?;
    let total = rates
        .iter()
        .fold(0_u64, |sum, rate| sum.saturating_add(*rate));
    (!rates.is_empty()).then(|| kbit(total))
}

fn kbit(bits: u64) -> u64 {
    bits.saturating_add(500) / 1000
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use iroh_live::media::{EncodeStats, Rate};

    use super::*;

    fn link(up: Option<u64>, down: Option<u64>) -> NetworkSample {
        NetworkSample {
            send_rate: up,
            throughput: down,
            rtt: Some(Duration::from_millis(23)),
            ..NetworkSample::default()
        }
    }

    fn encoder(width: u32, height: u32, now: Option<(f32, u64)>) -> EncodeStats {
        EncodeStats {
            size: Some(Size { width, height }),
            fps: now.map(|(fps, _)| fps),
            bitrate: now.map(|(_, bps)| Rate::from_bps(bps)),
            ..EncodeStats::default()
        }
    }

    #[test]
    fn everything_that_is_measured() {
        let [ana, bea] = [(); 2].map(|()| iroh::SecretKey::generate().public());
        let idle = NetworkSample {
            rtt: Some(Duration::from_millis(5)),
            ..link(Some(1_000), Some(5_300))
        };
        let links = [
            (ana, link(Some(60_400), Some(80_000))),
            (bea, link(Some(50_000), Some(10_300))),
            (bea, idle),
        ];
        let ours = PublishStats {
            renditions: BTreeMap::from([
                ("240p-90-1".into(), encoder(430, 242, Some((14.6, 71_499)))),
                (
                    "144p-48-2-hevc".into(),
                    encoder(256, 144, Some((15.2, 40_000))),
                ),
                // Nobody watches this one any more.
                ("360p-250-3".into(), encoder(640, 360, None)),
            ]),
            ..PublishStats::default()
        };
        let playing = VideoPlaybackStats {
            rendition: "240p-90-1-hevc".into(),
            size: Some(Size {
                width: 320,
                height: 240,
            }),
            fps: Some(15),
            ..VideoPlaybackStats::default()
        };
        // The last picture stays on the screen, but no more come.
        let stopped = VideoPlaybackStats {
            fps: None,
            ..playing.clone()
        };
        let shown = BTreeMap::from([(ana, playing), (bea, stopped)]);
        let said = numbers(&BTreeSet::from([ana, bea]), &links, &ours, &shown);
        assert_eq!((said.up, said.down), (Some(111), Some(96)));
        let camera: Vec<_> = (said.camera.iter())
            .map(|size| (size.width, size.height, size.fps, size.kbps, size.hevc))
            .collect();
        let sizes = [
            (256, 144, 15, Some(40), true),
            (430, 242, 15, Some(71), false),
        ];
        assert_eq!(camera, sizes);
        let of = |id: EndpointId| {
            let id = id.to_string();
            said.people.iter().find(|theirs| theirs.id == id).unwrap()
        };
        let picture = of(ana).picture.as_ref().unwrap();
        assert_eq!((picture.width, picture.height), (320, 240));
        assert!(picture.hevc && picture.kbps.is_none());
        assert_eq!((of(ana).down, of(ana).rtt), (Some(80), Some(23)));
        assert_eq!((of(bea).down, of(bea).rtt), (Some(16), Some(23)));
        assert!(of(bea).picture.is_none());
    }

    #[test]
    fn what_is_not_known_is_not_zero() {
        let [ana, bea] = [(); 2].map(|()| iroh::SecretKey::generate().public());
        let people = BTreeSet::from([ana, bea]);
        let said = |links: &[_]| {
            let (ours, shown) = (PublishStats::default(), BTreeMap::new());
            numbers(&people, links, &ours, &shown)
        };
        let nobody = said(&[]);
        assert_eq!((nobody.up, nobody.down), (None, None));
        assert!(nobody.people.iter().all(|theirs| theirs.down.is_none()));
        // The second has just come.
        let one = said(&[(ana, link(Some(1000), Some(1000))), (bea, link(None, None))]);
        assert_eq!((one.up, one.down), (None, None));
        let quiet = said(&[(ana, link(Some(0), Some(0)))]);
        assert_eq!((quiet.up, quiet.down), (Some(0), Some(0)));
    }
}
