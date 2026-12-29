//! One other person in the call: reaching them, hearing and seeing them, and saying how that goes.

use std::error::Error;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use iroh::{EndpointId, TransportAddr};
use iroh_live::layout::LiveLayout;
use iroh_live::media::{
    AudioMode, Delay, Error as MediaError, Player, PlayerConfig, PlayerStatus, RenditionMode,
    SlotState, SubscriptionExt, video,
};
use iroh_live::{Node, Reach};
use n0_watcher::Watcher;

use crate::memory::{Copying, in_memory};
use crate::pictures::Pictures;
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

/// Louder than this is a voice. What the microphone's noise filter leaves over is well under it.
const VOICE_LEVEL: f32 = 0.015;

/// Someone who breathes in still talks.
const STILL_TALKS: Duration = Duration::from_millis(600);

const FIRST_WAIT: Duration = Duration::from_millis(200);
const LONGEST_WAIT: Duration = Duration::from_secs(2);

/// Until it is dropped, it calls them again whenever the connection is lost.
pub async fn hear(node: Node, id: EndpointId, speaker: Speaker, pictures: Pictures) {
    let _gone = Gone(id, &pictures);
    let player = Mutex::new(None);
    tokio::join!(
        listen(&node, id, speaker, &player, &pictures),
        watch(&node, id, &player, &pictures)
    );
}

struct Gone<'a>(EndpointId, &'a Pictures);

impl Drop for Gone<'_> {
    fn drop(&mut self) {
        self.1.set(self.0, None);
    }
}

async fn listen(
    node: &Node,
    id: EndpointId,
    mut speaker: Speaker,
    player: &Mutex<Option<Arc<Player>>>,
    pictures: &Pictures,
) {
    let mut wait = FIRST_WAIT;
    loop {
        let started = Instant::now();
        let ended = listen_once(node, id, &mut speaker, player, pictures).await;
        set(player, None);
        if let Err(error) = ended {
            tracing::debug!(%error, "not connected");
            // Not at once: over a short interruption, the last picture stays.
            pictures.set(id, None);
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
    id: EndpointId,
    speaker: &mut Speaker,
    shared: &Mutex<Option<Arc<Player>>>,
    pictures: &Pictures,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let path = LiveLayout::default().path(id, CALL)?;
    let subscription = node.subscribe(path, Reach::Direct(id)).await?;
    let theirs = subscription.remote_broadcast();
    let mut catalog = theirs.catalog();
    let mut seen = pictures.follow();
    let mut codec = pictures.codec.subscribe();
    loop {
        let engine = speaker.borrow_and_update().clone();
        let config = PlayerConfig::default()
            .with_latency(DELAY)
            .with_audio(AudioMode::play_or_decode(engine))
            .with_rendition(RenditionMode::Off);
        let player = Arc::new(theirs.play(config)?);
        set(shared, Some(player.clone()));
        let mut status = player.status();
        let mut had_camera = None;
        let mut no_decoder = false;
        let mut copying = None;
        loop {
            let has_camera = (catalog.borrow_and_update().as_ref())
                .map(|catalog| !catalog.video.renditions.is_empty());
            if let Some(has_camera) = has_camera
                && had_camera != Some(has_camera)
            {
                had_camera = Some(has_camera);
                let copies = has_camera.then(|| in_memory(player.video_frames()));
                let (frames, new) = copies.unzip();
                pictures.set(id, frames);
                copying = new;
            }
            // Pictures that nobody looks at are not sent.
            let are_wanted = seen.borrow_and_update().shown(id);
            player.set_rendition(match are_wanted {
                true => RenditionMode::Auto,
                false => RenditionMode::Off,
            });
            tokio::select! {
                () = theirs.closed() => return Ok(()),
                // The loudspeaker appeared.
                Ok(()) = speaker.changed() => break,
                Ok(()) = codec.changed(), if no_decoder => break,
                Ok(()) = catalog.changed() => {}
                Ok(_) = seen.wait_for(|seen| seen.shown(id) != are_wanted) => {}
                // Better no picture than a black one that nobody explains. The voice goes on.
                Ok(_) = status.wait_for(has_no_decoder), if are_wanted && pictures.has(id) => {
                    no_decoder = true;
                    pictures.cannot_show(id);
                    say(&Is::Pictures {
                        shown: pictures.all_shown(),
                        error: Some("no-decoder".into()),
                    });
                }
                _ = failed(&mut copying) => {
                    copying = None;
                    pictures.set(id, None);
                    say(&Is::Pictures {
                        shown: pictures.all_shown(),
                        error: Some("no-copy".into()),
                    });
                }
            }
        }
    }
}

async fn failed(copying: &mut Option<Copying>) -> String {
    match copying {
        Some(copying) => copying.failed().await,
        None => std::future::pending().await,
    }
}

fn has_no_decoder(status: &PlayerStatus) -> bool {
    let SlotState::Failed(error) = &status.video else {
        return false;
    };
    match &**error {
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

/// Says how it goes, each time that changes.
async fn watch(
    node: &Node,
    id: EndpointId,
    player: &Mutex<Option<Arc<Player>>>,
    pictures: &Pictures,
) {
    let mut said = None;
    let mut last_voice = None;
    loop {
        let level = player
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|player| player.stats().audio?.rms);
        if level.is_some_and(|level| level > VOICE_LEVEL) {
            last_voice = Some(Instant::now());
        }
        let now = Is::Person {
            id: id.to_string(),
            way: way(node, id),
            talks: last_voice.is_some_and(|at| at.elapsed() < STILL_TALKS),
            camera: pictures.has(id),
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
