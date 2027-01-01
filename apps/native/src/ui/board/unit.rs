//! How a unit of the pedalboard looks: its name, room for knobs, and a footswitch on the line of the signal. Nothing is
//! around it; the space between the units keeps them apart.

use super::{
    input,
    names::{room, Name, AROUND, SIGN},
    FOOT,
};
use crate::{
    studio::guitar::{GuitarInput, InputState},
    theme::{self, size},
    ui::{
        keys,
        play::typed,
        widgets::{
            chevron, empty_ring, focus_ring, footswitch, line, line_width,
            paint::{down, lamp, stroke, touched, Lines},
            plain_ring, square, Icon, RING,
        },
    },
};
use eframe::egui::{
    accesskit::{Node, Role},
    pos2, vec2, Align2, Color32, Id, Painter, Pos2, Rangef, Rect, Response, Sense, StrokeKind, Ui,
    WidgetInfo,
};

/// What all units of a board have in common, so that they read as one row.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// How high the part with the name is.
    pub head: f32,
    /// Of every name on the board.
    pub size: f32,
}

/// The head of a unit.
pub enum Look<'a> {
    /// The caller draws it, and what stands beside the footswitch.
    Custom,
    /// The name of the place, and what stands there now, which can be exchanged.
    Kind {
        name: &'a str,
        /// What sounds with it. It is written behind the name where there is room for it, and always said.
        with: Option<&'a str>,
        kind: &'a str,
        about: &'a str,
    },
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

/// From the top of a unit to the middle of the quiet word above its name.
const ROLE: f32 = 8.0;
/// From the edge of a unit to where the switch of an amplifier ends, which has more beside it.
const SWITCH: f32 = 64.0;

/// Keep the model picker separate from the footswitch so either can be used independently.
pub fn show(ui: &Ui, rect: Rect, style: Style, look: Look, foot: Foot) -> Taps {
    // Reserve the switch area before placing the model name above it.
    let on = !matches!(foot, Foot::Switch { on: false, .. });
    let mut low = rect.with_min_y(rect.bottom() - FOOT);
    if matches!(look, Look::Custom) {
        low.max.x = low.left() + SWITCH;
    }
    let (foot, starts) = footer(ui, low, ring(rect), foot);
    let head = match look {
        Look::Custom => false,
        Look::Kind {
            name,
            with,
            kind,
            about,
        } => {
            let (painter, head) = (ui.painter(), rect.with_max_y(rect.top() + style.head));
            let says = with.map(|with| format!("{name}, with {}", with.to_lowercase()));
            let says = says.as_deref().unwrap_or(name);
            let small = theme::text(size::SMALL);
            let fits = line_width(painter, says, &small) <= head.width() + 10.0;
            let part = Part {
                around: head.expand2(vec2(AROUND, 0.0)),
                at: below_the_top(rect),
                name,
                quiet: if fits { says } else { name },
                says,
                kind,
                written: &Name::new(painter, kind, style.size, room(rect.width()), 2),
                ink: if on { theme::IVORY } else { theme::QUIET },
                about,
            };
            part.show(ui)
        }
    };
    Taps { head, foot, starts }
}

/// Where the quiet word of a unit begins.
pub fn below_the_top(unit: Rect) -> Pos2 {
    pos2(unit.left(), unit.top() + ROLE)
}

/// Something that can be exchanged: a quiet word for its place, and below it what stands there now.
pub struct Part<'a> {
    /// What can be touched.
    pub around: Rect,
    /// The left end of the quiet word, in the middle of its height.
    pub at: Pos2,
    /// Of the place. No other one on the board is called like this.
    pub name: &'a str,
    /// How that is written, and how it is said.
    pub quiet: &'a str,
    pub says: &'a str,
    /// What stands there, as it is said.
    pub kind: &'a str,
    pub written: &'a Name,
    pub ink: Color32,
    /// What it does, or why it does nothing, for those who do not see it.
    pub about: &'a str,
}

impl Part<'_> {
    /// Opens the menu with everything else that could stand there.
    pub fn show(&self, ui: &Ui) -> bool {
        let id = place(ui, self.name);
        let response = ui.interact(self.around, id, Sense::click());
        response.widget_info(|| {
            let words = format!("{}: {}", self.says, self.kind);
            WidgetInfo::labeled(Role::Button, true, words)
        });
        describe(ui, id, self.about);
        touched(ui, self.around, &response);
        if response.has_focus() {
            focus_ring(ui, self.around);
        }
        let painter = ui.painter();
        quietly(painter, self.at, self.quiet);
        let end = self.written.paint(painter, self.at, self.ink);
        chevron(ui, end + vec2(SIGN, 0.0), true);
        response.clicked()
    }
}

/// The same one whether something stands there or not, so that the keys go on from there.
fn place(ui: &Ui, name: &str) -> Id {
    ui.unique_id().with(("place", name))
}

fn describe(ui: &Ui, id: Id, about: &str) {
    if !about.is_empty() {
        let add = |node: &mut Node| node.set_description(about);
        ui.ctx().accesskit_node_builder(id, add);
    }
}

fn quietly(painter: &Painter, at: Pos2, words: &str) {
    let (from, font) = (Align2::LEFT_CENTER, theme::text(size::SMALL));
    line(painter, at, from, words, &font, theme::QUIET, 300.0);
}

/// The ring with what is beside it. Returns whether it was tapped, and where the words end.
fn footer(ui: &Ui, rect: Rect, center: Pos2, foot: Foot) -> (bool, f32) {
    let painter = ui.painter();
    let (from, y) = (Align2::LEFT_CENTER, center.y);
    let around = rect.expand2(vec2(8.0, 0.0));
    let beside = center.x + RING + 11.0;
    let press = |on, says: &str| -> Response {
        let id = ui.unique_id().with("foot of the instrument");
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
            // The figures rest while letters play notes.
            if keys::single_keys(ui.ctx()) && !typed::plays(ui.ctx()) {
                let key = key.to_string();
                key_cap(painter, center + vec2(36.0, -16.0), &key);
                let add = |node: &mut Node| node.set_keyboard_shortcut(key);
                ui.ctx().accesskit_node_builder(response.id, add);
            }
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
            let (is, next) = input::in_short(input);
            let listening = matches!(input.state, InputState::Listening { .. });
            let response = press(listening, &format!("Audio input: {is}"));
            describe(ui, response.id, next);
            let light = if listening { 1.35 } else { 1.4 };
            lamp(painter, center, listening, light);
            // Up to the ring of the next unit, if it has to be.
            let room = rect.right() + 18.0 - beside;
            let words = (is.as_str(), next);
            let end = beside_the_input(painter, pos2(beside, y), room, input, words);
            (response.clicked(), end + 14.0)
        }
    }
}

/// A figure as what it is: a key of the computer.
fn key_cap(painter: &Painter, center: Pos2, key: &str) {
    let edge = stroke(painter, 1.0, theme::ENGRAVED);
    painter.rect_stroke(square(center, 20.0), 4, edge, StrokeKind::Inside);
    let (font, middle) = (theme::label(size::SMALL), Align2::CENTER_CENTER);
    line(painter, center, middle, key, &font, theme::QUIET, 20.0);
}

/// Which input it is and how loud, or what is wrong with it and what to do about that. `left` is the middle of its
/// height. Returns where the words end.
fn beside_the_input(
    painter: &Painter,
    left: Pos2,
    room: f32,
    input: &GuitarInput,
    (is, next): (&str, &str),
) -> f32 {
    /// Between two blocks of words, and from the name to the line that shows how loud it is.
    const AIR: f32 = 3.0;
    const LEVEL: f32 = 9.0;
    let trouble = input::trouble_in(input, true).is_some();
    // Trouble is marked at its side, like everywhere else.
    let edge = if trouble { 9.0 } else { 0.0 };
    let (left, room) = (left + vec2(edge, 0.0), room - edge);
    let advice = Name::new(painter, next, size::SMALL, room, 2);
    let listening = matches!(input.state, InputState::Listening { .. });
    let below = match next {
        "" if listening => LEVEL,
        "" => 0.0,
        _ => AIR + advice.high(),
    };
    let fits = |words: &str, size: f32| {
        let name = Name::fitting(painter, words, size, room, 2);
        name.filter(|name| name.high() + below <= FOOT + 4.0)
    };
    let mut large = [size::DENSE, 16.0, size::SMALL].into_iter();
    // Two inputs of one box often differ at the end alone, so that stays as well.
    let letters = is.chars().count().min((room / 2.5) as usize);
    let mut short = (8..letters).rev().map(|most| input::shortened(is, most));
    let name = large
        .find_map(|size| fits(is, size))
        .or_else(|| short.find_map(|words| fits(&words, size::SMALL)))
        .unwrap_or_else(|| Name::new(painter, is, size::SMALL, room, 2));

    let high = name.high() + below;
    let top = left - vec2(0.0, high / 2.0);
    let ink = if trouble { theme::IVORY } else { theme::CHOICE };
    name.paint_at(painter, top, ink);
    if next.is_empty() {
        if listening {
            let (y, wide) = (top.y + high - 1.0, room - 18.0);
            let mut level = Lines::new(painter);
            level.across(left.x..=left.x + wide, y, 2.0, theme::HAIR);
            let loud = left.x + wide * input::share(input);
            level.across(left.x..=loud, y, 2.0, theme::IVORY);
            level.paint(painter);
            return left.x + name.wide.max(wide);
        }
        return left.x + name.wide;
    }
    let ink = if trouble { theme::CHOICE } else { theme::QUIET };
    advice.paint_at(painter, top + vec2(0.0, name.high() + AIR), ink);
    if trouble {
        let along = Rangef::new(top.y + 2.0, top.y + high - 2.0);
        down(painter, left.x - edge + 1.0, along, 2.0, theme::IVORY);
    }
    left.x + name.wide.max(advice.wide)
}

/// Nothing stands here: a dotted ring on the line, and the words that put something there. All of it can be tapped.
pub fn empty(ui: &Ui, rect: Rect, style: Style, name: &str, words: &str) -> bool {
    let id = place(ui, name);
    let around = rect.expand2(vec2(AROUND, 0.0));
    let response = ui.interact(around, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, words));
    let down = response.is_pointer_button_down_on();
    empty_ring(ui, id, ring(rect), down, response.has_focus());
    let (painter, at) = (ui.painter(), below_the_top(rect));
    quietly(painter, at, name);
    let words = Name::new(painter, words, style.size, rect.width() + AROUND, 2);
    words.paint(painter, at, theme::IVORY);
    response.clicked()
}
