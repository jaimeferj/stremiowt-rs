//! One other person in the call: reaching them, hearing and seeing them, and saying how that goes.

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use iroh::{EndpointId, TransportAddr};
use iroh_live::layout::LiveLayout;
use iroh_live::media::{
    Adaptation, AudioMode, AudioPlaybackStats, Delay, Error as MediaError, NetworkSample, Player,
    PlayerConfig, RenditionMode, SlotState, SubscriptionExt, VideoPlaybackStats, video,
};
use iroh_live::node::{LinkId, ServingLink};
use iroh_live::{Node, Reach};
use n0_watcher::Watcher;
use tokio::sync::watch as channel;

use crate::call::Wanted;
use crate::codec::{self, Codecs};
use crate::memory::{Copying, in_memory};
use crate::pictures::Pictures;
use crate::quality::{self, Overload};
use crate::sound::Speaker;
use crate::wire::{Is, Way, say};

/// What everybody's voice and picture are called under their own name.
pub const CALL: &str = "call";

/// How far behind we play: the least, and the most on a connection that stutters. What comes later than that is left
/// out, so a call never falls behind.
const DELAY: Delay = Delay {
    min: Some(Duration::from_millis(60)),
    max: Some(Duration::from_millis(400)),
};

const LOOK_EVERY: Duration = Duration::from_millis(200);

/// Going from one codec or bitrate to another, a camera offers nothing for a moment. Only after this long is it off.
const GAP: Duration = Duration::from_secs(2);

/// Louder than this is a voice. What the microphone's noise filter leaves over is well under it.
const VOICE_LEVEL: f32 = 0.015;

/// Someone who breathes in still talks.
const STILL_TALKS: Duration = Duration::from_millis(600);

const FIRST_WAIT: Duration = Duration::from_millis(200);
const LONGEST_WAIT: Duration = Duration::from_secs(2);

fn adaptation() -> Adaptation {
    let mut settings = Adaptation::default();
    settings.loss_step_down = 0.05;
    settings.loss_emergency = 0.15;
    settings.upgrade_hold = Duration::from_secs(8);
    settings.post_downgrade_cooldown = Duration::from_secs(8);
    settings
}

#[derive(Clone, Default)]
pub(crate) struct Incoming {
    camera: bool,
    requested: bool,
    paused: bool,
    link: Option<(LinkId, u64)>,
    /// What an old picture takes, in bit/s.
    old: u64,
    /// What plays their voice and picture, while it is there.
    player: Weak<Player>,
}

/// The camera that somebody offers.
#[derive(Clone, Copy)]
struct Offered {
    /// What its smallest picture takes, in bit/s.
    least: u64,
    /// From a program that knows one size only, whatever our limits are.
    is_old: bool,
}

impl Offered {
    fn new(sizes: impl Iterator<Item = (Option<u32>, Option<u64>)>) -> Option<Self> {
        let sizes: Vec<_> = sizes.collect();
        if sizes.is_empty() {
            return None;
        }
        let least = sizes.iter().filter_map(|(_, bps)| *bps).min();
        Some(Self {
            least: least.map_or(u64::MAX, quality::with_overhead),
            is_old: sizes == [(Some(360), Some(500_000))],
        })
    }
}

pub(crate) type Downloads = Arc<Mutex<BTreeMap<EndpointId, Incoming>>>;

/// How the picture of each goes that is playing.
pub(crate) fn playing(downloads: &Downloads) -> BTreeMap<EndpointId, VideoPlaybackStats> {
    let players: Vec<_> = downloads
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter_map(|(id, incoming)| Some((*id, incoming.player.upgrade()?)))
        .collect();
    let videos = players.iter();
    videos
        .filter_map(|(id, player)| Some((*id, player.stats().video?)))
        .collect()
}

struct Viewer {
    id: EndpointId,
    pictures: Pictures,
    wanted: channel::Receiver<Wanted>,
    downloads: Downloads,
    codecs: Codecs,
    retry: u64,
    overload: Overload,
    offered: Option<(Offered, Instant)>,
}

impl Viewer {
    fn offered(&mut self, camera: Option<Offered>, now: Instant) -> Option<Offered> {
        if let Some(camera) = camera {
            self.offered = Some((camera, now));
        }
        self.offered
            .filter(|(_, at)| now.duration_since(*at) < GAP)
            .map(|(camera, _)| camera)
    }

    fn allowance(
        &mut self,
        camera: Option<Offered>,
        link: Option<&ServingLink>,
        requested: bool,
        retry: u64,
    ) -> u64 {
        if self.retry != retry {
            self.retry = retry;
            self.overload = Overload::default();
        }
        let (limits, people) = {
            let wanted = self.wanted.borrow_and_update();
            (wanted.quality, wanted.people.len())
        };
        let mut downloads = self
            .downloads
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let incoming = downloads.entry(self.id).or_default();
        incoming.camera = camera.is_some();
        incoming.requested = requested;
        incoming.old = camera.map_or(0, |camera| if camera.is_old { camera.least } else { 0 });
        incoming.link = link.and_then(|link| Some((link.id, link.sample.throughput?)));
        // An old picture comes on top, so it takes nothing from the others. Nor does one that the person closed.
        let cameras = downloads
            .iter()
            .filter(|(id, other)| {
                other.camera && other.old == 0 && (other.requested || **id == self.id)
            })
            .count();
        let old = downloads
            .values()
            .map(|other| other.old)
            .fold(0_u64, u64::saturating_add);
        let mut share = quality::receive(limits.download, people, cameras);
        let links: BTreeMap<_, _> = downloads.values().filter_map(|other| other.link).collect();
        let total = links.values().copied().fold(0_u64, u64::saturating_add);
        if let Some(camera) = camera.filter(|camera| camera.is_old) {
            share = share.max(camera.least);
        }
        let fits = camera.is_some_and(|camera| camera.least <= share);
        let slow = link
            .and_then(|link| link.sample.delivery)
            .is_some_and(|bps| bps < quality::smallest());
        let over = total > (u64::from(limits.download) * 1000).saturating_add(old);
        let watching = camera.is_some() && requested && limits.receive;
        self.overload
            .record(watching && fits && (slow || over), Instant::now());
        let paused = limits.receive && camera.is_some() && (self.overload.paused || !fits);
        downloads.entry(self.id).or_default().paused = paused;
        if watching && !paused { share } else { 0 }
    }

    /// What came in last would count against the others until there is a connection again.
    fn receives_nothing(&self) {
        let mut downloads = self
            .downloads
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(incoming) = downloads.get_mut(&self.id) {
            incoming.link = None;
        }
    }

    fn plays_with(&self, player: &Arc<Player>) {
        self.downloads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(self.id)
            .or_default()
            .player = Arc::downgrade(player);
    }

    fn clear(&self) {
        self.codecs.forget(self.id);
        self.downloads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.id);
        self.pictures.set(self.id, None);
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.clear();
    }
}

#[test]
fn video_requires_demand_a_budget_and_a_retry_after_overload() {
    let id = iroh::SecretKey::generate().public();
    let (orders, wanted) = channel::channel(Wanted::default());
    orders.send_modify(|current| {
        current.people.insert(id);
    });
    let mut viewer = Viewer {
        id,
        pictures: Pictures::default(),
        wanted,
        downloads: Downloads::default(),
        codecs: Codecs::default(),
        retry: 0,
        overload: Overload::default(),
        offered: None,
    };
    let offers = |height, bps| Offered::new([(Some(height), bps)].into_iter());
    let small = offers(144, Some(48_000));
    assert_eq!(viewer.allowance(None, None, true, 0), 0);
    assert_eq!(viewer.allowance(small, None, false, 0), 0);
    assert_eq!(viewer.allowance(offers(144, None), None, true, 0), 0);
    let large = offers(144, Some(500_000));
    assert_eq!(viewer.allowance(large, None, true, 0), 0);
    assert_eq!(viewer.allowance(small, None, true, 0), 192_000);
    orders.send_modify(|current| current.quality.download = 64);
    assert_eq!(viewer.allowance(small, None, true, 0), 0);
    orders.send_modify(|current| current.quality.download = 128);
    viewer.overload.paused = true;
    assert_eq!(viewer.allowance(small, None, true, 0), 0);
    assert_eq!(viewer.allowance(small, None, true, 1), 64_000);
    orders.send_modify(|current| current.quality.receive = false);
    assert_eq!(viewer.allowance(small, None, true, 2), 0);
    assert!(!viewer.downloads.lock().unwrap()[&id].paused);
}

#[test]
fn a_camera_is_only_off_when_it_offers_nothing_for_a_while() {
    let id = iroh::SecretKey::generate().public();
    let mut viewer = Viewer {
        id,
        pictures: Pictures::default(),
        wanted: channel::channel(Wanted::default()).1,
        downloads: Downloads::default(),
        codecs: Codecs::default(),
        retry: 0,
        overload: Overload::default(),
        offered: None,
    };
    let start = Instant::now();
    let small = Offered::new([(Some(144), Some(48_000))].into_iter());
    let mut is_on = |seconds, camera| {
        let now = start + Duration::from_secs(seconds);
        viewer.offered(camera, now).is_some()
    };
    assert!(!is_on(0, None));
    assert!(is_on(1, small));
    assert!(is_on(2, None));
    assert!(is_on(3, small));
    assert!(is_on(4, None));
    assert!(!is_on(5, None));
}

#[test]
fn each_is_as_loud_as_we_want() {
    let [ana, bea, carla] = [(); 3].map(|()| iroh::SecretKey::generate().public());
    let list = [
        ana.to_string(),
        "nobody".into(),
        bea.to_string(),
        carla.to_string(),
    ];
    let volumes = volumes(&list, &[0, 10, 50, 255]);
    let gains = [ana, bea, carla].map(|id| gain(&volumes, id));
    assert_eq!(gains, [0.0, 0.125, 1.0]);
    // Who is not in the list, like everybody beside an older program.
    assert_eq!(gain(&BTreeMap::new(), ana), 1.0);
}

#[test]
fn who_is_turned_down_still_talks() {
    let level = |peak, rms| AudioPlaybackStats {
        peak,
        rms: Some(rms),
        ..Default::default()
    };
    assert!(is_voice(&level(0.0, 0.1)));
    assert!(!is_voice(&level(1.0, 0.001)));
}

/// Such a program has one picture of 360 lines and 500 kbit/s, which is more than the usual download.
#[test]
fn the_only_picture_of_an_older_program_is_shown_beside_the_others() {
    let [old, new] = [(); 2].map(|()| iroh::SecretKey::generate().public());
    let (orders, wanted) = channel::channel(Wanted::default());
    orders.send_modify(|current| {
        current.people.extend([old, new]);
    });
    let downloads = Downloads::default();
    let [mut old, mut new] = [old, new].map(|id| Viewer {
        id,
        pictures: Pictures::default(),
        wanted: wanted.clone(),
        downloads: downloads.clone(),
        codecs: Codecs::default(),
        retry: 0,
        overload: Overload::default(),
        offered: None,
    });
    let single = Offered::new([(Some(360), Some(500_000))].into_iter());
    let ladder = [(144, 48_000), (360, 500_000)];
    let ladder = Offered::new(
        ladder
            .map(|(height, bps)| (Some(height), Some(bps)))
            .into_iter(),
    );
    assert_eq!(old.allowance(single, None, true, 0), 625_000);
    assert_eq!(new.allowance(ladder, None, true, 0), 128_000);
    assert_eq!(old.allowance(single, None, true, 0), 625_000);

    // With two of today's, one that the person closed leaves its share to the other.
    assert_eq!(old.allowance(ladder, None, true, 0), 64_000);
    assert_eq!(new.allowance(ladder, None, true, 0), 64_000);
    assert_eq!(old.allowance(ladder, None, false, 0), 0);
    assert_eq!(new.allowance(ladder, None, true, 0), 128_000);

    orders.send_modify(|current| current.quality.receive = false);
    assert_eq!(old.allowance(single, None, true, 0), 0);
}

/// Until it is dropped, it calls them again whenever the connection is lost.
pub async fn hear(
    node: Node,
    id: EndpointId,
    speaker: Speaker,
    pictures: Pictures,
    wanted: channel::Receiver<Wanted>,
    downloads: Downloads,
    codecs: Codecs,
) {
    let mut viewer = Viewer {
        id,
        pictures,
        wanted,
        downloads: downloads.clone(),
        codecs,
        retry: 0,
        overload: Overload::default(),
        offered: None,
    };
    let player = Mutex::new(None);
    tokio::join!(
        listen(&node, speaker, &player, &mut viewer),
        watch(&node, id, &player, &downloads)
    );
}

async fn listen(
    node: &Node,
    mut speaker: Speaker,
    player: &Mutex<Option<Arc<Player>>>,
    viewer: &mut Viewer,
) {
    let mut wait = FIRST_WAIT;
    loop {
        let started = Instant::now();
        let ended = listen_once(node, &mut speaker, player, viewer).await;
        viewer.codecs.forget(viewer.id);
        viewer.receives_nothing();
        set(player, None);
        if let Err(error) = ended {
            tracing::debug!(%error, "not connected");
            // Not at once: over a short interruption, the last picture stays.
            viewer.clear();
        }
        if started.elapsed() > LONGEST_WAIT * 5 {
            wait = FIRST_WAIT;
        }
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(LONGEST_WAIT);
    }
}

async fn listen_once(
    node: &Node,
    speaker: &mut Speaker,
    shared: &Mutex<Option<Arc<Player>>>,
    viewer: &mut Viewer,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let id = viewer.id;
    let path = LiveLayout::default().path(id, CALL)?;
    // For a moment after a lost connection, the library still answers with what is no longer there.
    node.connect(id).await?;
    let subscription = node.subscribe(path, Reach::Direct(id)).await?;
    let codecs = viewer.codecs.clone();
    let offers = codecs.read(id, &subscription);
    tokio::pin!(offers);
    let mut reading = true;
    let theirs = subscription.remote_broadcast();
    let mut catalog = theirs.catalog();
    let mut seen = viewer.pictures.follow();
    let mut codec = viewer.pictures.codec.subscribe();
    let (signals, sample) = channel::channel(NetworkSample::default());
    theirs.set_network(move || *sample.borrow());
    let mut path = None;
    let mut generation = 0;
    // The attempt that ended without a picture, and why. Better none than a black one that nobody explains. The voice goes on.
    let mut blind = None;
    let mut trouble = None;
    let mut tick = tokio::time::interval(LOOK_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let engine = speaker.borrow_and_update().clone();
        let config = PlayerConfig::default()
            .with_latency(DELAY)
            .with_adaptation(adaptation())
            .with_audio(AudioMode::play_or_decode(engine))
            .with_rendition(RenditionMode::Off);
        let player = Arc::new(theirs.play(config)?);
        let status = player.status();
        set(shared, Some(player.clone()));
        viewer.plays_with(&player);
        // A new player starts as loud as they come.
        let mut volume = None;
        let mut showing = None;
        let mut had_picture = None;
        let mut last_error = None;
        let mut hevc_failure = None;
        let mut copying = None;
        loop {
            let (camera, hevc) =
                catalog
                    .borrow_and_update()
                    .as_ref()
                    .map_or((None, false), |catalog| {
                        let video = &catalog.video.renditions;
                        let sizes = video.values().map(|size| (size.coded_height, size.bitrate));
                        let hevc = video.keys().any(|name| name.contains(codec::HEVC));
                        (Offered::new(sizes), hevc)
                    });
            let (requested, retry) = {
                let seen = seen.borrow_and_update();
                (seen.receives(id), seen.retry)
            };
            let (error, failure) = {
                let status = status.borrow();
                let failure = match &status.video {
                    SlotState::Failed(error) => Some(error.clone()),
                    _ => None,
                };
                (status.switch_error.clone(), failure)
            };
            // After a change to H.264, the player says for a moment longer how H.265 failed.
            let no_decoder = showing == Some(true)
                && camera.is_some()
                && !hevc
                && failure != hevc_failure
                && failure.as_ref().is_some_and(|error| has_no_decoder(error));
            if no_decoder {
                blind = Some(retry);
                trouble = Some("no-decoder");
                viewer.pictures.cannot_show(id);
            }
            let mut camera = viewer.offered(camera, Instant::now());
            if camera.is_none() {
                blind = None;
            } else if blind == Some(retry) {
                camera = None;
            }
            let link = subscription.serving_link();
            let share = viewer.allowance(camera, link.as_ref(), requested, retry);
            // After `allowance`, which takes note of what is wanted: a change in between would wait for the next tick.
            let wanted = gain(&viewer.wanted.borrow().volumes, id);
            if volume != Some(wanted) {
                player.set_volume(wanted);
                volume = Some(wanted);
            }
            let current = link
                .as_ref()
                .map(|link| (link.id, link.sample.path_generation, share));
            if current != path {
                path = current;
                generation += 1;
            }
            let mut network = link.map(|link| link.sample).unwrap_or_default();
            network.path_generation = generation;
            let least = camera.map_or(0, |camera| camera.least);
            network.delivery = Some(network.delivery.unwrap_or(least).min(share));
            signals.send_replace(network);
            let show = share > 0;
            // The player may still show another size, whose decoder opened before.
            if show && hevc && (failure.is_some() || (error.is_some() && error != last_error)) {
                codecs.decoder_failed();
            }
            if hevc {
                hevc_failure = failure;
            }
            last_error = error;
            if showing != Some(show) {
                player.set_rendition(if show {
                    RenditionMode::Auto
                } else {
                    RenditionMode::Off
                });
                showing = Some(show);
            }
            // One that the person closed, never asked for or can't see now can still be shown. One that the connection
            // can't take can't.
            let has_picture = show || (camera.is_some() && !requested);
            if had_picture != Some(has_picture) {
                let copies = has_picture.then(|| in_memory(player.video_frames()));
                let (frames, new) = copies.unzip();
                viewer.pictures.set(id, frames);
                copying = new;
                had_picture = Some(has_picture);
            }
            if let Some(error) = trouble.take() {
                say(&Is::Pictures {
                    shown: viewer.pictures.all_shown(),
                    error: Some(error.to_owned()),
                });
            }
            tokio::select! {
                () = &mut offers, if reading => reading = false,
                () = theirs.closed() => return Ok(()),
                () = alone(node, id) => return Ok(()),
                // The loudspeaker appeared.
                Ok(()) = speaker.changed() => break,
                // A codec appeared. The player keeps the error of the attempt before it.
                Ok(()) = codec.changed(), if blind.is_some() => {
                    blind = None;
                    break;
                }
                Ok(()) = catalog.changed() => {}
                Ok(_) = seen.wait_for(|seen| seen.receives(id) != requested || seen.retry != retry) => {}
                Ok(()) = viewer.wanted.changed() => {}
                _ = tick.tick() => {}
                _ = failed(&mut copying) => {
                    copying = None;
                    blind = Some(retry);
                    trouble = Some("no-copy");
                }
            }
        }
    }
}

/// Until no connection to them is left. The library then waits seconds for another one, but never makes it.
async fn alone(node: &Node, id: EndpointId) {
    let mut sessions = node.sessions();
    let mut now = sessions.get();
    while now.iter().any(|session| session.peer() == id) {
        match sessions.updated().await {
            Ok(new) => now = new,
            Err(_) => return,
        }
    }
}

async fn failed(copying: &mut Option<Copying>) -> String {
    match copying {
        Some(copying) => copying.failed().await,
        None => std::future::pending().await,
    }
}

fn has_no_decoder(error: &MediaError) -> bool {
    match error {
        MediaError::NoDecoder { .. } => true,
        // This is how a program built without any decoder says it.
        MediaError::Decoder { source, .. } => {
            matches!(
                source.downcast_ref::<video::Error>(),
                Some(video::Error::UnsupportedConfig(_))
            )
        }
        _ => false,
    }
}

fn set(player: &Mutex<Option<Arc<Player>>>, new: Option<Arc<Player>>) {
    let old = std::mem::replace(
        &mut *player.lock().unwrap_or_else(PoisonError::into_inner),
        new,
    );
    drop(old);
}

/// The two lists that we are told, together.
pub fn volumes(list: &[String], volumes: &[u8]) -> BTreeMap<EndpointId, u8> {
    let both = list.iter().zip(volumes);
    both.filter_map(|(id, volume)| Some((id.parse().ok()?, *volume)))
        .collect()
}

/// What their voice is multiplied by. Half of that does not sound half as loud, so it goes like mpv's volume.
fn gain(volumes: &BTreeMap<EndpointId, u8>, id: EndpointId) -> f32 {
    let volume = volumes.get(&id).map_or(100, |volume| (*volume).min(100));
    (f32::from(volume) / 100.0).powi(3)
}

/// Whether they talk, however loud we want to hear them: `peak` is what is left after the volume.
fn is_voice(level: &AudioPlaybackStats) -> bool {
    level.rms.is_some_and(|level| level > VOICE_LEVEL)
}

/// Says how it goes, each time that changes.
async fn watch(
    node: &Node,
    id: EndpointId,
    player: &Mutex<Option<Arc<Player>>>,
    downloads: &Downloads,
) {
    let mut said = None;
    let mut last_voice = None;
    loop {
        let level = player
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|player| player.stats().audio);
        if level.is_some_and(|level| is_voice(&level)) {
            last_voice = Some(Instant::now());
        }
        let incoming = downloads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .cloned()
            .unwrap_or_default();
        let now = Is::Person {
            id: id.to_string(),
            way: way(node, id),
            talks: last_voice.is_some_and(|at| at.elapsed() < STILL_TALKS),
            camera: incoming.camera,
            paused: incoming.paused,
        };
        if said.as_ref() != Some(&now) {
            say(&now);
            said = Some(now);
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

fn way(node: &Node, id: EndpointId) -> Way {
    let sessions = node.sessions().get();
    let theirs = sessions.iter().filter(|session| session.peer() == id);
    let used = theirs
        .flat_map(|session| session.network_paths())
        .find(|path| path.selected);
    match used.map(|path| path.remote) {
        None => Way::None,
        Some(TransportAddr::Relay(_)) => Way::Relay,
        Some(_) => Way::Direct,
    }
}

/// On this computer only. It finds the others in the `book`.
#[cfg(test)]
pub async fn node_for_test(book: &iroh::address_lookup::MemoryLookup) -> (iroh::Endpoint, Node) {
    let endpoint = iroh::Endpoint::builder(iroh_live::MinimalPreset)
        .address_lookup(book.clone())
        .clear_ip_transports()
        .bind_addr((std::net::Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .bind()
        .await
        .unwrap();
    book.add_endpoint_info(endpoint.addr());
    let config = iroh_live::NodeConfig::default().with_policy(LiveLayout::default().policy());
    let node = Node::new(endpoint.clone(), config);
    (endpoint, node)
}

/// The library alone waits four seconds for somebody else to connect them again.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_connection_is_soon_made_again() {
    use std::sync::Weak;

    use iroh::protocol::Router;
    use iroh_live::Audience;
    use iroh_live::media::{AudioEncoding, AudioSourceSpec, LocalBroadcast, MediaSpec};

    let book = iroh::address_lookup::MemoryLookup::new();
    let mut open = Vec::new();
    for _ in 0..2 {
        let (endpoint, node) = node_for_test(&book).await;
        let path = LiveLayout::default().path(node.id(), CALL).unwrap();
        let (shown, voice) = node
            .publish_with(path, Audience::Granted, |producer| {
                LocalBroadcast::try_from(producer.clone())
            })
            .unwrap();
        let tone = MediaSpec::default()
            .with_audio("test:tone".parse::<AudioSourceSpec>().unwrap())
            .with_audio_encoding(AudioEncoding::voice());
        voice.set_media(tone).await.unwrap();
        let router = node.mount(Router::builder(endpoint)).spawn();
        open.push((node, shown, voice, router));
    }
    let nodes = [&open[0].0, &open[1].0];
    let players = [const { Mutex::new(None) }; 2];
    let calls = async {
        let wanted = channel::channel(Wanted::default()).1;
        let [mut bea, mut ana] = [nodes[1], nodes[0]].map(|other| Viewer {
            id: other.id(),
            pictures: Pictures::default(),
            wanted: wanted.clone(),
            downloads: Downloads::default(),
            codecs: Codecs::default(),
            retry: 0,
            overload: Overload::default(),
            offered: None,
        });
        let nobody = || channel::channel(None).1;
        tokio::join!(
            listen(nodes[0], nobody(), &players[0], &mut bea),
            listen(nodes[1], nobody(), &players[1], &mut ana)
        )
    };
    let playing = || {
        let players = players.each_ref().map(|player| player.lock().unwrap());
        players.map(|player| player.as_ref().map(Arc::downgrade).unwrap_or_default())
    };
    // Both hear the other with a player that is not the one from `before`.
    let hear = async |before: [Weak<Player>; 2]| {
        let hears = |(now, before): (Weak<Player>, &Weak<Player>)| {
            let new = now.upgrade().filter(|_| !now.ptr_eq(before));
            new.and_then(|player| player.stats().audio?.rms) > Some(VOICE_LEVEL)
        };
        while !playing().into_iter().zip(&before).all(hears) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let test = async {
        hear([Weak::new(), Weak::new()]).await;
        let before = playing();
        for session in nodes[0].sessions().get() {
            session
                .connection()
                .close(3_u32.into(), b"protocol violation");
        }
        let start = Instant::now();
        hear(before).await;
        let after = start.elapsed();
        assert!(after < Duration::from_secs(1), "back after {after:?}");
    };
    let test = tokio::time::timeout(Duration::from_secs(10), test);
    tokio::select! {
        _ = calls => {}
        done = test => done.unwrap(),
    }
}
