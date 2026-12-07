//! A switch: the track-and-knob control the page uses for on/off choices.
//!
//! It is drawn from the suite's palette, so it follows the light and dark themes
//! instead of the platform's default button chrome.

use egui::{Color32, FontId, Rect, Sense, Stroke, Ui};

use crate::theme;

/// Draw one switch with its label; returns whether it was clicked.
pub fn switch(ui: &mut Ui, on: bool, label: &str) -> bool {
    let palette = theme::palette(ui.ctx());
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(theme::CAPTION),
        palette.text_2,
    );
    let track = egui::vec2(30.0, 18.0);
    let width = track.x + 8.0 + galley.size().x;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 24.0), Sense::click());
    let track_rect = Rect::from_center_size(egui::pos2(rect.left() + track.x / 2.0, rect.center().y), track);
    let fill = if on { palette.accent } else { palette.surface_3 };
    ui.painter().rect_filled(track_rect, 9.0, fill);
    ui.painter().rect_stroke(
        track_rect,
        9.0,
        Stroke::new(1.0, if on { palette.accent } else { palette.border_2 }),
        egui::StrokeKind::Inside,
    );
    let knob = if on {
        track_rect.right() - 9.0
    } else {
        track_rect.left() + 9.0
    };
    ui.painter()
        .circle_filled(egui::pos2(knob, track_rect.center().y), 7.0, Color32::WHITE);
    ui.painter().galley(
        egui::pos2(track_rect.right() + 8.0, rect.center().y - galley.size().y / 2.0),
        galley,
        palette.text_2,
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

/// Draw one slider in the switch's language: an accent track, a white knob and the
/// value in the accent. Returns whether the value changed.
pub fn slider(ui: &mut Ui, value: &mut u16, min: u16, max: u16, suffix: &str) -> bool {
    let palette = theme::palette(ui.ctx());
    let value_galley = ui.painter().layout_no_wrap(
        format!("{value}{suffix}"),
        FontId::proportional(theme::CAPTION),
        palette.accent,
    );
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width.max(90.0), 26.0), Sense::click_and_drag());
    let centre = rect.center().y;
    let value_width = value_galley.size().x.max(46.0);
    let track_right = (rect.right() - value_width - 10.0).max(rect.left() + 40.0);
    let track = Rect::from_min_max(
        egui::pos2(rect.left(), centre - 2.0),
        egui::pos2(track_right, centre + 2.0),
    );
    ui.painter().rect_filled(track, 2.0, palette.surface_3);
    let span = f32::from(max.saturating_sub(min)).max(1.0);
    let mut changed = false;
    if (response.clicked() || response.dragged())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let fraction = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let next = min + (fraction * span).round() as u16;
        if next != *value {
            *value = next;
            changed = true;
        }
    }
    let fraction = (f32::from(value.saturating_sub(min)) / span).clamp(0.0, 1.0);
    let knob = egui::pos2(track.left() + track.width() * fraction, centre);
    let filled = Rect::from_min_max(track.min, egui::pos2(knob.x, track.max.y));
    ui.painter().rect_filled(filled, 2.0, palette.accent);
    ui.painter().circle_filled(knob, 8.0, Color32::WHITE);
    ui.painter()
        .circle_stroke(knob, 8.0, Stroke::new(2.0, palette.accent));
    ui.painter().text(
        egui::pos2(track_right + 8.0, centre),
        egui::Align2::LEFT_CENTER,
        format!("{value}{suffix}"),
        FontId::proportional(theme::CAPTION),
        palette.accent,
    );
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    changed
}
