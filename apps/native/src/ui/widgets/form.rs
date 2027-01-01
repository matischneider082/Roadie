//! Pieces for the inside of a sheet, one under the other.

use super::{button::in_words, icons::square, line, slide::held, touched, Icon};
use crate::theme::{self, size};
use eframe::egui::{
    accesskit::{Action, Role},
    pos2, vec2, Align2, Key, Modifiers, Rect, Sense, Ui, WidgetInfo,
};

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

/// Minus, a value in words, plus. Returns the step that was asked for: -1, 0 or 1. For the Tab key and for a screen
/// reader it is one control with a value, which the arrows change.
pub fn stepper(ui: &Ui, rect: Rect, name: &str, value: &str, less: bool, more: bool) -> i32 {
    let side = rect.height();
    let minus = Rect::from_min_size(rect.min, vec2(side, side));
    let plus = minus.translate(vec2(rect.width() - side, 0.0));
    let id = ui.unique_id().with(("stepper", name));
    let all = held(ui, id, rect);
    all.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::SpinButton, true, name);
        info.current_text_value = Some(value.into());
        info
    });
    let up = [Key::ArrowUp, Key::ArrowRight];
    let down = [Key::ArrowDown, Key::ArrowLeft];
    let mut step = 0;
    for (at, icon, says, enabled, by, wish, keys) in [
        (
            minus,
            Icon::Minus,
            "less",
            less,
            -1,
            Action::Decrement,
            down,
        ),
        (plus, Icon::Plus, "more", more, 1, Action::Increment, up),
    ] {
        let says = format!("{name}, {says}");
        let sense = if enabled {
            Sense::CLICK
        } else {
            Sense::hover()
        };
        let sign = ui.interact(at, id.with(by), sense);
        sign.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &says));
        touched(ui, at, &sign);
        let ink = if enabled {
            theme::IVORY
        } else {
            theme::ENGRAVED
        };
        icon.paint(ui.painter(), square(at.center(), 24.0), ink);
        in_words(&sign, &says);
        let pressed = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let keyed = all.has_focus() && keys.into_iter().any(pressed);
        let spoken = ui.input(|i| i.has_accesskit_action_request(id, wish));
        if enabled {
            ui.ctx()
                .accesskit_node_builder(id, |node| node.add_action(wish));
            if sign.clicked() || keyed || spoken {
                step = by;
            }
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
