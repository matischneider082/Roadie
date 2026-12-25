//! Footswitches, and the line of the signal that runs through them.

use super::paint::{answer, arc, focus_ring, lamp, stroke, surface, Lines};
use crate::theme;
use eframe::egui::{
    accesskit::Role, vec2, Id, Painter, Pos2, Rangef, Rect, Response, Sense, Shape, Stroke, Ui,
    Vec2, WidgetInfo,
};
use std::f32::consts::{PI, TAU};

/// Radius of the ring of a footswitch.
pub const RING: f32 = 19.0;
/// The line stops so far from the middle of a ring.
const STOP: f32 = RING + 7.0;

/// What stands on the line at one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    On,
    /// The signal passes over it.
    Off,
    /// Nothing is there yet.
    Empty,
    /// The line begins here, with something that is not switched.
    Source,
}

/// A ring on the signal line with the lamp in it. `rect` is what can be touched, at least 64 pixels high, and
/// `center` the middle of the ring. `fresh` lights up for a moment what a pedal or a key has just switched.
///
/// ```ignore
/// if footswitch(ui, rect, center, "Echo", on, fresh).clicked() { .. }
/// ```
pub fn footswitch(
    ui: &Ui,
    rect: Rect,
    center: Pos2,
    name: &str,
    on: bool,
    fresh: bool,
) -> Response {
    let id = ui.unique_id().with(("footswitch", name));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, name));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let down = fresh || response.is_pointer_button_down_on();
    under_ring(ui, id, center, down, response.has_focus());
    let painter = ui.painter();
    let ink = if on { theme::IVORY } else { theme::ENGRAVED };
    painter.circle_stroke(center, RING, stroke(painter, 1.75, ink));
    lamp(painter, center, on, if on { 1.35 } else { 1.4 });
    response
}

/// An empty place on the line: a dotted ring with a plus in it.
pub fn empty_ring(ui: &Ui, id: Id, center: Pos2, down: bool, focused: bool) {
    const DOTS: usize = 22;
    under_ring(ui, id, center, down, focused);
    let painter = ui.painter();
    for i in 0..DOTS {
        let way = Vec2::angled(TAU * i as f32 / DOTS as f32);
        painter.circle_filled(center + way * RING, 1.1, theme::QUIET);
    }
    let icon = super::square(center, 20.0);
    super::Icon::Plus.paint(painter, icon, theme::IVORY);
}

/// The ring of something on the line that is not a switch, such as "Hear it".
pub fn plain_ring(ui: &Ui, id: Id, center: Pos2, down: bool, focused: bool) {
    under_ring(ui, id, center, down, focused);
    let painter = ui.painter();
    painter.circle_stroke(center, RING, stroke(painter, 1.75, theme::IVORY));
}

fn under_ring(ui: &Ui, id: Id, center: Pos2, down: bool, focused: bool) {
    let around = Rect::from_center_size(center, vec2(64.0, 64.0));
    surface(ui, around, answer(ui, id, down));
    if focused {
        focus_ring(ui, around);
    }
}

/// The signal, from the first place on the line to `end`. It stops shortly before each ring, and passes over one that
/// is switched off in a half circle. `starts` is where it begins after a source, for example behind the words beside it.
pub fn signal(painter: &Painter, y: f32, places: &[(f32, Stop)], starts: f32, end: f32) {
    let mut lines = Lines::new(painter);
    let ink = theme::ENGRAVED;
    let mut from = None;
    for (x, stop) in places {
        // Long words beside a ring may leave no room for it.
        if let Some(from) = from.filter(|from| *from + 14.0 < x - STOP) {
            lines.across(Rangef::new(from, x - STOP), y, 1.5, ink);
        }
        from = Some(match stop {
            Stop::Source => starts,
            _ => x + STOP,
        });
        if matches!(stop, Stop::Off) {
            let over = arc(Pos2::new(*x, y), STOP, PI, TAU);
            painter.add(Shape::line(over, Stroke::new(1.5, ink)));
        }
    }
    if let Some(from) = from {
        lines.across(Rangef::new(from, end), y, 1.5, ink);
    }
    lines.paint(painter);
}
