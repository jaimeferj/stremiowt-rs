//! A window for each picture, or just a sign when we hide our own and there are no others.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, Rect, Ui, ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2,
};
use eframe::{CreationContext, Frame, NativeOptions, Renderer};
use iroh::EndpointId;
use iroh_live::media::VideoFrames;
use moq_ext_egui::FrameView;
use moq_ext_egui::egui_wgpu::RenderState;
use n0_future::task::{AbortOnDropHandle, spawn};
use tokio::runtime::Runtime;
use tokio::sync::{Notify, watch};

use crate::controls;
use crate::layout::{BADGE, MIN};
use crate::pictures::{Pictures, Seen};
use crate::wire::{Is, say};

const NAME: &str = "stremiowt-rs-call";
const SETTLE: Duration = Duration::from_millis(300);

/// The event loop must run on the program's first thread.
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

fn viewport(title: &str) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title(title)
        .with_app_id(NAME)
        .with_decorations(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_active(false)
        .with_window_type(egui::X11WindowType::Utility)
}

fn show(pictures: Pictures) -> eframe::Result {
    let title = pictures.follow().borrow().title.clone();
    let options = NativeOptions {
        renderer: Renderer::Wgpu,
        wgpu_options: moq_ext_egui::egui_wgpu_config(),
        viewport: viewport(&title).with_inner_size(BADGE),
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

/// Wayland leaves it up to the compositor whether the film covers our pictures. Xwayland lets us ask to stay on top.
#[cfg(target_os = "linux")]
fn through_x11(builder: &mut eframe::EventLoopBuilder<eframe::UserEvent>) {
    use winit::platform::x11::EventLoopBuilderExtX11;
    if std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty()) {
        builder.with_x11();
    }
}

struct Window {
    pictures: Pictures,
    changes: watch::Receiver<Seen>,
    seen: Arc<Seen>,
    screens: Vec<Rect>,
    graphics: Option<RenderState>,
    // The first one uses the main window. Keeping it visible avoids throttling by the window manager.
    windows: Vec<Picture>,
    _wake: AbortOnDropHandle<()>,
}

impl Window {
    fn new(cc: &CreationContext<'_>, pictures: Pictures) -> Self {
        let mut screens = Vec::new();
        if let Some(window) = cc.winit_window() {
            for monitor in window
                .current_monitor()
                .into_iter()
                .chain(window.available_monitors())
            {
                let scale = monitor.scale_factor();
                let p = monitor.position().to_logical::<f32>(scale);
                let size = monitor.size().to_logical::<f32>(scale);
                screens.push(Rect::from_min_size(
                    pos2(p.x, p.y),
                    vec2(size.width, size.height),
                ));
            }
        }
        let mut changes = pictures.follow();
        changes.mark_changed();
        let (ctx, mut wake) = (cc.egui_ctx.clone(), changes.clone());
        let task = spawn(async move {
            while wake.changed().await.is_ok() {
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        });
        Self {
            pictures,
            changes,
            seen: Arc::default(),
            screens,
            graphics: cc.wgpu_render_state.clone(),
            windows: Vec::new(),
            _wake: AbortOnDropHandle::new(task),
        }
    }

    fn add(&mut self, id: Option<EndpointId>) {
        let slot = if id == self.seen.me || id.is_none() {
            0
        } else {
            (1..)
                .find(|n| !self.windows.iter().any(|picture| picture.slot == *n))
                .unwrap()
        };
        let mut place = self.pictures.layout().place(slot, &self.screens);
        if id.is_none() {
            place = Rect::from_min_size(place.min, BADGE);
        }
        let surface = Surface {
            place,
            resize: None,
            changed: None,
            painted: None,
            video: None,
            frames: None,
        };
        self.windows.push(Picture {
            id,
            slot,
            surface: Arc::new(Mutex::new(surface)),
            wake: None,
        });
    }
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut Frame) {
        if !self.changes.has_changed().unwrap_or(false) {
            return;
        }
        let previous = std::mem::replace(
            &mut self.seen,
            Arc::new(self.changes.borrow_and_update().clone()),
        );
        let seen = self.seen.clone();
        if !seen.has_window() {
            self.windows.clear();
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let old_root = self.windows.first().map(|w| w.id);
        let visible: Vec<_> = seen
            .frames
            .keys()
            .copied()
            .filter(|&id| seen.shown(id))
            .collect();
        self.windows
            .retain(|w| w.id.map_or(visible.is_empty(), |id| visible.contains(&id)));
        for id in visible {
            if !self.windows.iter().any(|w| w.id == Some(id)) {
                self.add(Some(id));
            }
        }
        if self.windows.is_empty() {
            self.add(None);
        }
        if old_root != Some(self.windows[0].id) {
            let first = &self.windows[0];
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(if first.id.is_none() {
                BADGE
            } else {
                MIN
            }));
            position(
                ctx,
                first
                    .surface
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .place,
            );
        }
        for (i, picture) in self.windows.iter_mut().enumerate() {
            let target = if i == 0 {
                ViewportId::ROOT
            } else {
                picture.viewport()
            };
            if let Some(id) = picture.id {
                let mut frames = seen.frames[&id].clone();
                let mut surface = picture
                    .surface
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                // A rapid off/on can leave the same window alive. Never acknowledge its old texture.
                if surface.video.is_none() || (Some(id) == seen.me && seen.previewed.is_some()) {
                    surface.video = Some(FrameView::new(ctx, "camera", self.graphics.as_ref()));
                    surface.painted = None;
                }
                surface.frames = Some(frames.clone());
                let ctx = ctx.clone();
                picture.wake = Some(AbortOnDropHandle::new(spawn(async move {
                    while frames.next().await.is_some() {
                        ctx.request_repaint_of(target);
                    }
                })));
            }
            ctx.request_repaint_of(target);
        }
        if previous.all_shown() != seen.all_shown() {
            say(&Is::Pictures {
                shown: seen.all_shown(),
                error: None,
            });
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        let Some((first, rest)) = self.windows.split_first() else {
            return;
        };
        first.draw(&self.pictures, &self.seen)(ui);
        for picture in rest {
            let rect = picture
                .surface
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .place;
            let builder = viewport(&self.seen.title)
                .with_min_inner_size(MIN)
                .with_position(rect.min)
                .with_inner_size(rect.size());
            let draw = picture.draw(&self.pictures, &self.seen);
            ui.ctx()
                .show_viewport_deferred(picture.viewport(), builder, move |ui, _| draw(ui));
        }
    }
}

struct Picture {
    id: Option<EndpointId>,
    slot: usize,
    surface: Arc<Mutex<Surface>>,
    wake: Option<AbortOnDropHandle<()>>,
}

impl Picture {
    fn viewport(&self) -> ViewportId {
        ViewportId::from_hash_of(("picture", self.slot))
    }

    fn draw(&self, pictures: &Pictures, seen: &Arc<Seen>) -> impl Fn(&mut Ui) + use<> {
        let (pictures, seen) = (pictures.clone(), seen.clone());
        let (surface, id, slot) = (self.surface.clone(), self.id, self.slot);
        move |ui| {
            let mut surface = surface.lock().unwrap_or_else(PoisonError::into_inner);
            let own = id == seen.me;
            let badge = id.is_none();
            let ready = surface.paint(ui, own);
            let name = id
                .and_then(|id| seen.names.get(&id))
                .map_or("", String::as_str);
            controls::label(ui, name, seen.filming().then_some(&seen.filming));
            if let Some(rect) = controls::drag(ui, badge, &mut surface.resize) {
                position(ui.ctx(), rect);
            }
            let close = ui.input(|i| i.viewport().close_requested());
            if close {
                ui.ctx().send_viewport_cmd(ViewportCommand::CancelClose);
            }
            if close || controls::clicked(ui, badge, own.then_some(&seen.hide)) {
                match id {
                    Some(_) if own && !close => pictures.preview(false),
                    Some(id) => pictures.close(id),
                    None => pictures.want(false),
                }
                return;
            }
            if let Some(preview) = &seen.previewed
                && ((!seen.preview && !own) || (own && ready))
            {
                // Wait for the next paint of the same preview or camera-on sign.
                if surface
                    .painted
                    .as_ref()
                    .is_some_and(|p| Arc::ptr_eq(p, preview))
                {
                    preview.notify_one();
                } else {
                    surface.painted = Some(preview.clone());
                    ui.ctx().request_repaint();
                }
            } else {
                surface.painted = None;
            }
            if !badge {
                surface.settle(ui, &pictures, slot);
            }
        }
    }
}

struct Surface {
    video: Option<FrameView>,
    frames: Option<VideoFrames>,
    painted: Option<Arc<Notify>>,
    place: Rect,
    resize: Option<controls::Resize>,
    changed: Option<Instant>,
}

impl Surface {
    fn paint(&mut self, ui: &mut Ui, own: bool) -> bool {
        let whole = ui.max_rect();
        ui.painter().rect_filled(whole, 0., Color32::BLACK);
        let Some(video) = &mut self.video else {
            return false;
        };
        if let Some(frame) = self.frames.as_mut().and_then(VideoFrames::try_next) {
            video.render_frame(&frame);
        }
        let mut image = video.image();
        // Until the first successful upload the renderer supplies a one-pixel placeholder.
        let ready = image.size().is_some_and(|size| size.x > 1.);
        if own {
            image = image.uv(Rect::from_min_max(pos2(1., 0.), pos2(0., 1.)));
        }
        ui.put(whole, image);
        ready
    }

    fn settle(&mut self, ui: &Ui, pictures: &Pictures, slot: usize) {
        let Some(rect) = ui.input(|i| i.viewport().outer_rect) else {
            return;
        };
        if rect.width() < MIN.x - 1. || rect.height() < MIN.y - 1. {
            return;
        }
        if self.place != rect {
            self.place = rect;
            self.changed = Some(Instant::now());
        }
        let Some(changed) = self.changed else {
            return;
        };
        if changed.elapsed() < SETTLE {
            ui.ctx().request_repaint_after(SETTLE);
            return;
        }
        self.changed = None;
        pictures.layout().remember(slot, rect);
    }
}

fn position(ctx: &egui::Context, rect: Rect) {
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(rect.min));
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(rect.size()));
}
