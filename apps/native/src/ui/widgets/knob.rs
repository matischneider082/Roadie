//! A knob for fingers: drag up or down anywhere on it, from wherever it was. Its value stands below the ring. Where
//! there is no room for that, it shows while a finger is on the knob or the keys have led to it.

use super::{
    icons::square,
    line, line_width,
    paint::{answer, arc, curve, floating, focus_ring, ground_at, stroke, surface},
    slide::Slide,
    theme_value, Dragged, Icon,
};
use crate::{
    theme::{self, size},
    ui::touch::{Finger, Fingers},
};
use eframe::egui::{
    pos2, remap_clamp, vec2, Align2, Color32, Id, LayerId, Order, Painter, Pos2, Rect, Sense,
    Shape, Stroke, Ui, Vec2, WidgetInfo,
};
use std::{
    f32::consts::PI,
    ops::RangeInclusive,
    sync::{Arc, Mutex},
};

/// Pixels a finger travels from one end to the other, however small the knob is drawn.
const TRAVEL: f32 = 190.0;
/// A tap must not change anything.
const SLACK: f32 = 5.0;
/// From the middle of the ring to the middle of the name below it, as a share of the radius.
const NAME: f32 = 1.78;
/// From the middle of the name to its lower end.
const LETTERS: f32 = 7.0;
/// From the middle of the ring to the middle of the value below its opening, as a share of the radius.
const VALUE: f32 = 1.12;
/// The smallest ring that has room for a value between itself and the name, and what lies between these two at least,
/// from middle to middle.
const VALUE_FROM: f32 = 22.0;
const APART: f32 = 17.0;
/// The arrow that leads back, and the air between it and the value.
const SIGN: f32 = 15.0;
const BESIDE: f32 = 3.0;
/// Nobody could have made a smaller difference by hand.
const SAME: f32 = 0.004;

/// Whether a control stands somewhere else than where the sound has it.
pub(super) fn is_changed(value: f32, usual: f32, range: &RangeInclusive<f32>) -> bool {
    (value - usual).abs() > SAME * (range.end() - range.start())
}

/// A knob with its name below: a ring of three quarters, its travelled part, and a pointer. It stands in the middle of
/// the rectangle it is given, and all of that can be used for dragging. Every knob follows its own finger.
///
/// ```ignore
/// let drag = Knob::new("Gain").says("Amp gain").usual(Some(0.4)).at(ui, rect, &mut gain);
/// if drag.changed { studio.dispatch(Action::SetMacro { track, index: 1, value: gain }); }
/// if drag.ended { studio.dispatch(Action::EndGesture); }
/// ```
#[must_use = "call at"]
pub struct Knob<'a> {
    name: &'a str,
    says: &'a str,
    range: RangeInclusive<f32>,
    origin: Option<f32>,
    usual: Option<f32>,
    dim: bool,
    words: Option<fn(f32) -> String>,
}

#[derive(Default)]
struct Hold {
    fingers: Fingers,
    /// Finger, where it started, the value then, and whether it has moved.
    grab: Option<(u32, Pos2, f32, bool)>,
    /// A key is down that changes it.
    keyed: bool,
}

impl<'a> Knob<'a> {
    pub fn new(name: &'a str) -> Self {
        Self {
            name,
            says: name,
            range: 0.0..=1.0,
            origin: None,
            usual: None,
            dim: false,
            words: None,
        }
    }
    /// What screen readers say, when the name alone does not tell what it belongs to. It also tells
    /// apart knobs with the same name in the same place.
    pub fn says(mut self, words: &'a str) -> Self {
        self.says = words;
        self
    }
    /// Default `0.0..=1.0`.
    pub fn range(mut self, range: RangeInclusive<f32>) -> Self {
        self.range = range;
        self
    }
    /// Where the bright part of the dial starts, for values that go both ways. It also holds on a little.
    pub fn origin(mut self, value: f32) -> Self {
        self.origin = Some(value);
        self
    }
    /// Where the sound has it. It is marked, and a tap on the name goes back there.
    pub fn usual(mut self, value: Option<f32>) -> Self {
        self.usual = value;
        self
    }
    /// Belongs to something that is switched off. It can still be moved.
    pub fn dim(mut self, dim: bool) -> Self {
        self.dim = dim;
        self
    }
    /// The value in words; the default is a percentage.
    pub fn words(mut self, words: fn(f32) -> String) -> Self {
        self.words = Some(words);
        self
    }

    fn share(&self, value: f32) -> f32 {
        remap_clamp(value, self.range.clone(), 0.0..=1.0)
    }

    fn value_words(&self, value: f32) -> String {
        self.words
            .map_or_else(|| theme_value(self.share(value)), |words| words(value))
    }

    /// Draw it here and let a finger change `value`.
    pub fn at(self, ui: &Ui, rect: Rect, value: &mut f32) -> Dragged {
        let id = ui.unique_id().with(("knob", self.says));
        let hold: Arc<Mutex<Hold>> = ui
            .ctx()
            .data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Hold>>>(id).clone());
        let mut hold = hold.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Dragged::default();
        for finger in hold.fingers.track(ui, rect) {
            match finger {
                Finger::Down { id, pos } if hold.grab.is_none() => {
                    hold.grab = Some((id, pos, *value, false));
                }
                Finger::Down { .. } => {}
                Finger::Move { id, pos } => {
                    if let Some(grab) = hold.grab.as_mut().filter(|g| g.0 == id) {
                        if let Some(new) = self.follow(grab, pos) {
                            out.changed |= new != *value;
                            *value = new;
                        }
                    }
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
        let slide = Slide {
            name: self.says,
            words: &|value| self.value_words(value),
            range: self.range.clone(),
            rest: self.origin,
        };
        let focused = slide.keys(ui, id, rect, value, &mut hold.keyed, &mut out);
        let changed = self
            .usual
            .filter(|usual| is_changed(*value, *usual, &self.range));
        if let Some(usual) = changed {
            // Much taller than the name, as a finger needs that; tapping does nothing else here.
            let foot = rect.with_min_y((rect.bottom() - size::TOUCH).max(rect.top()));
            let tapped = goes_back(ui, id, foot, self.says);
            if tapped && !out.ended {
                *value = usual;
                (out.changed, out.ended) = (true, true);
            }
        }
        if ui.is_rect_visible(rect) {
            let (_, radius) = Self::ring(ui, rect);
            self.paint(ui, rect, *value, focused, changed.is_some());
            // The hand covers the value below the ring, and a small ring has none.
            if hold.grab.is_some() || (focused && radius < VALUE_FROM) {
                bubble(ui, id, rect, &self.value_words(*value));
            }
        }
        out
    }

    fn follow(&self, grab: &mut (u32, Pos2, f32, bool), pos: Pos2) -> Option<f32> {
        let (_, from, start, moving) = grab;
        let up = from.y - pos.y;
        if !*moving {
            if up.abs() >= SLACK {
                // Start from here, without the slack becoming a jump.
                (*moving, *from) = (true, pos);
            }
            return None;
        }
        let (low, high) = (*self.range.start(), *self.range.end());
        let new = (*start + up / TRAVEL * (high - low)).clamp(low, high);
        let near = |n: &f32| (new - n).abs() < (high - low) * 0.02;
        Some(self.origin.filter(near).unwrap_or(new))
    }

    fn ring(ui: &Ui, rect: Rect) -> (Pos2, f32) {
        let radius = theme::measures(ui.ctx()).knob;
        place(rect, radius.min(rect.width() / 2.0 - 3.0))
    }

    fn paint(&self, ui: &Ui, rect: Rect, value: f32, focused: bool, changed: bool) {
        let painter = ui.painter();
        let (middle, radius) = Self::ring(ui, rect);
        // Switched off it is quieter, but it still says where it stands and what it is.
        let ink = if self.dim { theme::QUIET } else { theme::IVORY };
        let origin = self.share(self.origin.unwrap_or(*self.range.start()));
        dial(painter, middle, radius, origin, self.share(value), ink);
        if let Some(usual) = self.usual.filter(|_| changed) {
            let at = middle + Vec2::angled(angle(self.share(usual))) * radius;
            let ground = ground_at(painter, at.y);
            painter.circle(at, 4.0, ground, stroke(painter, 1.5, ink));
        }
        let center = Align2::CENTER_CENTER;
        let (words, font) = (self.value_words(value), theme::label(size::SMALL));
        let wide = line_width(painter, &words, &font);
        let [under, foot] = below(middle, radius);
        if radius >= VALUE_FROM {
            let ink = if focused { theme::IVORY } else { theme::QUIET };
            let aside = if changed { (SIGN + BESIDE) / 2.0 } else { 0.0 };
            let at = under - vec2(aside, 0.0);
            line(painter, at, center, &words, &font, ink, rect.width());
        }
        if changed {
            let sign = back(middle, radius, self.share(value), wide);
            Icon::Reset.paint(painter, square(sign, SIGN), theme::QUIET);
        }
        let font = theme::label(size::DENSE);
        line(painter, foot, center, self.name, &font, ink, rect.width());
    }
}

/// The middle of a ring and its radius, which is `radius` or, where there is little room, less. The ring and the name
/// below it stand together in the middle of `rect`.
pub(in crate::ui) fn place(rect: Rect, radius: f32) -> (Pos2, f32) {
    let most = (rect.height() - LETTERS - 4.0) / (1.0 + NAME);
    let radius = radius.min(most).max(12.0);
    let [_, name] = below(Pos2::ZERO, radius);
    let high = radius + name.y + LETTERS;
    (rect.center() + vec2(0.0, radius - high / 2.0), radius)
}

/// Where the value of a ring stands, and where its name.
pub(in crate::ui) fn below(middle: Pos2, radius: f32) -> [Pos2; 2] {
    let value = VALUE * radius;
    let least = if radius < VALUE_FROM {
        0.0
    } else {
        value + APART
    };
    [value, least.max(NAME * radius)].map(|down| middle + vec2(0.0, down))
}

/// The ring of a knob with what it was turned from `origin` to `share`, and its pointer, which ends on the ring.
pub fn dial(painter: &Painter, middle: Pos2, radius: f32, origin: f32, share: f32, ink: Color32) {
    let ring = |from: f32, to: f32, width: f32, color| {
        let line = arc(middle, radius, angle(from), angle(to));
        painter.add(Shape::line(line, Stroke::new(width, color)));
    };
    ring(0.0, 1.0, 1.5, theme::ENGRAVED);
    if (share - origin).abs() > 0.004 {
        ring(origin.min(share), origin.max(share), 2.5, ink);
    }
    let way = Vec2::angled(angle(share));
    let pointer = vec![middle + way * radius * 0.3, middle + way * radius];
    curve(painter, pointer, 2.5, ink);
}

/// Where the arrow stands that says a tap leads back: beside the value, which is `words` wide, or alone in the opening
/// of a small ring, a little away from the pointer.
fn back(middle: Pos2, radius: f32, share: f32, words: f32) -> Pos2 {
    if radius >= VALUE_FROM {
        middle + vec2((words + BESIDE) / 2.0, radius * VALUE)
    } else {
        middle + vec2((0.5 - share) * 0.3, 0.95) * radius
    }
}

/// The part of a control that a tap sends back to where the sound has it. True when that happened.
pub(super) fn goes_back(ui: &Ui, id: Id, foot: Rect, name: &str) -> bool {
    let response = ui.interact(foot, id.with("reset"), Sense::click());
    let says = format!("Reset {name}");
    response.widget_info(|| {
        let role = eframe::egui::accesskit::Role::Button;
        WidgetInfo::labeled(role, true, &says)
    });
    if response.has_focus() {
        focus_ring(ui, foot);
    }
    response.clicked()
}

/// What a finger is setting in `rect`, above that, where the hand does not cover it.
pub(in crate::ui) fn bubble(ui: &Ui, id: Id, rect: Rect, words: &str) {
    let layer = LayerId::new(Order::Tooltip, id.with("bubble"));
    let painter = ui.ctx().layer_painter(layer);
    let font = theme::label(theme::measures(ui.ctx()).value);
    let size = vec2(line_width(&painter, words, &font) + 28.0, 40.0);
    let screen = ui.ctx().content_rect().shrink(4.0);
    let foot = rect.center_top() - vec2(0.0, 8.0);
    let rect = Align2::CENTER_BOTTOM.anchor_size(foot, size);
    let x = rect.left().clamp(screen.left(), screen.right() - size.x);
    let rect = Rect::from_min_size(pos2(x, rect.top()), size);
    floating(&painter, rect);
    let (at, middle) = (rect.center(), Align2::CENTER_CENTER);
    line(&painter, at, middle, words, &font, theme::IVORY, size.x);
}

/// Where a share of the way points to; clockwise from the lower left.
fn angle(share: f32) -> f32 {
    PI * (0.75 + 1.5 * share)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_points_up() {
        assert!((angle(0.5) - 1.5 * PI).abs() < 1e-5);
        assert!(angle(0.0).cos() < 0.0 && angle(0.0).sin() > 0.0);
        assert!(angle(1.0).cos() > 0.0 && angle(1.0).sin() > 0.0);
    }

    #[test]
    fn the_sign_that_leads_back_is_clear_of_the_ring_and_the_pointer() {
        /// Half of the sign, and of the thickest line.
        const NEAR: f32 = 5.2 + 1.25;
        let middle = pos2(100.0, 100.0);
        for radius in 15..=27 {
            let radius = radius as f32;
            for step in 0..=40 {
                let share = step as f32 / 40.0;
                // From "0" to "\u{2212}12 dB".
                for words in [8.0, 17.0, 26.0, 46.0] {
                    let sign = back(middle, radius, share, words);
                    let way =
                        |of: f32, share: f32| middle + Vec2::angled(angle(share)) * radius * of;
                    let pointer = (0..=20).map(|i| way(0.3 + 0.035 * i as f32, share));
                    let ends = [way(1.0, 0.0), way(1.0, 1.0)];
                    for at in pointer.chain(ends) {
                        let air = sign.distance(at) - NEAR;
                        assert!(air > 2.5, "{air} px at {radius} px and {share}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_finger_moves_it_from_where_it_was() {
        let knob = Knob::new("Bass").range(-1.0..=1.0).origin(0.0);
        let mut grab = (1, pos2(0.0, 500.0), -0.5, false);
        assert_eq!(knob.follow(&mut grab, pos2(40.0, 498.0)), None);
        assert!(!grab.3, "sideways and a little up is still a tap");
        assert_eq!(knob.follow(&mut grab, pos2(0.0, 490.0)), None);
        let up = |grab: &mut _, y: f32| knob.follow(grab, pos2(0.0, 490.0 - y)).unwrap();
        assert_eq!(up(&mut grab, 0.0), -0.5, "it does not jump");
        assert!((up(&mut grab, 19.0) + 0.3).abs() < 1e-5);
        assert_eq!(up(&mut grab, 48.0), 0.0, "the middle holds on");
        assert_eq!(up(&mut grab, 900.0), 1.0);
        assert_eq!(up(&mut grab, -900.0), -1.0);
    }
}
