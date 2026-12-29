//! Controls drawn on top of each picture.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, ResizeDirection, Sense, Stroke, Ui,
    ViewportCommand, vec2,
};

/// The name and the camera-on sign stay visible even when the pointer leaves the picture.
pub fn label(ui: &Ui, name: &str, filming: Option<&str>) {
    let whole = ui.max_rect();
    let painter = ui.painter();
    let white = Color32::WHITE;
    if !name.is_empty() {
        let text = painter.layout_no_wrap(name.to_owned(), FontId::proportional(13.), white);
        let room = vec2(6., 3.);
        let area = Align2::LEFT_BOTTOM.anchor_size(whole.left_bottom(), text.size() + 2. * room);
        painter.rect_filled(area, 0., Color32::from_black_alpha(160));
        painter.galley(area.min + room, text, white);
    }
    if let Some(sign) = filming {
        let text = painter.layout_no_wrap(sign.to_owned(), FontId::proportional(12.), white);
        let width = (text.size().x + 28.).min(whole.width() - 48.);
        let area = Rect::from_min_size(whole.min + vec2(4., 4.), vec2(width, 24.));
        painter.rect_filled(area, 4., Color32::from_black_alpha(200));
        painter.circle_filled(
            area.min + vec2(11., 12.),
            4.,
            Color32::from_rgb(255, 85, 80),
        );
        painter.with_clip_rect(area).galley(
            area.min + vec2(20., (24. - text.size().y) / 2.),
            text,
            white,
        );
    }
}

/// The eye hides our picture. Only the other windows have a cross.
pub fn clicked(ui: &Ui, badge: bool, hide: Option<&str>) -> bool {
    if !badge && !ui.rect_contains_pointer(ui.max_rect()) {
        return false;
    }
    let centre = ui.max_rect().right_top()
        + if badge {
            vec2(-16., 16.)
        } else {
            vec2(-26., 19.)
        };
    let area = Rect::from_center_size(centre, vec2(26., 26.));
    let button = ui
        .interact(area, ui.scope_id().with("close"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let bg = match (button.hovered(), hide.is_some()) {
        (true, true) => Color32::from_gray(68),
        (true, false) => Color32::from_rgb(152, 49, 42),
        _ => Color32::from_black_alpha(175),
    };
    let painter = ui.painter();
    painter.circle_filled(centre, 13., bg);
    let stroke = Stroke::new(1.6, Color32::WHITE);
    let slash = |dx| [centre - vec2(dx, 6.), centre + vec2(dx, 6.)];
    if let Some(text) = hide {
        painter.add(egui::Shape::ellipse_stroke(centre, vec2(8., 4.5), stroke));
        painter.circle_filled(centre, 2.2, Color32::WHITE);
        painter.line_segment(slash(6.), Stroke::new(4., Color32::BLACK));
        painter.line_segment(slash(6.), stroke);
        button.on_hover_text(text).clicked()
    } else {
        painter.line_segment(slash(6.), stroke);
        painter.line_segment(slash(-6.), stroke);
        button.clicked()
    }
}

fn corner(whole: Rect, at: Pos2) -> Option<ResizeDirection> {
    use ResizeDirection::*;
    let near = |p: Pos2| (at - p).abs().max_elem() < 12.;
    [
        (whole.left_top(), NorthWest),
        (whole.right_top(), NorthEast),
        (whole.left_bottom(), SouthWest),
        (whole.right_bottom(), SouthEast),
    ]
    .into_iter()
    .find(|(p, _)| near(*p))
    .map(|(_, d)| d)
}

pub struct Resize {
    start: Rect,
    pointer: Pos2,
    corner: ResizeDirection,
}

pub fn drag(ui: &Ui, badge: bool, resize: &mut Option<Resize>) -> Option<Rect> {
    let rect = ui.max_rect();
    let response = ui.interact(rect, ui.scope_id().with("drag"), Sense::drag());
    let corner = |at| if badge { None } else { corner(rect, at) };
    if let Some(at) = response.hover_pos() {
        use ResizeDirection::*;
        let cursor = match corner(at) {
            Some(NorthWest | SouthEast) => CursorIcon::ResizeNwSe,
            Some(_) => CursorIcon::ResizeNeSw,
            None => CursorIcon::Grab,
        };
        ui.ctx().set_cursor_icon(cursor);
    }
    if !response.dragged_by(egui::PointerButton::Primary) {
        *resize = None;
        return None;
    }
    let window = ui.input(|i| i.viewport().outer_rect)?;
    // A window manager that takes over a move can consume the release. The next press is still a new drag.
    if ui.input(|i| i.pointer.primary_pressed()) {
        let origin = ui.input(|i| i.pointer.press_origin())?;
        let Some(corner) = corner(origin) else {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            return None;
        };
        *resize = Some(Resize {
            start: window,
            pointer: window.min + origin.to_vec2(),
            corner,
        });
    }
    let resize = resize.as_ref()?;
    // The position is relative to the window. After we move the window, the last one is wrong until the pointer moves again.
    if !ui.input(|i| (i.events.iter()).any(|e| matches!(e, egui::Event::PointerMoved(_)))) {
        return None;
    }
    let at = window.min + response.interact_pointer_pos()?.to_vec2();
    Some(crate::layout::resized(
        resize.start,
        resize.corner,
        at - resize.pointer,
    ))
}
