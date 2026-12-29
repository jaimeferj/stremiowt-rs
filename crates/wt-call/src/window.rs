//! A window for each picture, or just a sign when we hide our own and there are no others. Only for who chose windows: the
//! others have the pictures on Stremio's page.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, PaintCallbackInfo, Rect, Ui, ViewportBuilder, ViewportCommand, ViewportId, pos2,
    vec2,
};
use eframe::{CreationContext, Frame, NativeOptions, Renderer};
use iroh::EndpointId;
use iroh_live::media::VideoFrames;
use moq_ext_egui::FrameView;
use moq_ext_egui::egui_wgpu::{Callback, CallbackResources, CallbackTrait, RenderState, wgpu};
use n0_future::task::{AbortOnDropHandle, spawn};
use tokio::runtime::Runtime;
use tokio::sync::watch;

use crate::controls;
use crate::layout::{self, BADGE, MIN};
use crate::pictures::{Pictures, Seen};
use crate::wire::{Is, say};

const NAME: &str = "stremiowt-rs-call";
const SETTLE: Duration = Duration::from_millis(300);
const RETRY: Duration = Duration::from_millis(30);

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

fn title(seen: &Seen) -> &str {
    seen.windows.as_ref().map_or("", |windows| &windows.title)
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
    let title = title(&pictures.follow().borrow()).to_owned();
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
            place = layout::whole(place, BADGE, &self.screens);
        }
        let surface = Surface {
            is_on_top: false,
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

    /// Which windows the person closed through the system, with Alt+F4 for example. Before the windows change, or it could
    /// be taken for another one. And `ui` may not run at all while our first window is covered.
    fn close(&self, ctx: &egui::Context) {
        let ids: Vec<_> = ctx.input(|i| {
            let windows = self.windows.iter().enumerate();
            let closing = windows.filter(|(n, picture)| {
                let window = i.raw.viewports.get(&picture.target(*n));
                window.is_some_and(|window| window.close_requested())
            });
            closing.map(|(_, picture)| picture.id).collect()
        });
        for id in ids {
            self.pictures.close_window(id);
        }
        // Otherwise the program ends all the windows by itself.
        if ctx.input(|i| i.viewport().close_requested()) && self.changes.borrow().has_window() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
    }
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut Frame) {
        self.close(ctx);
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
        let visible = seen.visible().into_iter();
        let visible: BTreeMap<_, _> = visible
            .filter_map(|(id, (film, is_sign))| Some((id, film.frames.filter(|_| !is_sign)?)))
            .collect();
        // Another camera of our own.
        let turn = |seen: &Seen| seen.own().map(|film| film.turn);
        let is_new = turn(&seen).is_some() && turn(&seen) != turn(&previous);
        self.windows.retain(|w| {
            w.id.map_or(visible.is_empty(), |id| visible.contains_key(&id))
        });
        for &id in visible.keys() {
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
            let target = picture.target(i);
            if let Some(id) = picture.id {
                let mut frames = visible[&id].clone();
                let mut surface = picture
                    .surface
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                // A rapid off/on can leave the same window alive. Never acknowledge its old texture.
                if surface.video.is_none() || (Some(id) == seen.me && is_new) {
                    surface.video = Some(FrameView::new(ctx, "camera", self.graphics.as_ref()));
                    surface.painted = None;
                }
                // Our camera is about to start, and its sign can be on a picture that was moved half off the screen.
                if is_new {
                    let place = layout::whole(surface.place, surface.place.size(), &self.screens);
                    if place != surface.place {
                        ctx.send_viewport_cmd_to(target, ViewportCommand::OuterPosition(place.min));
                    }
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
            let builder = viewport(title(&self.seen))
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

    fn target(&self, index: usize) -> ViewportId {
        if index == 0 {
            ViewportId::ROOT
        } else {
            self.viewport()
        }
    }

    fn draw(&self, pictures: &Pictures, seen: &Arc<Seen>) -> impl Fn(&mut Ui) + use<> {
        let (pictures, seen) = (pictures.clone(), seen.clone());
        let (surface, id, slot) = (self.surface.clone(), self.id, self.slot);
        move |ui| {
            let mut surface = surface.lock().unwrap_or_else(PoisonError::into_inner);
            if !std::mem::replace(&mut surface.is_on_top, true) {
                // The window was made hidden, and GNOME ignores what a hidden one asks for. This arrives once it is shown.
                let on_top = ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop);
                ui.ctx().send_viewport_cmd(on_top);
            }
            let own = id == seen.me;
            let badge = id.is_none();
            let ready = surface.paint(ui, own);
            let name = id
                .and_then(|id| seen.names.get(&id))
                .map_or("", String::as_str);
            let Some(texts) = &seen.windows else { return };
            let mine = seen.own();
            controls::label(ui, name, mine.map(|_| texts.filming.as_str()));
            if let Some(rect) = controls::drag(ui, badge, &mut surface.resize) {
                position(ui.ctx(), rect);
            }
            // The first window's is in `Window::close`.
            let is_first = ui.ctx().viewport_id() == ViewportId::ROOT;
            let close = !is_first && ui.input(|i| i.viewport().close_requested());
            if close || controls::clicked(ui, badge, own.then_some(&texts.hide)) {
                if own && !close {
                    pictures.preview(false);
                } else {
                    pictures.close_window(id);
                }
                return;
            }
            if let Some(film) = mine
                && !pictures.was_seen(film)
                && ((!seen.preview && !own) || (own && ready))
            {
                // This runs also when the window is covered and nothing is drawn. So the drawing itself has to tell us.
                let painted = match &surface.painted {
                    Some((turn, painted)) if *turn == film.turn => painted.clone(),
                    _ => Arc::default(),
                };
                if painted.load(Ordering::Acquire) {
                    pictures.is_drawn(film);
                } else {
                    let whole = ui.max_rect();
                    let tell = Callback::new_paint_callback(whole, Painted(painted.clone()));
                    ui.painter().add(tell);
                    ui.ctx().request_repaint_after(RETRY);
                }
                surface.painted = Some((film.turn, painted));
            } else {
                surface.painted = None;
            }
            if !badge {
                surface.settle(ui, &pictures, slot);
            }
        }
    }
}

/// Draws nothing. It is only called when the rest of the window is drawn.
struct Painted(Arc<AtomicBool>);

impl CallbackTrait for Painted {
    fn paint(
        &self,
        _: PaintCallbackInfo,
        _: &mut wgpu::RenderPass<'static>,
        _: &CallbackResources,
    ) {
        self.0.store(true, Ordering::Release);
    }
}

struct Surface {
    video: Option<FrameView>,
    frames: Option<VideoFrames>,
    /// The turn of our own camera that waits to be seen, and whether it has been drawn.
    painted: Option<(u64, Arc<AtomicBool>)>,
    is_on_top: bool,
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
    // The size first: GNOME keeps windows on the screen, so a larger one does not reach the place near the edge.
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(rect.size()));
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(rect.min));
}
