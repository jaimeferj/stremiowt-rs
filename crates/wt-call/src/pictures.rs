//! What there is to see: a picture for each camera that is on, and whether the person wants to see them.

use std::collections::BTreeMap;

use iroh::EndpointId;
use iroh_live::media::VideoFrames;
use tokio::sync::watch;

#[derive(Clone, Default)]
pub struct Seen {
    pub title: String,
    pub me: Option<EndpointId>,
    pub names: BTreeMap<EndpointId, String>,
    pub frames: BTreeMap<EndpointId, VideoFrames>,
    /// Pictures that nobody looks at are not even sent.
    pub are_wanted: bool,
    pub is_over: bool,
}

impl Seen {
    /// Whether the window should be there.
    pub fn has_window(&self) -> bool {
        self.are_wanted && !self.is_over && !self.frames.is_empty()
    }
}

#[derive(Clone, Default)]
pub struct Pictures(watch::Sender<Seen>);

impl Pictures {
    pub fn follow(&self) -> watch::Receiver<Seen> {
        self.0.subscribe()
    }

    pub fn start(&self, title: String, me: EndpointId, name: String) {
        self.0.send_modify(|seen| {
            seen.title = title;
            seen.me = Some(me);
            seen.names.insert(me, name);
        });
    }

    pub fn has(&self, id: EndpointId) -> bool {
        self.0.borrow().frames.contains_key(&id)
    }

    /// `None` when that camera is off.
    pub fn set(&self, id: EndpointId, frames: Option<VideoFrames>) {
        self.0.send_if_modified(|seen| match frames {
            Some(frames) => {
                seen.frames.insert(id, frames);
                true
            }
            None => seen.frames.remove(&id).is_some(),
        });
    }

    pub fn name(&self, id: EndpointId, name: String) {
        self.0.send_if_modified(|seen| {
            let old = seen.names.insert(id, name);
            old.as_ref() != seen.names.get(&id)
        });
    }

    pub fn want(&self, are_wanted: bool) {
        self.0.send_if_modified(|seen| {
            std::mem::replace(&mut seen.are_wanted, are_wanted) != are_wanted
        });
    }

    /// The call has ended.
    pub fn end(&self) {
        self.0.send_modify(|seen| seen.is_over = true);
    }
}
