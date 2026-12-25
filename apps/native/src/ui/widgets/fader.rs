//! Faders and sliders: things that are dragged to set a value.

use super::{
    icons::square,
    knob::{goes_back, is_changed},
    line,
    paint::{answer, focus_ring, handle, stroke, surface, Lines},
    theme_value, Icon,
};
use crate::{
    theme::{self, size},
    ui::touch::{Finger, Fingers},
};
use eframe::egui::{
    accesskit::Role, lerp, pos2, remap, remap_clamp, vec2, Align2, Color32, Id, Key, Pos2, Rect,
    Sense, Ui, WidgetInfo,
};
use std::{
    ops::RangeInclusive,
    sync::{Arc, Mutex},
};

/// What a finger did to a fader this frame. Dispatch the value when `changed` and
/// `Action::EndGesture` when `ended`, so that one drag is one undo step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dragged {
    pub changed: bool,
    /// The finger that changed the value was lifted.
    pub ended: bool,
    /// A finger is on it.
    pub held: bool,
    /// Somebody wants what it belongs to switched on again, see [`Fader::off`].
    pub wake: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    /// A handle on a line.
    Line,
    /// The same, tall, with its number above and its name below.
    Column,
}

/// A fader for fingers: an ivory handle on a thin line. The value moves with the finger from wherever it was, so
/// landing on the fader never makes it jump, and the whole rectangle can be used for dragging. Every fader follows its
/// own finger, so several can be moved at once.
///
/// ```ignore
/// let mut volume = track.mix.volume;
/// let drag = Fader::vertical("Volume").salt(track.id).neutral(0.8).at(ui, rect, &mut volume);
/// if drag.changed { studio.dispatch(Action::SetMix { track: track.id, mix: Mix { volume, ..track.mix } }); }
/// if drag.ended { studio.dispatch(Action::EndGesture); }
/// ```
#[must_use = "call at"]
pub struct Fader<'a> {
    name: &'a str,
    vertical: bool,
    look: Look,
    range: RangeInclusive<f32>,
    neutral: Option<f32>,
    usual: Option<f32>,
    ink: Color32,
    travel: Option<f32>,
    off: bool,
    salt: Id,
}

/// How far a finger must move before the value follows, so that a tap changes nothing.
const SLACK: f32 = 5.0;

#[derive(Clone, Copy)]
struct Grab {
    finger: u32,
    from: Pos2,
    value: f32,
    moving: bool,
}

#[derive(Default)]
struct Hold {
    fingers: Fingers,
    grab: Option<Grab>,
}

impl<'a> Fader<'a> {
    /// The ends of the line of a [`Fader::column`] are so far from those of its rectangle: above is the number, below
    /// the name.
    pub const HEAD: f32 = 58.0;
    pub const FOOT: f32 = 60.0;
    /// The ends of any other line, so that half a handle has room.
    pub const END: f32 = 6.0;

    fn new(name: &'a str, vertical: bool) -> Self {
        Self {
            name,
            vertical,
            look: Look::Line,
            range: 0.0..=1.0,
            neutral: None,
            usual: None,
            ink: theme::IVORY,
            travel: None,
            off: false,
            salt: Id::NULL,
        }
    }
    /// Up is more, as on a mixing desk: a wide handle on a line. `name` is what screen readers say.
    pub fn vertical(name: &'a str) -> Self {
        Self::new(name, true)
    }
    /// Right is more. The part of the line that was travelled is ivory.
    pub fn horizontal(name: &'a str) -> Self {
        Self::new(name, false)
    }
    /// One of the tall sliders of a sound, with its number above and its name below. Everything between the ends of
    /// the rectangle can be touched.
    pub fn column(name: &'a str) -> Self {
        Self {
            look: Look::Column,
            ..Self::new(name, true)
        }
    }
    /// Default `0.0..=1.0`.
    pub fn range(mut self, range: RangeInclusive<f32>) -> Self {
        self.range = range;
        self
    }
    /// The resting value, which holds on a little when the finger passes. When the range goes below zero, as for pan,
    /// the travelled part begins here instead of at the end of the line.
    pub fn neutral(mut self, value: f32) -> Self {
        self.neutral = Some(value);
        self
    }
    /// Where the sound has it, for a [`Fader::column`]. Once the value is somewhere else, a ring marks it on the line,
    /// and a tap on the number goes back there.
    pub fn usual(mut self, value: Option<f32>) -> Self {
        self.usual = value;
        self
    }
    /// Of the travelled part, where ivory would be too much.
    pub fn ink(mut self, color: Color32) -> Self {
        self.ink = color;
        self
    }
    /// How far a finger has to go from one end to the other, for faders too short to be precise.
    pub fn travel_px(mut self, travel: f32) -> Self {
        self.travel = Some(travel);
        self
    }
    /// What a [`Fader::column`] belongs to is switched off, so nobody hears what it does. It can still be moved, is
    /// only engraved, and has a button "Off" where the number is; [`Dragged::wake`] says that it was tapped.
    pub fn off(mut self, off: bool) -> Self {
        self.off = off;
        self
    }
    /// Tells apart faders with the same name in the same place.
    pub fn salt(mut self, salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.salt = Id::NULL.with(salt);
        self
    }

    fn share(&self, value: f32) -> f32 {
        remap_clamp(value, self.range.clone(), 0.0..=1.0)
    }

    /// The line, from nothing to everything.
    fn travel(&self, rect: Rect) -> (f32, f32) {
        match (self.look, self.vertical) {
            (Look::Column, _) => (rect.bottom() - Self::FOOT, rect.top() + Self::HEAD),
            (Look::Line, true) => (rect.bottom() - Self::END, rect.top() + Self::END),
            (Look::Line, false) => (rect.left() + 2.5, rect.right() - 2.5),
        }
    }

    fn follow(&self, grab: &mut Grab, pos: Pos2, travel: (f32, f32)) -> Option<f32> {
        let along = if self.vertical {
            pos.y - grab.from.y
        } else {
            pos.x - grab.from.x
        };
        if !grab.moving {
            if along.abs() < SLACK {
                return None;
            }
            // Start from here, without the slack becoming a jump.
            grab.moving = true;
            grab.from = pos;
            return None;
        }
        let length = travel.1 - travel.0;
        let length = self.travel.map_or(length, |t| t.copysign(length));
        let share = self.share(grab.value) + along / length;
        let value = remap_clamp(share, 0.0..=1.0, self.range.clone());
        let hold = (self.range.end() - self.range.start()) * 0.018;
        Some(match self.neutral {
            Some(n) if (value - n).abs() < hold => n,
            _ => value,
        })
    }

    /// Draw it here and let fingers change `value`.
    pub fn at(self, ui: &Ui, rect: Rect, value: &mut f32) -> Dragged {
        let id = ui.unique_id().with(("fader", self.name, self.salt));
        let hold: Arc<Mutex<Hold>> = ui
            .ctx()
            .data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Hold>>>(id).clone());
        let mut hold = hold.lock().unwrap_or_else(|e| e.into_inner());
        let travel = self.travel(rect);
        let mut out = Dragged::default();
        for finger in hold.fingers.track(ui, rect) {
            match finger {
                Finger::Down { id, pos } if hold.grab.is_none() => {
                    hold.grab = Some(Grab {
                        finger: id,
                        from: pos,
                        value: *value,
                        moving: false,
                    });
                }
                Finger::Move { id, pos } => {
                    if let Some(grab) = hold.grab.as_mut().filter(|g| g.finger == id) {
                        if let Some(new) = self.follow(grab, pos, travel) {
                            out.changed |= new != *value;
                            *value = new;
                        }
                    }
                }
                Finger::Up { id, .. } => {
                    if let Some(grab) = hold.grab.filter(|g| g.finger == id) {
                        out.ended |= grab.moving;
                        hold.grab = None;
                    }
                }
                Finger::Down { .. } => {}
            }
        }
        out.held = hold.grab.is_some();
        if ui.is_rect_visible(rect) {
            surface(ui, rect, answer(ui, id, out.held));
        }
        self.keys(ui, id, rect, value, &mut out);
        let moving = hold.grab.is_some_and(|g| g.moving);
        let head = rect.with_max_y(rect.top() + size::TOUCH.max(Self::HEAD - 6.0));
        if let Some(usual) = self.changed_from(*value) {
            // The number leads back. While "Off" stands in its place, the name does.
            let foot = rect.with_min_y(rect.bottom() - size::TOUCH);
            let place = if self.off { foot } else { head };
            // A finger that has moved it came to do that.
            if goes_back(ui, id, place, self.name) && !out.ended {
                *value = usual;
                (out.changed, out.ended) = (true, true);
            }
        }
        if ui.is_rect_visible(rect) {
            match self.look {
                Look::Line => self.paint_line(ui, rect, *value),
                // A finger on "Off" is not setting anything yet.
                Look::Column => self.paint_column(ui, rect, *value, moving),
            }
        }
        if self.off {
            out.wake = self.wake(ui, id, head) && !out.ended;
        }
        out
    }

    /// "Off", in place of the number.
    fn wake(&self, ui: &Ui, id: Id, place: Rect) -> bool {
        let response = ui.interact(place, id.with("off"), Sense::click());
        let says = format!("{} is off. Switch it on", self.name);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &says));
        if response.has_focus() {
            focus_ring(ui, place);
        }
        response.clicked()
    }

    /// Where a tap on the number leads, if there is anything to undo.
    fn changed_from(&self, value: f32) -> Option<f32> {
        let usual = self.usual.filter(|_| self.look == Look::Column)?;
        is_changed(value, usual, &self.range).then_some(usual)
    }

    /// Reachable with the Tab key, changed with the arrows.
    fn keys(&self, ui: &Ui, id: Id, rect: Rect, value: &mut f32, out: &mut Dragged) {
        let response = ui.interact(rect, id, Sense::focusable_noninteractive());
        response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), *value as f64, self.name));
        if !response.has_focus() {
            return;
        }
        focus_ring(ui, rect);
        let steps = ui.input(|i| {
            let n = |k| i.num_presses(k) as f32;
            n(Key::ArrowUp) + n(Key::ArrowRight) - n(Key::ArrowDown) - n(Key::ArrowLeft)
        });
        if steps != 0.0 {
            let share = (self.share(*value) + steps * 0.02).clamp(0.0, 1.0);
            *value = remap(share, 0.0..=1.0, self.range.clone());
            (out.changed, out.ended) = (true, true);
        }
    }

    fn paint_line(&self, ui: &Ui, rect: Rect, value: f32) {
        let painter = ui.painter();
        let (from, to) = self.travel(rect);
        let along = |share: f32| lerp(from..=to, share);
        let here = along(self.share(value));
        let center = rect.center();
        let mut lines = Lines::new(painter);
        if self.vertical {
            // The loudness beside it is what fills, so nothing is travelled here.
            let clear = CLEAR + CAP / 2.0;
            for (a, b) in [(to, here - clear), (here + clear, from)] {
                if a < b {
                    lines.down(center.x, a..=b, 1.5, theme::ENGRAVED);
                }
            }
            lines.paint(painter);
            let wide = rect.width().min(48.0);
            handle(painter, pos2(center.x, here), vec2(wide, CAP), theme::IVORY);
            return;
        }
        let neutral = self.neutral.filter(|_| *self.range.start() < 0.0);
        let start = along(neutral.map_or(0.0, |n| self.share(n)));
        lines.across(from..=to, center.y, 1.5, theme::ENGRAVED);
        lines.across(start.min(here)..=start.max(here), center.y, 2.5, self.ink);
        lines.paint(painter);
        let high = (rect.height() * 0.46).clamp(18.0, 22.0);
        handle(painter, pos2(here, center.y), vec2(5.0, high), theme::IVORY);
    }

    fn paint_column(&self, ui: &Ui, rect: Rect, value: f32, moving: bool) {
        let painter = ui.painter();
        let look = theme::measures(ui.ctx());
        let (foot, head) = self.travel(rect);
        let x = rect.center().x;
        let along = |share: f32| lerp(foot..=head, share);
        let y = along(self.share(value));
        let ink = if self.off {
            theme::ENGRAVED
        } else {
            theme::IVORY
        };
        let mut lines = Lines::new(painter);
        let clear = CLEAR + SLIM / 2.0;
        if y - clear > head {
            lines.down(x, head..=y - clear, 1.5, theme::ENGRAVED);
        }
        if y + clear < foot {
            lines.down(x, y + clear..=foot, 2.5, ink);
        }
        lines.paint(painter);
        let changed = self.changed_from(value);
        if let Some(usual) = changed {
            // Where the sound has it, so that the way back is in sight while dragging.
            let at = pos2(x, along(self.share(usual)));
            let ground = super::paint::ground_at(painter, at.y);
            painter.circle(at, 4.0, ground, stroke(painter, 1.5, ink));
        }
        let wide = (rect.width() - 8.0).min(40.0);
        handle(painter, pos2(x, y), vec2(wide, SLIM), ink);

        let middle = Align2::CENTER_CENTER;
        let room = rect.width();
        let font = theme::label(look.name);
        let name = pos2(x, rect.bottom() - 21.0);
        let name = line(painter, name, middle, self.name, &font, ink, room);
        let at = pos2(x, rect.top() + 23.0);
        let reset = |right: f32, y: f32| {
            Icon::Reset.paint(painter, square(pos2(right + 13.0, y), 17.0), theme::QUIET);
        };
        if self.off && !moving {
            line(painter, at, middle, "Off", &font, theme::CHOICE, room);
            if changed.is_some() {
                reset(name.right(), name.center().y);
            }
            return;
        }
        let share = self.share(value);
        let words = theme_value(share);
        let ink = match (self.off, share) {
            (true, _) => theme::QUIET,
            (_, 0.0) => theme::QUIET,
            _ => theme::IVORY,
        };
        let font = theme::label(look.value);
        // Figures stand still while they change.
        theme::tabular(painter, at, middle, &words, font.clone(), ink);
        if changed.is_some() {
            reset(x + theme::tabular_width(painter, &words, &font) / 2.0, at.y);
        }
    }
}

/// The height of the handle of a fader, and of the slimmer one of a column.
const CAP: f32 = 7.0;
const SLIM: f32 = 5.0;
/// Clear ground on each side of a handle, across the line.
const CLEAR: f32 = 6.0;
