//! What there is to see: a picture for each camera that is on, and whether the person wants to see them.

use std::collections::BTreeMap;
use std::sync::Arc;

use iroh::EndpointId;
use iroh_live::media::VideoFrames;
use tokio::sync::{Notify, watch};

#[derive(Clone, Default)]
pub struct Seen {
    pub title: String,
    pub me: Option<EndpointId>,
    pub names: BTreeMap<EndpointId, String>,
    pub frames: BTreeMap<EndpointId, VideoFrames>,
    /// Pictures that nobody looks at are not even sent.
    pub are_wanted: bool,
    pub retry: u64,
    pub is_over: bool,
    pub previewed: Option<Arc<Notify>>,
}

impl Seen {
    /// Whether the window should be there.
    pub fn has_window(&self) -> bool {
        self.are_wanted && !self.is_over && !self.frames.is_empty()
    }
}

#[derive(Clone, Default)]
pub struct Pictures {
    seen: watch::Sender<Seen>,
    /// Both the panel and the window can turn the camera off, including while it is opening.
    pub camera: watch::Sender<Option<crate::own::Request>>,
}

impl Pictures {
    pub fn follow(&self) -> watch::Receiver<Seen> {
        self.seen.subscribe()
    }

    pub fn start(&self, title: String, me: EndpointId, name: String) {
        self.seen.send_modify(|seen| {
            seen.title = title;
            seen.me = Some(me);
            seen.names.insert(me, name);
        });
    }

    pub fn has_window(&self) -> bool {
        self.seen.borrow().has_window()
    }

    /// Each attempt needs its own acknowledgement: a late paint must not start a later camera.
    pub async fn preview(&self, id: EndpointId, frames: VideoFrames) {
        let previewed = Arc::new(Notify::new());
        self.seen.send_modify(|seen| {
            seen.frames.insert(id, frames);
            seen.previewed = Some(previewed.clone());
            seen.are_wanted = true;
        });
        previewed.notified().await;
        self.seen.send_modify(|seen| seen.previewed = None);
    }

    /// `None` when that camera is off.
    pub fn set(&self, id: EndpointId, frames: Option<VideoFrames>) {
        self.seen.send_if_modified(|seen| match frames {
            Some(frames) => {
                seen.frames.insert(id, frames);
                true
            }
            None => {
                if seen.me == Some(id) {
                    seen.previewed = None;
                }
                let removed = seen.frames.remove(&id).is_some();
                if removed && seen.frames.is_empty() {
                    seen.are_wanted = false;
                }
                removed
            }
        });
    }

    pub fn name(&self, id: EndpointId, name: String) {
        self.seen.send_if_modified(|seen| {
            let old = seen.names.insert(id, name);
            old.as_ref() != seen.names.get(&id)
        });
    }

    pub fn want(&self, are_wanted: bool) {
        if !are_wanted {
            self.camera.send_replace(None);
        }
        self.seen.send_if_modified(|seen| {
            if are_wanted {
                seen.retry += 1;
            }
            std::mem::replace(&mut seen.are_wanted, are_wanted) != are_wanted || are_wanted
        });
    }

    /// The call has ended.
    pub fn end(&self) {
        self.seen.send_modify(|seen| seen.is_over = true);
    }
}
