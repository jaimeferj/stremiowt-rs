//! The window with everybody's picture. It is there while a camera is on and the person wants to see it.

use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Vec2, ViewportBuilder, ViewportCommand,
};
use eframe::{CreationContext, Frame, NativeOptions, Renderer};
use iroh::EndpointId;
use moq_ext_egui::VideoView;
use moq_ext_egui::egui_wgpu::RenderState;
use n0_future::task::{AbortOnDropHandle, spawn};
use tokio::runtime::Runtime;
use tokio::sync::{Notify, watch};

use crate::pictures::{Pictures, Seen};
use crate::wire::{Is, say};

const NAME: &str = "stremiowt-rs-call";

/// Small: the film is what they are here for.
const SIZE: Vec2 = Vec2::new(480.0, 270.0);

const ASPECT: f32 = 16.0 / 9.0;

/// Opens it whenever there is something to see, until the call is over. It has to run on the program's first thread:
/// some systems allow windows nowhere else.
pub fn follow(runtime: &Runtime, pictures: &Pictures) {
    let _inside = runtime.enter();
    let mut seen = pictures.follow();
    loop {
        let has_something = seen.wait_for(|seen| seen.is_over || seen.has_window());
        match runtime.block_on(has_something) {
            Ok(seen) if !seen.is_over => {}
            _ => return,
        }
        let error = show(pictures.clone()).err();
        if error.is_some() {
            pictures.want(false);
        }
        say(&Is::Pictures {
            shown: false,
            error: error.map(|error| error.to_string()),
        });
    }
}

/// Until it closes.
fn show(pictures: Pictures) -> eframe::Result {
    let title = pictures.follow().borrow().title.clone();
    let options = NativeOptions {
        renderer: Renderer::Wgpu,
        wgpu_options: moq_ext_egui::egui_wgpu_config(),
        viewport: ViewportBuilder::default()
            .with_title(title)
            .with_app_id(NAME)
            .with_inner_size(SIZE)
            .with_always_on_top(),
        #[cfg(target_os = "linux")]
        event_loop_builder: Some(Box::new(through_x11)),
        ..NativeOptions::default()
    };
    eframe::run_native(
        NAME,
        options,
        Box::new(move |cc| Ok(Box::new(Window::new(cc, pictures)))),
    )
}

/// A program can't put its window above the others on Wayland, and behind the film this one is of no use. The X server
/// that Wayland desktops bring along still allows it.
#[cfg(target_os = "linux")]
fn through_x11(builder: &mut eframe::EventLoopBuilder<eframe::UserEvent>) {
    use winit::platform::x11::EventLoopBuilderExtX11;
    if std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty()) {
        builder.with_x11();
    }
}

struct Window {
    pictures: Pictures,
    shown: bool,
    closing: bool,
    preview: Option<Arc<Notify>>,
    painted: Option<Arc<Notify>>,
    seen: watch::Receiver<Seen>,
    views: BTreeMap<EndpointId, VideoView>,
    graphics: Option<RenderState>,
    _wake: AbortOnDropHandle<()>,
}

impl Window {
    fn new(cc: &CreationContext<'_>, pictures: Pictures) -> Self {
        let mut seen = pictures.follow();
        // So that the window looks at them at once.
        seen.mark_changed();
        let (ctx, mut changes) = (cc.egui_ctx.clone(), seen.clone());
        let wake = spawn(async move {
            while changes.changed().await.is_ok() {
                ctx.request_repaint();
            }
        });
        Self {
            pictures,
            shown: false,
            closing: false,
            preview: None,
            painted: None,
            seen,
            views: BTreeMap::new(),
            graphics: cc.wgpu_render_state.clone(),
            _wake: AbortOnDropHandle::new(wake),
        }
    }
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut Frame) {
        if self.closing {
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            self.pictures.want(false);
            return;
        }
        if !self.seen.has_changed().unwrap_or(false) {
            return;
        }
        let seen = self.seen.borrow_and_update();
        if !seen.has_window() {
            self.closing = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        self.preview = seen.previewed.clone();
        if self.preview.is_some()
            && let Some(me) = seen.me
        {
            // set_frames keeps the previous picture until another arrives.
            self.views.remove(&me);
        }
        self.views.retain(|id, _| seen.frames.contains_key(id));
        for (id, frames) in &seen.frames {
            match self.views.get_mut(id) {
                Some(view) => view.set_frames(frames.clone()),
                None => {
                    let frames = frames.clone();
                    let view = VideoView::new(ctx, &id.to_string(), frames, self.graphics.as_ref());
                    self.views.insert(*id, view);
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut Frame) {
        if self.closing || ui.input(|i| i.viewport().close_requested()) {
            return;
        }
        if !self.shown {
            say(&Is::Pictures {
                shown: true,
                error: None,
            });
            self.shown = true;
        }
        // The previous paint has reached the window, not just the graphics queue.
        if let Some(painted) = self.painted.take() {
            painted.notify_one();
        }
        let whole = ui.max_rect();
        ui.painter().rect_filled(whole, 0.0, Color32::BLACK);
        let seen = self.seen.borrow();
        for (place, (id, view)) in places(self.views.len(), whole).zip(&mut self.views) {
            let mut picture = view.render();
            if seen.me == Some(*id) {
                // As in a mirror, which is how people know themselves.
                picture = picture.uv(Rect::from_min_max(Pos2::new(1.0, 0.0), Pos2::new(0.0, 1.0)));
            }
            // The one-pixel placeholder does not count as a preview, even if a frame arrived.
            let ready = picture.size().is_some_and(|size| size.x > 1.0);
            ui.put(place, picture);
            if seen.me == Some(*id) && ready {
                self.painted = self.preview.take();
                if self.painted.is_some() {
                    ui.ctx().request_repaint();
                }
            }
            if let Some(name) = seen.names.get(id) {
                write_on(ui, place, name);
            }
        }
    }
}

/// A name in the corner of its picture.
fn write_on(ui: &egui::Ui, place: Rect, name: &str) {
    let painter = ui.painter().with_clip_rect(place);
    let text = painter.layout_no_wrap(name.to_owned(), FontId::proportional(13.0), Color32::WHITE);
    let room = Vec2::new(6.0, 3.0);
    let label = Align2::LEFT_BOTTOM.anchor_size(place.left_bottom(), text.size() + 2.0 * room);
    painter.rect_filled(label, 0.0, Color32::from_black_alpha(140));
    painter.galley(label.min + room, text, Color32::WHITE);
}

/// Where each of `count` pictures goes, so that they are as large as they can be.
fn places(count: usize, whole: Rect) -> impl Iterator<Item = Rect> {
    let size = |columns: usize| {
        let rows = count.div_ceil(columns);
        let width = (whole.width() / columns as f32).min(whole.height() / rows as f32 * ASPECT);
        Vec2::new(width, width / ASPECT)
    };
    let columns = (1..=count.max(1))
        .max_by(|a, b| size(*a).x.total_cmp(&size(*b).x))
        .unwrap_or(1);
    let size = size(columns);
    let rows = count.div_ceil(columns);
    (0..count).map(move |index| {
        let (row, column) = (index / columns, index % columns);
        let in_row = columns.min(count - row * columns);
        let from_middle = Vec2::new(
            column as f32 - in_row as f32 / 2.0,
            row as f32 - rows as f32 / 2.0,
        );
        Rect::from_min_size(whole.center() + from_middle * size, size)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybody_fits_in_the_window() {
        for whole in [SIZE, Vec2::new(200.0, 900.0), Vec2::new(1600.0, 300.0)] {
            let whole = Rect::from_min_size(Pos2::ZERO, whole);
            for count in 0..=8 {
                let places: Vec<Rect> = places(count, whole).collect();
                assert_eq!(places.len(), count);
                for (index, place) in places.iter().enumerate() {
                    assert!(whole.expand(0.01).contains_rect(*place), "{count}: {place}");
                    let others = &places[index + 1..];
                    assert!(
                        others
                            .iter()
                            .all(|other| !place.shrink(0.01).intersects(*other))
                    );
                }
            }
        }
        // Alone, all of it. Two, next to each other.
        let whole = Rect::from_min_size(Pos2::ZERO, SIZE);
        assert!(places(1, whole).all(|place| (place.width() - SIZE.x).abs() < 0.01));
        assert!(places(2, whole).all(|place| (place.width() - SIZE.x / 2.0).abs() < 0.01));
    }
}
