//! A knob for fingers: drag up or right for more, down or left for less, from wherever it was.

use crate::{
    theme::{self, size},
    ui::{
        touch::{Finger, Fingers},
        widgets::{
            dial, focus_ring, line,
            paint::{answer, surface},
            Dragged,
        },
    },
};
use eframe::egui::{pos2, remap, vec2, Align2, Key, Painter, Pos2, Rect, Sense, Ui, WidgetInfo};
use std::{
    ops::RangeInclusive,
    sync::{Arc, Mutex},
};

/// Pixels of dragging from one end to the other.
const TRAVEL: f32 = 170.0;
/// A tap must not change anything.
const SLACK: f32 = 5.0;

#[derive(Default)]
struct Hold {
    fingers: Fingers,
    /// Finger, where it started, the value then, and whether it has moved.
    grab: Option<(u32, Pos2, f32, bool)>,
}

/// Draw a knob with its name below, and let a finger change `value`. The arc starts at `neutral`,
/// which also holds on a little. `words` is shown instead of the name while it is held. A screen reader also says
/// `of` what it is.
#[allow(clippy::too_many_arguments)]
pub fn knob(
    ui: &Ui,
    rect: Rect,
    name: &str,
    of: &str,
    tag: u32,
    range: RangeInclusive<f32>,
    neutral: f32,
    value: &mut f32,
    words: impl Fn(f32) -> String,
) -> Dragged {
    let id = ui.unique_id().with(("knob", name, tag));
    let hold: Arc<Mutex<Hold>> = ui
        .ctx()
        .data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Hold>>>(id).clone());
    let mut hold = hold.lock().unwrap_or_else(|e| e.into_inner());
    let span = range.end() - range.start();
    let mut out = Dragged::default();
    for finger in hold.fingers.track(ui, rect) {
        match finger {
            Finger::Down { id, pos } if hold.grab.is_none() => {
                hold.grab = Some((id, pos, *value, false));
            }
            Finger::Down { .. } => {}
            Finger::Move { id, pos } => {
                let Some((_, from, start, moving)) = hold.grab.as_mut().filter(|g| g.0 == id)
                else {
                    continue;
                };
                let way = (pos.x - from.x) - (pos.y - from.y);
                if !*moving {
                    if from.distance(pos) >= SLACK {
                        (*moving, *from) = (true, pos);
                    }
                    continue;
                }
                let mut new = *start + way / TRAVEL * span;
                if (new - neutral).abs() < span * 0.025 {
                    new = neutral;
                }
                let new = new.clamp(*range.start(), *range.end());
                out.changed |= new != *value;
                *value = new;
            }
            Finger::Up { id, .. } => {
                if let Some((.., moving)) = hold.grab.filter(|g| g.0 == id) {
                    out.ended |= moving;
                    hold.grab = None;
                }
            }
        }
    }
    out.held = hold.grab.is_some_and(|g| g.3);
    if ui.is_rect_visible(rect) {
        surface(ui, rect, answer(ui, id, hold.grab.is_some()));
    }

    let response = ui.interact(rect, id, Sense::focusable_noninteractive());
    let says = || format!("{name}, {of}");
    response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), *value as f64, says()));
    if response.has_focus() {
        focus_ring(ui, rect);
        let steps = ui.input(|i| {
            let n = |k| i.num_presses(k) as f32;
            n(Key::ArrowUp) + n(Key::ArrowRight) - n(Key::ArrowDown) - n(Key::ArrowLeft)
        });
        if steps != 0.0 {
            *value = (*value + steps * span * 0.02).clamp(*range.start(), *range.end());
            (out.changed, out.ended) = (true, true);
        }
    }
    if ui.is_rect_visible(rect) {
        let share = |v: f32| remap(v, range.clone(), 0.0..=1.0);
        let bottom = paint(ui.painter(), rect, share(neutral), share(*value));
        let words = words(*value);
        let (text, ink) = if out.held {
            (words.as_str(), theme::IVORY)
        } else {
            (name, theme::QUIET)
        };
        let at = pos2(rect.center().x, bottom + 9.0);
        let font = theme::label(size::DENSE);
        let room = rect.width() + 8.0;
        line(
            ui.painter(),
            at,
            Align2::CENTER_CENTER,
            text,
            &font,
            ink,
            room,
        );
    }
    out
}

/// Returns the lower end of what it drew.
fn paint(painter: &Painter, rect: Rect, neutral: f32, value: f32) -> f32 {
    let radius = ((rect.height() - 24.0) / 2.0)
        .min(rect.width() / 2.0 - 2.0)
        .min(28.0);
    let center = rect.center() - vec2(0.0, 9.0);
    dial(painter, center, radius, neutral, value, theme::IVORY);
    center.y + radius
}
