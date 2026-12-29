//! Which cameras are on, and which pictures we want to see. Hiding our own picture never stops sending it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use iroh::EndpointId;
use iroh_live::media::VideoFrames;
use tokio::sync::{Notify, watch};

use crate::layout::Layout;
use crate::wire::{Is, Join, say};

#[derive(Clone, Default)]
pub struct Seen {
    pub title: String,
    pub filming: String,
    pub hide: String,
    pub me: Option<EndpointId>,
    pub names: BTreeMap<EndpointId, String>,
    pub frames: BTreeMap<EndpointId, VideoFrames>,
    pub preview: bool,
    wanted: bool,
    closed: BTreeSet<EndpointId>,
    /// Goes up each time the person asks to see the others: then what was given up is tried again.
    pub retry: u64,
    pub previewed: Option<Arc<Notify>>,
    pub is_over: bool,
}

impl Seen {
    pub fn shown(&self, id: EndpointId) -> bool {
        self.frames.contains_key(&id) && self.asked_for(id)
    }

    /// The person wants to see it, also when there is no picture now.
    pub fn asked_for(&self, id: EndpointId) -> bool {
        self.wanted
            && if Some(id) == self.me {
                self.preview
            } else {
                !self.closed.contains(&id)
            }
    }

    pub fn filming(&self) -> bool {
        self.me.is_some_and(|id| self.frames.contains_key(&id))
    }

    pub fn has_window(&self) -> bool {
        // If only our hidden camera is on, we still need the sign.
        self.wanted
            && !self.is_over
            && (self.filming() || self.frames.keys().any(|&id| self.shown(id)))
    }

    pub fn all_shown(&self) -> bool {
        self.has_window() && !self.closed.iter().any(|id| self.frames.contains_key(id))
    }
}

#[derive(Clone, Default)]
pub struct Pictures {
    seen: watch::Sender<Seen>,
    layout: Arc<Mutex<Layout>>,
    /// Both the panel and the windows can turn the camera off, including while it is opening.
    pub camera: watch::Sender<Option<crate::own::Request>>,
    /// Changes with each [`crate::wire::Do::Codec`].
    pub codec: watch::Sender<()>,
}

impl Pictures {
    pub fn follow(&self) -> watch::Receiver<Seen> {
        self.seen.subscribe()
    }

    pub fn layout(&self) -> MutexGuard<'_, Layout> {
        self.layout.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn start(&self, join: &Join, me: EndpointId) {
        let layout = Layout::load(join.places.clone());
        let shown = !layout.hidden;
        *self.layout() = layout;
        self.seen.send_modify(|seen| {
            seen.title.clone_from(&join.title);
            seen.filming.clone_from(&join.filming);
            seen.hide.clone_from(&join.hide);
            seen.me = Some(me);
            seen.names.insert(me, join.name.clone());
            seen.preview = shown;
        });
        say(&Is::Preview { shown });
    }

    pub fn preview(&self, shown: bool) {
        let mut layout = self.layout();
        layout.hidden = !shown;
        layout.save();
        drop(layout);
        self.seen.send_modify(|seen| seen.preview = shown);
        say(&Is::Preview { shown });
    }

    /// `None` is the sign.
    pub fn close(&self, id: Option<EndpointId>) {
        let Some(id) = id else {
            return self.want(false);
        };
        let seen = self.seen.borrow();
        let own = seen.me == Some(id);
        if own || !seen.filming() || seen.previewed.is_some() {
            self.camera.send_replace(None);
        }
        drop(seen);
        if !own {
            self.seen.send_modify(|seen| {
                if seen.frames.contains_key(&id) {
                    seen.closed.insert(id);
                    if !seen.has_window() {
                        seen.wanted = false;
                    }
                }
            });
        }
    }

    pub fn all_shown(&self) -> bool {
        self.seen.borrow().all_shown()
    }

    /// Each attempt needs its own acknowledgement: a late paint must not start a later camera.
    pub async fn before_sending(&self, id: EndpointId, frames: VideoFrames) {
        let previewed = Arc::new(Notify::new());
        self.seen.send_modify(|seen| {
            seen.frames.insert(id, frames);
            seen.previewed = Some(previewed.clone());
            seen.wanted = true;
            seen.closed.clear();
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
                if removed && !seen.has_window() {
                    seen.wanted = false;
                }
                removed
            }
        });
    }

    /// Once its camera is back, it waits for a press, or it would fail again by itself.
    pub fn cannot_show(&self, id: EndpointId) {
        self.set(id, None);
        self.seen.send_modify(|seen| {
            seen.closed.insert(id);
        });
    }

    pub fn name(&self, id: EndpointId, name: String) {
        self.seen.send_if_modified(|seen| {
            let old = seen.names.insert(id, name);
            old.as_ref() != seen.names.get(&id)
        });
    }

    pub fn want(&self, wanted: bool) {
        if !wanted {
            self.camera.send_replace(None);
        }
        self.seen.send_modify(|seen| {
            // With no camera on, the next one must not open by itself.
            seen.wanted = wanted && !seen.frames.is_empty();
            seen.closed.clear();
            if wanted {
                seen.retry += 1;
            }
        });
    }

    /// The call has ended.
    pub fn end(&self) {
        self.seen.send_modify(|seen| seen.is_over = true);
    }
}

#[cfg(test)]
mod tests {
    use iroh::SecretKey;
    use iroh_live::media::{VideoFormat, VideoSource, video};

    use super::*;

    #[test]
    fn a_picture_that_cannot_be_shown_leaves_the_closed_one_closed() {
        let format = VideoFormat {
            size: video::Size::new(640, 360),
            rate: video::FrameRate::new(15, 1).unwrap(),
        };
        let frames = VideoSource::push(format).1.frames();
        let [bea, ana, cem] = [(); 3].map(|()| SecretKey::generate().public());
        let pictures = Pictures::default();
        pictures.seen.send_modify(|seen| seen.me = Some(bea));
        for id in [bea, ana, cem] {
            pictures.set(id, Some(frames.clone()));
        }
        pictures.want(true);
        assert!(pictures.all_shown());
        pictures.close(Some(cem));
        pictures.set(ana, None);
        assert!(pictures.seen.borrow().has_window() && !pictures.all_shown());
        {
            let seen = pictures.seen.borrow();
            assert!(!seen.shown(ana) && seen.asked_for(ana));
        }

        // With our own camera on we go on wanting pictures. Or a "no thanks" to the codec would bring its offer back.
        pictures.cannot_show(ana);
        pictures.set(ana, Some(frames));
        assert!(!pictures.seen.borrow().shown(ana));
        pictures.want(true);
        assert!(pictures.seen.borrow().shown(ana));
    }
}
