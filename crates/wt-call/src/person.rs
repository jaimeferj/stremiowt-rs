//! One other person in the call: reaching them, hearing them, and saying how that goes.

use std::error::Error;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use iroh::{EndpointId, TransportAddr};
use iroh_live::layout::LiveLayout;
use iroh_live::media::{AudioMode, Delay, Player, PlayerConfig, SubscriptionExt};
use iroh_live::{Node, Reach};
use n0_watcher::Watcher;

use crate::sound::Speaker;
use crate::wire::{Is, Way, say};

/// What everybody's voice is called under their own name.
pub const VOICE: &str = "call";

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
pub async fn hear(node: Node, id: EndpointId, speaker: Speaker) {
    let player = Mutex::new(None);
    tokio::join!(
        listen(&node, id, speaker, &player),
        watch(&node, id, &player)
    );
}

async fn listen(node: &Node, id: EndpointId, mut speaker: Speaker, player: &Mutex<Option<Player>>) {
    let mut wait = FIRST_WAIT;
    loop {
        let started = Instant::now();
        let ended = listen_once(node, id, &mut speaker, player).await;
        set(player, None);
        if let Err(error) = ended {
            tracing::debug!(%error, "not connected");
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
    player: &Mutex<Option<Player>>,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let path = LiveLayout::default().path(id, VOICE)?;
    let subscription = node.subscribe(path, Reach::Direct(id)).await?;
    let voice = subscription.remote_broadcast();
    loop {
        let engine = speaker.borrow_and_update().clone();
        let config = PlayerConfig::default()
            .with_latency(DELAY)
            .with_audio(AudioMode::play_or_decode(engine));
        set(player, Some(voice.play(config)?));
        tokio::select! {
            () = voice.closed() => return Ok(()),
            // The loudspeaker appeared.
            Ok(()) = speaker.changed() => {}
        }
    }
}

fn set(player: &Mutex<Option<Player>>, new: Option<Player>) {
    let old = std::mem::replace(
        &mut *player.lock().unwrap_or_else(PoisonError::into_inner),
        new,
    );
    drop(old);
}

/// Says how it goes, each time that changes.
async fn watch(node: &Node, id: EndpointId, player: &Mutex<Option<Player>>) {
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
