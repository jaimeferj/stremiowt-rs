//! Which cameras are on, and which pictures we want to see. Hiding our own picture never stops sending it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use iroh::EndpointId;
use iroh_live::media::VideoFrames;
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, sleep_until};

use crate::layout::Layout;
use crate::own::Request;
use crate::wire::{Is, Join, Windows, say};

/// If our picture is not seen for so long, or the sign that our camera is on, nobody can see that we film. Someone
/// else's picture is not received either then.
pub const UNSEEN: Duration = Duration::from_secs(3);

/// One of those who film.
#[derive(Clone)]
pub struct Film {
    /// What the page knows it by. Ours is 0. The page remembers places by it, so it does not change.
    pub slot: u64,
    /// Counted: what was drawn of an old one says nothing about the new one.
    pub turn: u64,
    /// Our camera has none while it is closed because nobody could see its sign.
    pub frames: Option<VideoFrames>,
}

#[derive(Clone, Default)]
pub struct Seen {
    pub me: Option<EndpointId>,
    pub names: BTreeMap<EndpointId, String>,
    films: BTreeMap<EndpointId, Film>,
    turns: u64,
    pub preview: bool,
    wanted: bool,
    closed: BTreeSet<EndpointId>,
    /// Those that the page does not show, for example because it is minimized.
    away: BTreeSet<EndpointId>,
    /// They film, but the connection or its limits have no room for it.
    waiting: BTreeSet<EndpointId>,
    /// Goes up each time the person asks to see the others: then what was given up is tried again.
    pub retry: u64,
    /// The pictures are in windows of our own, not on Stremio's page.
    pub windows: Option<Windows>,
    pub is_over: bool,
}

impl Seen {
    /// Someone else's.
    pub fn shown(&self, id: EndpointId) -> bool {
        self.films.contains_key(&id) && self.asked_for(id)
    }

    /// The person wants to see it, also when there is no picture now.
    pub fn asked_for(&self, id: EndpointId) -> bool {
        self.wanted && !self.closed.contains(&id)
    }

    /// The person wants to see it, and can.
    pub fn receives(&self, id: EndpointId) -> bool {
        self.asked_for(id) && !self.away.contains(&id)
    }

    /// Our own.
    pub fn own(&self) -> Option<&Film> {
        self.films.get(&self.me?)
    }

    /// All that is to be shown, and whether that is only the sign that our camera is on.
    pub fn visible(&self) -> BTreeMap<EndpointId, (Film, bool)> {
        let films = self.films.iter().filter_map(|(&id, film)| {
            let own = self.me == Some(id);
            let is_sign = own && (!self.preview || film.frames.is_none());
            (own || self.shown(id)).then(|| (id, (film.clone(), is_sign)))
        });
        films.collect()
    }

    fn has_something(&self) -> bool {
        self.own().is_some() || self.films.keys().any(|&id| self.shown(id))
    }

    pub fn has_window(&self) -> bool {
        self.windows.is_some() && !self.is_over && self.wanted && self.has_something()
    }

    pub fn all_shown(&self) -> bool {
        self.wanted
            && self.has_something()
            && !self.closed.iter().any(|id| self.films.contains_key(id))
    }

    fn close(&mut self, id: EndpointId) {
        if self.me != Some(id) && self.films.contains_key(&id) {
            self.closed.insert(id);
            self.wanted &= self.has_something();
        }
    }

    fn put(&mut self, id: EndpointId, frames: Option<VideoFrames>) -> u64 {
        let slot = match self.films.get(&id) {
            Some(film) => film.slot,
            None if self.me == Some(id) => 0,
            None => (1..)
                .find(|slot| self.films.values().all(|film| film.slot != *slot))
                .expect("fewer people than numbers"),
        };
        self.away.remove(&id);
        self.turns += 1;
        let turn = self.turns;
        self.films.insert(id, Film { slot, turn, frames });
        turn
    }
}

/// What the page has not answered yet.
#[derive(Default)]
struct Asked {
    last: u64,
    waiting: BTreeMap<u64, oneshot::Sender<u32>>,
}

#[derive(Clone, Default)]
pub struct Pictures {
    seen: watch::Sender<Seen>,
    /// Both the panel and the windows can turn the camera off, including while it is opening.
    pub camera: watch::Sender<Option<Request>>,
    /// Changes with each [`crate::wire::Do::Codec`].
    pub codec: watch::Sender<()>,
    layout: Arc<Mutex<Layout>>,
    asked: Arc<Mutex<Asked>>,
    /// Which turn of our own camera was seen last, and when.
    drawn: watch::Sender<Option<(u64, Instant)>>,
}

impl Pictures {
    pub fn follow(&self) -> watch::Receiver<Seen> {
        self.seen.subscribe()
    }

    fn asked(&self) -> MutexGuard<'_, Asked> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn layout(&self) -> MutexGuard<'_, Layout> {
        self.layout.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn start(&self, join: &Join, me: EndpointId) {
        if let Some(windows) = &join.windows {
            *self.layout() = Layout::load(windows.places.clone());
        }
        self.seen.send_modify(|seen| {
            seen.windows.clone_from(&join.windows);
            seen.me = Some(me);
            seen.names.insert(me, join.name.clone());
            seen.preview = join.preview;
        });
    }

    pub fn preview(&self, shown: bool) {
        self.seen.send_modify(|seen| seen.preview = shown);
        say(&Is::Preview { shown });
    }

    /// The person closed this one on the page, which shows nothing with this number until it hears that it is gone.
    pub fn close(&self, slot: u64) {
        self.seen.send_modify(|seen| {
            let id = seen.films.iter().find(|(_, film)| film.slot == slot);
            if let Some((&id, _)) = id {
                seen.close(id);
            }
        });
        // Also if it was gone already.
        say(&Is::NoPicture { of: slot });
    }

    /// The person closed this window. `None` is the one that has only the sign.
    pub fn close_window(&self, id: Option<EndpointId>) {
        let Some(id) = id else {
            return self.want(false);
        };
        let seen = self.seen.borrow();
        if seen.me == Some(id) || seen.own().is_none_or(|own| !self.was_seen(own)) {
            self.camera.send_replace(None);
        }
        drop(seen);
        self.seen.send_modify(|seen| seen.close(id));
    }

    /// Those that were closed too.
    pub fn want(&self, wanted: bool) {
        if !wanted {
            self.camera.send_replace(None);
        }
        self.seen.send_modify(|seen| {
            // With no camera on, the next one must not open by itself. One that waits for room in the connection has no film.
            let is_on = !seen.films.is_empty() || !seen.waiting.is_empty();
            seen.wanted = wanted && (seen.wanted || is_on);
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

    pub fn all_shown(&self) -> bool {
        self.seen.borrow().all_shown()
    }

    /// Our own camera, or without `frames` only the sign for it. Gives its turn.
    pub fn film(&self, me: EndpointId, frames: Option<VideoFrames>) -> u64 {
        let mut turn = 0;
        self.seen.send_modify(|seen| {
            turn = seen.put(me, frames);
            seen.wanted = true;
        });
        turn
    }

    /// `None` when that camera is off.
    pub fn set(&self, id: EndpointId, frames: Option<VideoFrames>) {
        self.seen.send_if_modified(|seen| {
            if frames.is_some() {
                seen.put(id, frames);
                return true;
            }
            seen.away.remove(&id);
            let removed = seen.films.remove(&id).is_some();
            // Someone else's comes back by itself, for example when their Stremio was minimized for a moment.
            seen.wanted &= seen.me != Some(id) || seen.has_something();
            removed
        });
    }

    /// Whether this camera is on without a picture, for lack of room. Nobody sees a difference.
    pub fn waits(&self, id: EndpointId, waits: bool) {
        self.seen.send_if_modified(|seen| {
            match waits {
                true => seen.waiting.insert(id),
                false => seen.waiting.remove(&id),
            };
            false
        });
    }

    /// Whether the page shows it. The last picture stays there, and asks for more once somebody can see it again.
    pub fn on_page(&self, id: EndpointId, is_shown: bool) {
        self.seen.send_if_modified(|seen| match is_shown {
            true => seen.away.remove(&id),
            false => seen.films.contains_key(&id) && seen.away.insert(id),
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
        // The next picture has it.
        self.seen.send_if_modified(|seen| {
            seen.names.insert(id, name);
            false
        });
    }

    pub fn name_of(&self, id: EndpointId) -> String {
        self.seen
            .borrow()
            .names
            .get(&id)
            .cloned()
            .unwrap_or_default()
    }

    /// Has the page draw it, or without a `jpeg` the sign that our camera is on. Gives how many pixels wide it is shown,
    /// or 0 if it cannot be seen.
    pub async fn draw(&self, of: u64, name: String, jpeg: Option<String>) -> u32 {
        let (answer, answered) = oneshot::channel();
        let id = {
            let mut asked = self.asked();
            asked.last += 1;
            let id = asked.last;
            asked.waiting.insert(id, answer);
            id
        };
        say(&Is::Picture { id, of, name, jpeg });
        answered.await.unwrap_or(0)
    }

    pub fn answer(&self, id: u64, width: u32) {
        if let Some(waiting) = self.asked().waiting.remove(&id) {
            let _ = waiting.send(width);
        }
    }

    #[cfg(test)]
    pub fn is_asked(&self, id: u64) -> bool {
        self.asked().waiting.contains_key(&id)
    }

    /// The person can see it. Only our own matters.
    pub fn is_drawn(&self, film: &Film) {
        if film.slot == 0 {
            self.drawn.send_replace(Some((film.turn, Instant::now())));
        }
    }

    pub fn was_seen(&self, film: &Film) -> bool {
        (self.drawn.borrow()).is_some_and(|(turn, _)| turn == film.turn)
    }

    /// Waits until the person can see our own.
    pub async fn seen(&self, turn: u64) {
        let mut drawn = self.drawn.subscribe();
        let is_seen = |drawn: &Option<(u64, Instant)>| drawn.is_some_and(|(of, _)| of == turn);
        // It cannot end: we have the other side.
        let _ = drawn.wait_for(is_seen).await;
    }

    /// Waits until our picture, which was seen, is not seen any more. A window of our own does not know when it is covered.
    pub async fn unseen(&self) {
        if self.seen.borrow().windows.is_some() {
            return std::future::pending().await;
        }
        let since = || self.drawn.borrow().map_or_else(Instant::now, |(_, at)| at);
        let mut last = since();
        while last.elapsed() < UNSEEN {
            sleep_until(last + UNSEEN).await;
            last = since();
        }
    }
}

#[cfg(test)]
mod tests {
    use iroh::SecretKey;
    use iroh_live::media::{VideoFormat, VideoSource, video};

    use super::*;

    fn frames() -> VideoFrames {
        let format = VideoFormat {
            size: video::Size::new(640, 360),
            rate: video::FrameRate::new(15, 1).unwrap(),
        };
        VideoSource::push(format).1.frames()
    }

    #[test]
    fn a_picture_that_cannot_be_shown_leaves_the_closed_one_closed() {
        let frames = frames();
        let [bea, ana, cem] = [(); 3].map(|()| SecretKey::generate().public());
        let pictures = Pictures::default();
        pictures.seen.send_modify(|seen| seen.me = Some(bea));
        pictures.film(bea, Some(frames.clone()));
        for id in [ana, cem] {
            pictures.set(id, Some(frames.clone()));
        }
        assert!(pictures.all_shown());
        pictures.close(2);
        pictures.set(ana, None);
        let seen = pictures.seen.borrow().clone();
        assert!(seen.visible().keys().eq([&bea]) && !seen.all_shown());
        // It comes back by itself, for example when the connection has room for it again.
        assert!(!seen.shown(ana) && seen.asked_for(ana));

        // With our own camera on we go on wanting pictures. Or a "no thanks" to the codec would bring its offer back.
        pictures.cannot_show(ana);
        pictures.set(ana, Some(frames));
        assert!(!pictures.seen.borrow().shown(ana));
        pictures.want(true);
        assert!(pictures.seen.borrow().shown(ana));
    }

    #[test]
    fn nothing_opens_by_itself() {
        let frames = frames();
        let [bea, ana] = [(); 2].map(|()| SecretKey::generate().public());
        let pictures = Pictures::default();
        pictures.seen.send_modify(|seen| seen.me = Some(bea));
        let count = || pictures.seen.borrow().visible().len();
        pictures.want(true);
        pictures.set(ana, Some(frames.clone()));
        assert_eq!(count(), 0);
        pictures.want(true);
        assert_eq!(count(), 1);
        pictures.set(ana, None);
        assert_eq!(count(), 0);
        // It may only wait for room in the connection.
        pictures.want(true);
        pictures.set(ana, Some(frames.clone()));
        assert_eq!(count(), 1);
        // Closing the last one is not wanting to see any.
        pictures.close(1);
        pictures.set(ana, None);
        pictures.set(ana, Some(frames.clone()));
        assert_eq!(count(), 0);
        // One that has no room yet is on all the same.
        pictures.want(false);
        pictures.set(ana, None);
        pictures.waits(ana, true);
        pictures.want(true);
        assert!(pictures.seen.borrow().asked_for(ana));
        pictures.want(false);
        pictures.waits(ana, false);
        pictures.want(true);
        assert!(!pictures.seen.borrow().asked_for(ana));
        // Our own camera brings the others, but not those that were closed. Without our picture there is still the sign.
        pictures.film(bea, Some(frames));
        let seen = pictures.seen.borrow().clone();
        assert!(seen.visible().keys().eq([&bea]) && seen.visible()[&bea].1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_camera_that_nobody_sees_is_noticed() {
        let pictures = Pictures::default();
        let drawn = |slot, turn| {
            pictures.is_drawn(&Film {
                slot,
                turn,
                frames: None,
            });
        };
        drawn(0, 1);
        drawn(1, 2);
        tokio::select! {
            () = pictures.seen(2) => panic!("that was the one before, and someone else's"),
            () = sleep_until(Instant::now() + UNSEEN / 2) => {}
        }
        drawn(0, 2);
        pictures.seen(2).await;
        let start = Instant::now();
        tokio::join!(pictures.unseen(), async {
            sleep_until(start + UNSEEN / 2).await;
            drawn(0, 2);
            sleep_until(start + UNSEEN).await;
            drawn(1, 3);
        });
        assert_eq!(start.elapsed(), UNSEEN * 3 / 2);
    }
}
