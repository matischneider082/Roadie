//! What is dragged or stepped with a finger, for somebody without a pointer: the keys that change it, and what a screen
//! reader says.

use super::{paint::focus_ring, Dragged};
use eframe::egui::{
    accesskit::{Action, ActionData},
    Event, EventFilter, Id, Key, Modifiers, Rect, Response, Sense, Ui, WidgetInfo,
};
use std::ops::RangeInclusive;

/// A fader or a knob, as the keys see it.
///
/// The arrows change it by one in a hundred, with Shift by a tenth of that. Page Up and Page Down go ten times as far,
/// Home and End to the ends. Numbers with a wide range, such as decibels, are counted in whole ones.
pub(in crate::ui) struct Slide<'a> {
    pub name: &'a str,
    /// A value as a player reads it.
    pub words: &'a dyn Fn(f32) -> String,
    pub range: RangeInclusive<f32>,
    /// Where it rests. Keys stop there on their way, as nobody would hit it otherwise.
    pub rest: Option<f32>,
}

/// Whether a value is a number of its own, such as decibels, and not a share of the way.
pub(super) fn counted(range: &RangeInclusive<f32>) -> bool {
    range.end() - range.start() > 10.0
}

const KEYS: [Key; 8] = [
    Key::ArrowUp,
    Key::ArrowDown,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::PageUp,
    Key::PageDown,
    Key::Home,
    Key::End,
];

/// Without this an arrow would move the focus instead.
const ARROWS: EventFilter = EventFilter {
    tab: false,
    horizontal_arrows: true,
    vertical_arrows: true,
    escape: false,
};

/// A place that the Tab key leads to and whose value the arrows change, instead of leading on.
pub(super) fn held(ui: &Ui, id: Id, rect: Rect) -> Response {
    let response = ui.interact(rect, id, Sense::focusable_noninteractive());
    if response.has_focus() {
        focus_ring(ui, rect);
        ui.memory_mut(|m| m.set_focus_lock_filter(id, ARROWS));
    }
    if response.gained_focus() {
        // The arrows are held on to from the next frame on, which must not wait for the first of them.
        ui.ctx().request_repaint();
    }
    response
}

impl Slide<'_> {
    /// Reachable with the Tab key. `keyed` remembers that a key is down: everything until it comes up is one step to
    /// undo. Returns whether it has the focus.
    pub fn keys(
        &self,
        ui: &Ui,
        id: Id,
        rect: Rect,
        value: &mut f32,
        keyed: &mut bool,
        out: &mut Dragged,
    ) -> bool {
        let response = held(ui, id, rect);
        let focused = response.has_focus();
        let was = *value;
        let mut spoken = false;
        ui.input(|i| {
            for event in &i.events {
                match event {
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } if focused => {
                        if let Some(new) = self.after(*key, *modifiers, *value) {
                            (*value, *keyed) = (new, true);
                        }
                    }
                    Event::AccessKitActionRequest(wish)
                        if wish.target_node == id.accesskit_id() =>
                    {
                        let new = match (wish.action, &wish.data) {
                            (Action::Increment, _) => self.step(*value, self.one()),
                            (Action::Decrement, _) => self.step(*value, -self.one()),
                            (Action::SetValue, Some(ActionData::NumericValue(new))) => {
                                (*new as f32).clamp(*self.range.start(), *self.range.end())
                            }
                            _ => continue,
                        };
                        (*value, spoken) = (new, true);
                    }
                    _ => {}
                }
            }
        });
        out.changed |= *value != was;
        let down = focused && ui.input(|i| KEYS.iter().any(|key| i.key_down(*key)));
        if spoken || (*keyed && !down) {
            (*keyed, out.ended) = (false, true);
        }
        self.tell(ui, &response, *value);
        focused
    }

    fn tell(&self, ui: &Ui, response: &Response, value: f32) {
        response.widget_info(|| {
            let mut info = WidgetInfo::slider(ui.is_enabled(), value as f64, self.name);
            info.current_text_value = Some((self.words)(value));
            info
        });
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_min_numeric_value(*self.range.start() as f64);
            node.set_max_numeric_value(*self.range.end() as f64);
            node.set_numeric_value_step(self.one() as f64);
            for action in [Action::Increment, Action::Decrement, Action::SetValue] {
                node.add_action(action);
            }
        });
    }

    fn span(&self) -> f32 {
        self.range.end() - self.range.start()
    }

    /// What an arrow changes.
    fn one(&self) -> f32 {
        if self.counted() {
            1.0
        } else {
            self.span() / 100.0
        }
    }

    fn counted(&self) -> bool {
        counted(&self.range)
    }

    fn after(&self, key: Key, modifiers: Modifiers, value: f32) -> Option<f32> {
        if !modifiers.is_none() && !modifiers.shift_only() {
            return None;
        }
        let fine = modifiers.shift && !self.counted();
        let small = if fine { self.one() / 10.0 } else { self.one() };
        let large = self.span() / 10.0;
        Some(match key {
            Key::ArrowUp | Key::ArrowRight => self.step(value, small),
            Key::ArrowDown | Key::ArrowLeft => self.step(value, -small),
            Key::PageUp => self.step(value, large),
            Key::PageDown => self.step(value, -large),
            Key::Home => *self.range.start(),
            Key::End => *self.range.end(),
            _ => return None,
        })
    }

    /// Less than the smallest step, but more than what sums of steps are wrong by.
    fn same(&self, a: f32, b: f32) -> bool {
        (a - b).abs() < self.span() * 4e-4
    }

    fn step(&self, value: f32, by: f32) -> f32 {
        let new = value + by;
        if let Some(rest) = self.rest {
            let passes = (value < rest) != (new < rest) && !self.same(value, rest);
            if passes || self.same(new, rest) {
                return rest;
            }
        }
        new.clamp(*self.range.start(), *self.range.end())
    }
}
