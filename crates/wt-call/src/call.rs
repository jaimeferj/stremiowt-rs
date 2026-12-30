//! The call itself. It follows what the program says: who is in it, where the relay is, and whether the microphone and
//! the camera are on.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use iroh::protocol::Router;
use iroh::{EndpointId, SecretKey};
use iroh_live::layout::LiveLayout;
use iroh_live::media::LocalBroadcast;
use iroh_live::node::policy::Policy;
use iroh_live::{Audience, Node, NodeConfig};
use n0_future::task::AbortOnDropHandle;
use n0_watcher::Watchable;
use tokio::sync::{Notify, watch};

use crate::camera::Camera;
use crate::codec::{self, Codecs};
use crate::person::{self, CALL};
use crate::pictures::Pictures;
use crate::sound::{self, Microphone};
use crate::way::Way;
use crate::wire::{self, Do, Is, Join, Quality, Relay, say};
use crate::{microphones, own, show, stats};

/// How long saying goodbye may take.
const GOODBYE: Duration = Duration::from_secs(1);

/// The latest of everything we were told.
#[derive(Clone, Default)]
pub(crate) struct Wanted {
    /// Counted: the same one again means that it is there now, and iroh should look at once.
    relay: Option<(u64, Relay)>,
    pub people: BTreeSet<EndpointId>,
    /// How loud we hear them, up to 100. Whoever is not in here is as loud as they come.
    pub volumes: BTreeMap<EndpointId, u8>,
    pub quality: Quality,
    /// Counted too: after an error, being told again means trying again.
    mic: Option<own::Request>,
}

pub async fn run(pictures: Pictures) -> Result<(), Box<dyn Error + Send + Sync>> {
    let mut lines = wire::lines();
    let Some(first) = wire::next(&mut lines).await else {
        return Ok(());
    };
    let Do::Join(join) = first else {
        return Err("nobody said which call this is".into());
    };
    #[cfg(target_os = "linux")]
    if let Some(codec) = &join.codec {
        openh264_sys2::use_file(codec.clone());
    }
    // A new name for each call: nobody can tell that two calls had the same person in them.
    let key = SecretKey::generate();
    let me = key.public();
    let join = *join;
    pictures.start(&join, me);
    let on_page = join.windows.is_none();
    let _shown = on_page.then(|| {
        let shown = tokio::spawn(show::follow(pictures.clone()));
        AbortOnDropHandle::new(shown)
    });
    say(&Is::Ready {
        id: me.to_string(),
        quality: true,
        volumes: true,
        numbers: true,
    });
    let wanted = Wanted {
        quality: join.quality,
        relay: join.relay.clone().map(|relay| (0, relay)),
        ..Wanted::default()
    };
    let (orders, wanted) = watch::channel(wanted);
    let asked = Arc::new(Notify::new());
    let following = follow(join, key, wanted, pictures.clone(), asked.clone());
    let mut call = AbortOnDropHandle::new(tokio::spawn(following));
    let mut told = 0;
    loop {
        let what = tokio::select! {
            what = wire::next(&mut lines) => what,
            ended = &mut call => return ended?,
        };
        match what {
            None => break,
            Some(Do::Join(_) | Do::Leave) => {}
            Some(Do::Relay(relay)) => {
                told += 1;
                orders.send_modify(|wanted| wanted.relay = Some((told, relay)));
            }
            Some(Do::Mic { on }) => {
                told += 1;
                orders.send_modify(|wanted| wanted.mic = on.then_some((told, None)));
            }
            Some(Do::Use {
                what: wire::Kind::Mic,
                id,
            }) => {
                told += 1;
                orders.send_modify(|wanted| wanted.mic = Some((told, Some(id))));
            }
            Some(Do::Camera { on }) => {
                told += 1;
                pictures.camera.send_replace(on.then_some((told, None)));
            }
            Some(Do::Preview { shown }) => pictures.preview(shown),
            Some(Do::Pictures) => pictures.want(true),
            Some(Do::Close { of }) => pictures.close(of),
            Some(Do::Drawn { id, width }) => pictures.answer(id, width),
            Some(Do::Quality(quality)) => {
                if quality.height == 0 {
                    pictures.camera.send_replace(None);
                }
                orders.send_modify(|wanted| wanted.quality = quality);
            }
            Some(Do::Codec) => pictures.codec.send_replace(()),
            Some(Do::Numbers) => asked.notify_one(),
            Some(Do::People {
                list,
                names,
                volumes,
            }) => {
                let mut people = BTreeSet::new();
                for (i, id) in list.iter().enumerate() {
                    if let Ok(id) = id.parse()
                        && id != me
                    {
                        pictures.name(id, names.get(i).cloned().unwrap_or_default());
                        people.insert(id);
                    }
                }
                orders.send_modify(|wanted| {
                    wanted.people = people;
                    wanted.volumes = person::volumes(&list, &volumes);
                });
            }
        }
    }
    pictures.camera.send_replace(None);
    drop(orders);
    let _ = tokio::time::timeout(GOODBYE, call).await;
    Ok(())
}

/// Until the other end of `wanted` is gone.
async fn follow(
    join: Join,
    key: SecretKey,
    mut wanted: watch::Receiver<Wanted>,
    pictures: Pictures,
    asked: Arc<Notify>,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let mut leaving = wanted.clone();
    let way = Way::open(&join, key).await?;
    // Whoever is not in the call can neither connect nor hear.
    let known = Watchable::new(BTreeSet::<EndpointId>::new());
    let layout = LiveLayout::default();
    let policy = layout.policy().filter({
        let known = known.clone();
        move |request| known.get().contains(request.peer())
    });
    let node = Node::new(
        way.endpoint.clone(),
        NodeConfig::default().with_policy(policy),
    );
    let router = node.mount(Router::builder(way.endpoint.clone())).spawn();
    let (_publication, (ours, writer)) = node.publish_with(
        layout.path(node.id(), CALL)?,
        Audience::Peers(known.clone()),
        |producer| {
            let broadcast = LocalBroadcast::try_from(producer.clone())?;
            let writer = broadcast.value_track(codec::TRACK).ok();
            Ok::<_, iroh_live::media::Error>((broadcast, writer))
        },
    )?;
    let codecs = Codecs::default();
    let _offers = writer.map(|writer| {
        AbortOnDropHandle::new(tokio::spawn(
            codecs.clone().announce(writer, wanted.clone()),
        ))
    });
    let (speaker, heard_on) = watch::channel(None);
    let _speaker = AbortOnDropHandle::new(tokio::spawn(sound::open_speaker(speaker)));
    let (devices, list) = watch::channel(None);
    let _devices = join
        .sound
        .is_none()
        .then(|| AbortOnDropHandle::new(tokio::spawn(microphones::follow(devices))));
    let microphone = Microphone::new(ours.clone(), heard_on.clone(), join.sound.as_deref(), list)?;
    let (mic, mic_wanted) = watch::channel(None);
    let _microphone = AbortOnDropHandle::new(tokio::spawn(own::follow(microphone, mic_wanted)));
    let camera = Camera::new(
        node.clone(),
        ours.clone(),
        pictures.clone(),
        &join,
        wanted.clone(),
        codecs.follow(),
    )?;
    let cam_wanted = pictures.camera.subscribe();
    let _camera = AbortOnDropHandle::new(tokio::spawn(own::follow(camera, cam_wanted)));
    let mut relay = None;
    let mut people = BTreeMap::new();
    let downloads = person::Downloads::default();
    let _numbers = AbortOnDropHandle::new(tokio::spawn(stats::follow(
        node.clone(),
        ours.clone(),
        wanted.clone(),
        downloads.clone(),
        asked,
    )));
    let mut here = tokio::select! {
        () = way.learn_address() => true,
        () = async { while leaving.changed().await.is_ok() {} } => false,
    };
    while here {
        let now = wanted.borrow_and_update().clone();
        if let Some((count, new)) = now.relay.filter(|(count, _)| relay != Some(*count)) {
            way.set_relay(&new).await?;
            relay = Some(count);
        }
        let _ = known.set(now.people.clone());
        let left: Vec<EndpointId> = people
            .keys()
            .filter(|id| !now.people.contains(*id))
            .copied()
            .collect();
        for id in left {
            people.remove(&id);
            // Asks again whether they may be connected, and now they may not.
            node.reauthorize(id);
        }
        for id in now.people {
            people.entry(id).or_insert_with(|| {
                let task = person::hear(
                    node.clone(),
                    id,
                    heard_on.clone(),
                    pictures.clone(),
                    wanted.clone(),
                    downloads.clone(),
                    codecs.clone(),
                );
                AbortOnDropHandle::new(tokio::spawn(task))
            });
        }
        mic.send_if_modified(|on| std::mem::replace(on, now.mic.clone()) != now.mic);
        here = wanted.changed().await.is_ok();
    }
    ours.clear_audio();
    ours.clear_video();
    people.clear();
    router.shutdown().await?;
    Ok(())
}
