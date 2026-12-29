//! H.265 needs less data for the same picture, but not every computer can write or read it. Each person says on a small
//! track of the call whether they can read it. Without that, as from an older version, it is H.264.

use std::collections::{BTreeMap, BTreeSet};

use iroh::EndpointId;
use iroh_live::media::video::{decode, encode::Codec};
use iroh_live::node::{Subscription, ValueWriter};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::call::Wanted;

pub const TRACK: &str = "wt-hevc-v1";

/// How the names of H.265 pictures end.
pub const HEVC: &str = "-hevc";

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    requested: bool,
    accepts: bool,
}

pub type Offers = BTreeMap<EndpointId, Offer>;

#[derive(Clone, Default)]
pub struct Codecs {
    peers: watch::Sender<Offers>,
    failed: watch::Sender<bool>,
}

pub fn choose(prefer: bool, peers: &BTreeSet<EndpointId>, offers: &Offers) -> Codec {
    if prefer
        && !peers.is_empty()
        && peers
            .iter()
            .all(|id| offers.get(id).is_some_and(|offer| offer.accepts))
    {
        Codec::H265
    } else {
        Codec::H264
    }
}

async fn decoder_opens() -> bool {
    let Ok(config) = serde_json::from_value(serde_json::json!({
        "codec": "hev1.1.6.L93.B0", "codedWidth": 426, "codedHeight": 240
    })) else {
        return false;
    };
    decode::Sink::open(&config, &decode::Config::new())
        .await
        .is_ok()
}

impl Codecs {
    pub fn follow(&self) -> watch::Receiver<Offers> {
        self.peers.subscribe()
    }

    pub fn decoder_failed(&self) {
        self.failed
            .send_if_modified(|failed| !std::mem::replace(failed, true));
    }

    pub async fn announce(self, writer: ValueWriter<Offer>, mut wanted: watch::Receiver<Wanted>) {
        let mut peers = self.follow();
        let mut failed = self.failed.subscribe();
        let mut supported = None;
        let mut last = None;
        loop {
            let settings = wanted.borrow_and_update().quality;
            let requested = peers
                .borrow_and_update()
                .values()
                .any(|offer| offer.requested);
            if requested && settings.receive && supported.is_none() {
                supported = Some(decoder_opens().await);
            }
            let broken = *failed.borrow_and_update();
            let offer = Offer {
                requested: settings.hevc && settings.height > 0,
                accepts: settings.receive && !broken && supported == Some(true),
            };
            if last != Some(offer) && writer.update(&offer).is_err() {
                return;
            }
            last = Some(offer);
            tokio::select! {
                changed = wanted.changed() => if changed.is_err() { return; },
                _ = peers.changed() => {},
                _ = failed.changed() => {},
            }
        }
    }

    pub fn forget(&self, id: EndpointId) {
        self.peers
            .send_if_modified(|peers| peers.remove(&id).is_some());
    }

    pub async fn read(&self, id: EndpointId, subscription: &Subscription) {
        if let Ok(mut reader) = subscription.value_track::<Offer>(TRACK) {
            while let Ok(Some(message)) = reader.latest().await {
                self.peers.send_if_modified(|peers| {
                    peers.insert(id, message.value) != Some(message.value)
                });
            }
        }
        self.forget(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_codec_for_every_viewer_and_no_assumption_about_old_peers() {
        let first = iroh::SecretKey::generate().public();
        let second = iroh::SecretKey::generate().public();
        let mut peers = BTreeSet::new();
        let mut offers = Offers::new();
        let accepts = Offer {
            requested: false,
            accepts: true,
        };
        assert_eq!(choose(true, &peers, &offers), Codec::H264);
        peers.insert(first);
        assert_eq!(choose(true, &peers, &offers), Codec::H264);
        offers.insert(first, accepts);
        assert_eq!(choose(false, &peers, &offers), Codec::H264);
        assert_eq!(choose(true, &peers, &offers), Codec::H265);
        peers.insert(second);
        assert_eq!(choose(true, &peers, &offers), Codec::H264);
        offers.insert(second, accepts);
        assert_eq!(choose(true, &peers, &offers), Codec::H265);
        offers.insert(first, Offer::default());
        assert_eq!(choose(true, &peers, &offers), Codec::H264);
        assert!(serde_json::from_str::<Offer>(r#"{"accepts":true}"#).is_err());
    }
}
