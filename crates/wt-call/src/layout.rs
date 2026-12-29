//! Camera positions in screen points. Slot zero is our own. No names or call identifiers on disk.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use eframe::egui::{Pos2, Rect, ResizeDirection, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

pub const ASPECT: f32 = 16.0 / 9.0;
pub const MIN: Vec2 = Vec2::new(144.0, 81.0);
pub const BADGE: Vec2 = Vec2::new(192.0, 32.0);

#[derive(Default, Deserialize, Serialize)]
pub struct Layout {
    #[serde(skip)]
    file: Option<PathBuf>,
    pub hidden: bool,
    // Left, top and width. Height follows from width.
    places: BTreeMap<usize, [f32; 3]>,
}

impl Layout {
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut layout = file
            .as_ref()
            .and_then(|path| fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .unwrap_or_default();
        layout.file = file;
        layout
    }

    pub fn save(&self) {
        if let Some(path) = &self.file
            && let Ok(json) = serde_json::to_vec(self)
        {
            let temp = path.with_extension("tmp");
            if let Err(error) = fs::write(&temp, json).and_then(|()| fs::rename(&temp, path)) {
                tracing::warn!(%error, "could not remember camera positions");
            }
        }
    }

    pub fn remember(&mut self, slot: usize, rect: Rect) {
        let place = [rect.left(), rect.top(), rect.width()];
        if self.places.insert(slot, place) != Some(place) {
            self.save();
        }
    }

    pub fn place(&self, slot: usize, screens: &[Rect]) -> Rect {
        if let Some(&[x, y, width]) = self.places.get(&slot) {
            let rect = Rect::from_min_size(pos2(x, y), vec2(width, width / ASPECT));
            if width >= MIN.x - 1.0
                && screens.iter().any(|screen| {
                    screen.contains(rect.center())
                        && width <= screen.width()
                        && rect.height() <= screen.height()
                })
            {
                // It can carry the sign that our camera is on.
                return whole(rect, rect.size(), screens);
            }
        }
        let screen = screens
            .first()
            .copied()
            .unwrap_or(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.)));
        let width = 320_f32.min((screen.width() - 64.) / 1.6).max(MIN.x);
        let size = vec2(width, width / ASPECT);
        let step = size + Vec2::splat(12.);
        let corner = screen.max - vec2(24., 60.);
        if slot == 0 {
            let own = vec2(192., 108.).min(size).max(MIN);
            let start = corner - own - vec2(step.x, 0.);
            return Rect::from_min_size(start.max(screen.min), own);
        }
        let rows = ((screen.height() - 60.) / step.y).max(1.) as usize;
        let columns = ((screen.width() - 24.) / step.x).max(1.) as usize;
        // Reserve the bottom of the second column for our own picture.
        let index = if slot <= rows { slot - 1 } else { slot };
        let offset = vec2((index / rows % columns) as f32, (index % rows) as f32) * step;
        Rect::from_min_size((corner - size - offset).max(screen.min), size)
    }
}

/// A window of that size at the same place, but whole on the screen that shows most of `place`, or on the first one.
pub fn whole(place: Rect, size: Vec2, screens: &[Rect]) -> Rect {
    let shows = |screen: &Rect| screen.intersect(place).area();
    let start = screens
        .iter()
        .rev()
        .max_by(|a, b| shows(a).total_cmp(&shows(b)))
        .map_or(place.min, |screen| {
            place.min.min(screen.max - size).max(screen.min)
        });
    Rect::from_min_size(start, size)
}

/// Keep the opposite corner still, even when the pointer leaves the window.
pub fn resized(start: Rect, corner: ResizeDirection, delta: Vec2) -> Rect {
    use ResizeDirection::*;
    let west = matches!(corner, NorthWest | SouthWest);
    let north = matches!(corner, NorthWest | NorthEast);
    let dx = if west { -delta.x } else { delta.x };
    let dy = if north { -delta.y } else { delta.y };
    let width = (start.width()
        + if dx.abs() >= dy.abs() {
            dx
        } else {
            dy * ASPECT
        })
    .max(MIN.x);
    let size = vec2(width, width / ASPECT);
    let x = if west {
        start.right() - size.x
    } else {
        start.left()
    };
    let y = if north {
        start.bottom() - size.y
    } else {
        start.top()
    };
    Rect::from_min_size(pos2(x, y), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_pictures_and_a_monitor_that_is_gone() {
        let first = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        let other = first.translate(vec2(-1280., 0.));
        let mut layout = Layout::default();
        for i in 0..=4 {
            let rect = layout.place(i, &[first]);
            assert!(first.contains_rect(rect));
            for j in 0..i {
                assert!(!rect.intersects(layout.place(j, &[first])));
            }
        }
        let moved = Rect::from_min_size(pos2(-700., 20.), vec2(400., 225.));
        layout.remember(1, moved);
        assert_eq!(layout.place(1, &[first, other]), moved);
        assert_eq!(layout.place(1, &[first]).size(), vec2(320., 180.));
        let sticks_out = Rect::from_min_size(pos2(-300., -20.), vec2(640., 360.));
        assert_eq!(whole(sticks_out, BADGE, &[first]).min, Pos2::ZERO);
        layout.remember(2, sticks_out);
        let back = Rect::from_min_size(Pos2::ZERO, sticks_out.size());
        assert_eq!(layout.place(2, &[first]), back);
        // Its centre is on no screen.
        let far = sticks_out.translate(vec2(-200., 0.));
        assert_eq!(
            whole(far, far.size(), &[first, other.translate(vec2(0., 720.))]),
            back
        );
        assert_eq!(
            resized(
                Rect::from_min_size(pos2(-620., 65.), vec2(320., 180.)),
                ResizeDirection::NorthWest,
                vec2(-80., -40.)
            ),
            moved
        );
    }
}
