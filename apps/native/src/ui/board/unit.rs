//! How a unit of the pedalboard looks: its name, room for knobs, and a footswitch on the line of the signal. Nothing is
//! around it; the space between the units keeps them apart.

use super::{input, FOOT, HEAD};
use crate::{
    studio::guitar::{GuitarInput, InputState},
    theme::{self, size},
    ui::widgets::{
        chevron, empty_ring, focus_ring, footswitch, line, line_width,
        paint::{lamp, touched, Lines},
        plain_ring, square, Icon, RING,
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, FontId, Pos2, Rect, Response, Sense, Ui, WidgetInfo,
};

/// The head of a unit.
pub enum Look<'a> {
    /// Always the same thing.
    Plain(&'a str),
    /// Custom header drawn by the caller (e.g. Amp head, cab, and mic pickers).
    Custom,
    /// The name of the unit, and what stands there now, which can be exchanged.
    Kind(&'a str, &'a str),
    /// The same for two instruments at once: name, the first instrument, and the second one, which is written
    /// behind the name where there is room for it, and always said.
    Both(&'a str, &'a str, &'a str),
}

/// What is on the line.
pub enum Foot<'a> {
    Switch {
        name: &'static str,
        on: bool,
        /// On the keyboard.
        key: usize,
        /// It has just been pressed.
        fresh: bool,
    },
    /// Plays a phrase; true while it does.
    Hear(bool),
    /// The audio input. A tap leads to its switch.
    Input(&'a GuitarInput),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Taps {
    pub head: bool,
    pub foot: bool,
    /// Where the words beside the ring end.
    pub starts: f32,
}

/// The middle of the ring of a unit.
pub fn ring(unit: Rect) -> Pos2 {
    pos2(unit.left() + 24.0, unit.bottom() - FOOT / 2.0)
}

pub fn show(ui: &Ui, rect: Rect, look: Look, foot: Foot) -> Taps {
    let on = !matches!(foot, Foot::Switch { on: false, .. });
    let low = rect.with_min_y(rect.bottom() - FOOT);
    let (foot, starts) = footer(ui, low, ring(rect), foot);
    let head = rect.with_max_y(rect.top() + HEAD);
    let head = match look {
        Look::Plain(name) => {
            let ink = if on { theme::IVORY } else { theme::QUIET };
            let at = pos2(head.left(), head.top() + NAME);
            let room = head.width() + 10.0;
            let font = fitting(ui, name, room);
            line(
                ui.painter(),
                at,
                Align2::LEFT_CENTER,
                name,
                &font,
                ink,
                room,
            );
            false
        }
        Look::Custom => false,
        Look::Kind(name, kind) => kind_button(ui, head, name, name, kind, on),
        Look::Both(name, kind, second) => {
            let says = format!("{name}, with {}", second.to_lowercase());
            let small = theme::text(size::SMALL);
            let fits = line_width(ui.painter(), &says, &small) <= head.width() + 10.0;
            kind_button(ui, head, if fits { &says } else { name }, &says, kind, on)
        }
    };
    Taps { head, foot, starts }
}

/// From the top of a unit to the middle of its name, and to the quiet word above it.
const NAME: f32 = 32.0;
const ROLE: f32 = 9.0;

/// The largest type in which the name of a unit fits.
fn fitting(ui: &Ui, text: &str, room: f32) -> FontId {
    let largest = if theme::measures(ui.ctx()).wide {
        21.0
    } else {
        18.0
    };
    let fits = |s: &f32| line_width(ui.painter(), text, &theme::label(*s)) <= room;
    let sizes = [21.0, 20.0, 18.0, 17.0, 16.0].into_iter();
    let mut sizes = sizes.filter(|s| *s <= largest);
    theme::label(sizes.find(fits).unwrap_or(size::SMALL))
}

/// What stands there, under the quiet name of the unit. Opens the menu with everything else that could.
fn kind_button(ui: &Ui, rect: Rect, name: &str, says: &str, kind: &str, on: bool) -> bool {
    let id = ui.unique_id().with(("kind of", rect.left() as i32));
    // A narrow unit reaches into the space beside it.
    let room = rect.width().max(96.0) + 12.0;
    let painter = ui.painter();
    let font = fitting(ui, kind, room - 20.0);
    let wide = line_width(painter, kind, &font).min(room - 20.0) + 20.0;
    let around = rect.with_max_x(rect.left() + wide.max((rect.width() - 8.0).min(180.0)));
    let around = around.expand2(vec2(10.0, 0.0));
    let response = ui.interact(around, id, Sense::click());
    response.widget_info(|| {
        let words = format!("{says}: {kind}");
        WidgetInfo::labeled(Role::Button, true, words)
    });
    touched(ui, around, &response);
    if response.has_focus() {
        focus_ring(ui, around);
    }
    let from = Align2::LEFT_CENTER;
    let at = pos2(rect.left(), rect.top() + ROLE);
    let small = theme::text(size::SMALL);
    line(painter, at, from, name, &small, theme::QUIET, room);
    let ink = if on { theme::IVORY } else { theme::QUIET };
    let at = pos2(rect.left(), rect.top() + NAME);
    let kind = line(painter, at, from, kind, &font, ink, room - 20.0);
    chevron(ui, pos2(kind.right() + 12.0, at.y), true);
    response.clicked()
}

/// A header picker bounded strictly within `rect` so multiple pickers (Amp, Cab, Mic) never overlap.
pub fn sub_kind(ui: &Ui, rect: Rect, name: &str, kind: &str, on: bool) -> bool {
    let id = ui.unique_id().with(("sub kind", name, rect.left() as i32));
    let room = rect.width().max(size::TOUCH);
    let painter = ui.painter();
    let text_room = (room - 18.0).max(24.0);
    let font = fitting(ui, kind, text_room);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| {
        let words = format!("{name}: {kind}");
        WidgetInfo::labeled(Role::Button, true, words)
    });
    touched(ui, rect, &response);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    let from = Align2::LEFT_CENTER;
    let small = theme::text(size::SMALL);
    line(
        painter,
        pos2(rect.left(), rect.top() + ROLE),
        from,
        name,
        &small,
        theme::QUIET,
        room,
    );
    let ink = if on { theme::IVORY } else { theme::QUIET };
    let at = pos2(rect.left(), rect.top() + NAME);
    let drawn = line(painter, at, from, kind, &font, ink, text_room);
    let arrow_x = (drawn.right() + 10.0).min(rect.right() - 6.0);
    chevron(ui, pos2(arrow_x, at.y), true);
    response.clicked()
}

/// The ring with what is beside it. Returns whether it was tapped, and where the words end.
fn footer(ui: &Ui, rect: Rect, center: Pos2, foot: Foot) -> (bool, f32) {
    let painter = ui.painter();
    let (from, y) = (Align2::LEFT_CENTER, center.y);
    let around = rect.expand2(vec2(8.0, 0.0));
    let beside = center.x + RING + 11.0;
    let press = |on, says: &str| -> Response {
        let id = ui.unique_id().with(("foot", rect.left() as i32));
        let response = ui.interact(around, id, Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, says));
        let down = response.is_pointer_button_down_on();
        plain_ring(ui, id, center, down, response.has_focus());
        response
    };
    match foot {
        Foot::Switch {
            name,
            on,
            key,
            fresh,
        } => {
            let response = footswitch(ui, around, center, name, on, fresh);
            let at = pos2(center.x + 32.0, y - 15.0);
            let font = theme::label(size::SMALL);
            line(
                painter,
                at,
                from,
                &key.to_string(),
                &font,
                theme::QUIET,
                20.0,
            );
            (response.clicked(), center.x)
        }
        Foot::Hear(playing) => {
            let (icon, words) = if playing {
                (Icon::Stop, "Stop")
            } else {
                (Icon::Play, "Hear it")
            };
            let response = press(playing, words);
            icon.paint(painter, square(center, 24.0), theme::IVORY);
            let font = theme::label(size::DENSE);
            let words = line(
                painter,
                pos2(beside, y),
                from,
                words,
                &font,
                theme::IVORY,
                80.0,
            );
            (response.clicked(), words.right() + 14.0)
        }
        Foot::Input(input) => {
            let (first, second) = input::in_short(input);
            let listening = matches!(input.state, InputState::Listening { .. });
            let response = press(listening, &format!("Audio input: {first}"));
            lamp(
                painter,
                center,
                listening,
                if listening { 1.35 } else { 1.4 },
            );
            // Up to the ring of the next unit, if it has to be.
            let room = rect.right() + 18.0 - beside;
            let font = theme::label(size::DENSE);
            let ink = input::ink(input);
            let at = pos2(beside, y - 10.0);
            let name = line(painter, at, from, &first, &font, ink, room);
            let end = if !listening || !second.is_empty() {
                let at = pos2(beside, y + 12.0);
                let usual = theme::text(size::SMALL);
                let font = match line_width(painter, second, &usual) <= room {
                    true => usual,
                    false => theme::label(size::SMALL),
                };
                line(painter, at, from, second, &font, theme::QUIET, room).right()
            } else {
                // How loud it is.
                let room = room - 18.0;
                let mut level = Lines::new(painter);
                level.across(beside..=beside + room, y + 12.0, 2.0, theme::HAIR);
                let loud = beside + room * input::share(input);
                level.across(beside..=loud, y + 12.0, 2.0, ink);
                level.paint(painter);
                beside + room
            };
            (response.clicked(), name.right().max(end) + 14.0)
        }
    }
}

/// Nothing stands here: a dotted ring on the line, and the words that put something there. All of it can be tapped.
pub fn empty(ui: &Ui, rect: Rect, name: &str, words: &str) -> bool {
    let id = ui.unique_id().with(words);
    let around = rect.expand2(vec2(10.0, 0.0));
    let response = ui.interact(around, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, words));
    let down = response.is_pointer_button_down_on();
    empty_ring(ui, id, ring(rect), down, response.has_focus());
    let (painter, from) = (ui.painter(), Align2::LEFT_CENTER);
    let small = theme::text(size::SMALL);
    let room = rect.width().max(96.0);
    let at = pos2(rect.left(), rect.top() + ROLE);
    line(painter, at, from, name, &small, theme::QUIET, room);
    let at = pos2(rect.left(), rect.top() + NAME);
    let font = fitting(ui, words, room);
    line(painter, at, from, words, &font, theme::IVORY, room);
    response.clicked()
}
