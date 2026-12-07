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
