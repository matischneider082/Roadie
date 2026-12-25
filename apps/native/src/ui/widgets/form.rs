//! Pieces for the inside of a sheet, one under the other.

use super::{icon_button, line, Icon};
use crate::theme::{self, size};
use eframe::egui::{pos2, vec2, Align2, Rect, Ui};

/// A strip across the whole width for something of this height.
pub fn row(ui: &mut Ui, height: f32) -> Rect {
    ui.allocate_space(vec2(ui.available_width(), height)).1
}

/// Split a row into equal cells.
pub fn cells<const N: usize>(row: Rect) -> [Rect; N] {
    let step = (row.width() + size::GAP) / N as f32;
    std::array::from_fn(|i| {
        let corner = pos2(row.left() + step * i as f32, row.top());
        Rect::from_min_size(corner, vec2(step - size::GAP, row.height()))
    })
}

/// The title of a part, with space above it except for the first one.
pub fn heading(ui: &mut Ui, text: &str, first: bool) {
    if !first {
        ui.add_space(28.0);
    }
    let area = row(ui, 28.0);
    let font = theme::medium(21.0);
    let (at, left) = (area.left_center(), Align2::LEFT_CENTER);
    line(
        ui.painter(),
        at,
        left,
        text,
        &font,
        theme::IVORY,
        area.width(),
    );
    ui.add_space(2.0);
}

/// Running text in the quieter colour, over as many lines as it takes.
pub fn note(ui: &mut Ui, text: &str) {
    let width = ui.available_width();
    let galley = ui
        .painter()
        .layout(text.into(), theme::text(size::BODY), theme::QUIET, width);
    let (_, rect) = ui.allocate_space(vec2(width, galley.size().y));
    ui.painter().galley(rect.min, galley, theme::QUIET);
}

/// Minus, a value in words, plus. Returns the step that was asked for: -1, 0 or 1.
pub fn stepper(ui: &Ui, rect: Rect, name: &str, value: &str, less: bool, more: bool) -> i32 {
    let side = rect.height();
    let minus = Rect::from_min_size(rect.min, vec2(side, side));
    let plus = minus.translate(vec2(rect.width() - side, 0.0));
    let mut step = 0;
    for (at, icon, says, enabled, by) in [
        (minus, Icon::Minus, "less", less, -1),
        (plus, Icon::Plus, "more", more, 1),
    ] {
        let says = format!("{name}, {says}");
        let button = icon_button(icon, &says).enabled(enabled);
        if button.at(ui, at).clicked() {
            step = by;
        }
    }
    let room = plus.left() - minus.right();
    let font = theme::label(size::TITLE);
    let at = rect.center();
    line(
        ui.painter(),
        at,
        Align2::CENTER_CENTER,
        value,
        &font,
        theme::IVORY,
        room,
    );
    step
}
