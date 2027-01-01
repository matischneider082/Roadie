//! The pedalboard: the current sound as a row of units a guitarist knows, in the order the signal takes.
//!
//! ```text
//! Instrument - Leveller - Dirt - Amp - Motion - Echo - Space
//! ```
//!
//! | file | |
//! |---|---|
//! | `unit.rs` | how a unit looks: its head, its footswitch, an empty place |
//! | `names.rs` | the names of what stands there, all in one size |
//! | `kinds.rs` | what can stand in a place, in words |
//! | `voices.rs` | the instruments |
//! | `input.rs` | the audio input, for the player's real guitar |
//! | `valves.rs` | the light of the amplifier |
//!
//! Everything a unit shows is a part of the track's [`Patch`]. The knobs that are also sliders beside the
//! sounds (Tone, Gain as Drive, Motion, Echo, Reverb as Space, Sustain) are the same six values here.

pub mod input;
mod kinds;
mod names;
#[cfg(test)]
mod page_tests;
mod unit;
mod valves;
mod voices;

use crate::{
    studio::Studio,
    theme::{self, size, Measures},
    ui::{
        ai::parts::aloud,
        keys::claim_letters,
        play::original,
        widgets::{choices, line, signal, Choice, Item, Knob, Places as Ways, Stop},
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Context, Event, FocusDirection, Key, Rect, Ui,
};
use kinds::{about_of, Kind, AMPS, AMP_MODS, CABS, COMPS, DIRTS, ECHOES, MICS, MOTIONS, SPACES};
use names::{circuit_at, room, room_of_amp, Name, Pair, Words, APART, AROUND, BESIDE_SWITCH, SIGN};
use rh_model::*;
use std::rc::Rc;
use unit::{Foot, Look, Part, Style};

/// Positions of the macros in a sound.
const TONE: u8 = 0;
const DRIVE: u8 = 1;
const MOTION: u8 = 2;
const SPACE: u8 = 3;
const ECHO: u8 = 4;
const SUSTAIN: u8 = 5;

/// How the footswitches are pressed and what each of them switches.
type Switch = fn(&Bypass) -> bool;
const PEDALS: [(&str, RemoteCommand, Switch); 6] = [
    ("Leveller", RemoteCommand::Stomp1, |b| b.leveler),
    ("Dirt", RemoteCommand::Stomp2, |b| b.dirt),
    ("Amp", RemoteCommand::Stomp3, |b| b.amp),
    ("Motion", RemoteCommand::Stomp4, |b| b.motion),
    ("Echo", RemoteCommand::Stomp5, |b| b.echo),
    ("Space", RemoteCommand::Stomp6, |b| b.space),
];

/// Whether nothing stands in the place of this footswitch, counted from the left, so that it switches nothing.
pub fn is_empty_place(sound: &Patch, pedal: usize) -> bool {
    match PEDALS.get(pedal).map(|(_, command, _)| command) {
        Some(RemoteCommand::Stomp2) => sound.dirt.kind == DirtKind::None,
        Some(RemoteCommand::Stomp4) => sound.motion == MotionKind::None,
        _ => false,
    }
}

/// What there is to say when somebody presses it all the same.
pub fn nothing_there(pedal: usize) -> String {
    let name = PEDALS.get(pedal).map_or("", |(name, ..)| name);
    format!("No {} in this sound", name.to_lowercase())
}

/// How many columns a unit takes: one for each of its knobs. The amplifier has its valves beside them, and the names of
/// the motions and of the echoes are longer than their knob is wide.
const COLUMNS: [f32; 7] = [2.0, 2.0, 2.0, 4.0 + VALVES, 1.375, 1.375, 2.0];
/// Columns that the valves take.
const VALVES: f32 = 1.0;
/// Of the part with the footswitch.
const FOOT: f32 = 64.0;
/// Higher ones would only spread their parts.
const HIGHEST: f32 = 246.0;
/// For so many seconds the last footswitch that was pressed stands out.
const NEWS: f64 = 0.7;
/// Somebody who puts an effect there wants to hear it, so it does not start at nothing.
const HEARD: f32 = 0.4;

/// Of the part with the name, in a unit that is so high. Two lines need 55 pixels. In a low unit the knobs come first,
/// because the value of one stands below its ring only where there are 73 pixels for it.
fn head(look: &Measures, unit: f32) -> f32 {
    let most = if look.wide { 66.0 } else { 58.0 };
    (unit - FOOT - 73.0).clamp(55.0, most)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Menu {
    Voice,
    Comp,
    Circuit,
    Echo,
    Space,
    Dirt,
    Amp,
    Cab,
    Mic,
    Motion,
}

impl Menu {
    /// Whether nothing stands in its place.
    fn is_empty(self, sound: &Patch) -> bool {
        match self {
            Self::Dirt => sound.dirt.kind == DirtKind::None,
            Self::Amp => sound.shape.amp == AmpKind::None,
            Self::Motion => sound.motion == MotionKind::None,
            _ => false,
        }
    }
}

/// A menu while it is open.
struct Open {
    menu: Menu,
    /// Nothing stood there when it opened, so there is nothing to take away. That stays so while somebody tries what
    /// could stand there, or the rows would move under their hands.
    empty: bool,
    /// Of the name of an instrument.
    typed: String,
    /// How many of them are left.
    found: usize,
}

impl Open {
    fn new(menu: Menu, empty: bool) -> Self {
        let typed = String::new();
        Self {
            menu,
            empty,
            typed,
            found: 0,
        }
    }

    /// How somebody gets on without a mouse.
    fn hint(&self, ctx: &Context) -> Option<String> {
        let to_find = match (self.menu, self.typed.is_empty(), self.found) {
            (Menu::Voice, false, 0) => return Some(NOT_FOUND.into()),
            (Menu::Voice, false, 1) => return Some("1 instrument".into()),
            (Menu::Voice, false, found) => return Some(format!("{found} instruments")),
            (Menu::Voice, true, _) => "Type a name to find an instrument. ",
            _ => "",
        };
        let focused = ctx.memory(|m| m.focused().is_some());
        let to_try = if focused {
            "Space tries one, Enter takes it."
        } else {
            ""
        };
        let hint = format!("{to_find}{to_try}");
        (!hint.is_empty()).then(|| hint.trim_end().into())
    }
}

const NOT_FOUND: &str = "No instrument is called that";

/// What the board remembers between frames.
#[derive(Default)]
pub struct Board {
    menu: Option<Open>,
    /// How to get on in the menu, for the line under the name of the sound.
    hint: Option<String>,
    /// The instruments to choose from: whether they are drums, and which.
    voices: Option<(bool, Rc<Vec<voices::Voice>>)>,
    /// The switches as they were in the last frame, and of which track and sound.
    seen: Option<(TrackId, String, Bypass)>,
    /// The footswitch that was pressed last, and when.
    pressed: Option<(usize, f64)>,
    /// The panel about the audio input, while it is open.
    input: Option<input::Panel>,
}

impl Board {
    /// Open the menu of the instrument or of the amplifier, for pictures.
    pub fn pretend_menu(&mut self, voices: bool) {
        let menu = if voices { Menu::Voice } else { Menu::Amp };
        self.menu = Some(Open::new(menu, false));
    }

    /// How to get on in the menu that was open in the last frame.
    pub fn hint(&self) -> Option<&str> {
        self.hint.as_deref()
    }

    /// Open the panel about the audio input, for pictures.
    pub fn pretend_input_panel(&mut self, studio: &mut Studio) {
        self.input = Some(input::Panel::open(studio));
    }

    /// Notice what a footswitch has changed, wherever it was pressed: on the screen, with a learned pedal or
    /// on the keyboard. Call it once a frame. Returns a few words like "Dirt off", or "No dirt in this sound".
    pub fn listen(&mut self, view: &SessionView, now: f64) -> Option<String> {
        let mut tracks = view.project.tracks.iter();
        let track = tracks.find(|t| Some(t.id) == view.armed)?;
        let is = (track.id, track.patch.id.clone(), track.patch.bypass);
        let was = self.seen.replace(is.clone())?;
        if (was.0, &was.1) != (is.0, &is.1) {
            return None;
        }
        let mut words = vec![];
        for (i, (name, _, switch)) in PEDALS.iter().enumerate() {
            if switch(&was.2) != switch(&is.2) {
                let way = if switch(&is.2) { "off" } else { "on" };
                words.push(if is_empty_place(&track.patch, i) {
                    nothing_there(i)
                } else {
                    format!("{name} {way}")
                });
                self.pressed = Some((i, now));
            }
        }
        (!words.is_empty()).then(|| words.join(", "))
    }

    /// All seven units side by side.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, studio: &mut Studio, track: &Track) {
        let places = Places::new(rect, theme::measures(ui.ctx()));
        let (look, step) = (places.look, places.step);
        let now = ui.input(|i| i.time);
        let pressed = self
            .pressed
            .filter(|(_, at)| (0.0..NEWS).contains(&(now - at)));
        if let Some((_, at)) = pressed {
            let left = (at + NEWS - now) as f32;
            ui.ctx().request_repaint_after_secs(left);
        }
        let line: Vec<(f32, Stop)> = (0..7)
            .map(|i| {
                let off = i > 0 && PEDALS[i - 1].2(&track.patch.bypass);
                let stop = match i {
                    0 => Stop::Source,
                    _ if is_empty_place(&track.patch, i - 1) => Stop::Empty,
                    _ if off => Stop::Off,
                    _ => Stop::On,
                };
                (unit::ring(places.units[i]).x, stop)
            })
            .collect();
        let words = Words::of(&track.patch, studio.catalog());
        let style = Style {
            head: head(look, places.units[0].height()),
            size: words.size(ui.painter(), &places),
        };
        let mut hand = Hand {
            ui,
            style,
            track: track.id,
            usual: original(studio, &track.patch).cloned(),
            sound: track.patch.clone(),
            pressed: pressed.map(|(i, _)| i),
            studio,
        };
        let [voice, leveler, dirt, amp, motion, echo, space] = places.units;
        let (mut menu, starts) = self.instrument(&mut hand, &words, voice, step);

        // Input gating precedes the leveler, so its control stays live during bypass.
        let about = about_of(&COMPS, &hand.sound.shape.comp);
        let tapped = hand.unit(leveler, 0, Some((words.comp, about)));
        menu = menu.or(tapped.head.then_some(Menu::Comp));
        let [gate, amount] = knobs(look, leveler, step);
        hand.knob(gate, Knob::new("Gate").says("Input gate"), true, |p| {
            Some(&mut p.shape.gate)
        });
        hand.knob(
            amount,
            Knob::new("Amount").says("Leveller amount"),
            tapped.on,
            |p| Some(&mut p.shape.squash),
        );

        if Menu::Dirt.is_empty(&hand.sound) {
            let tapped = unit::empty(hand.ui, dirt, style, "Dirt", words.dirt);
            menu = menu.or(tapped.then_some(Menu::Dirt));
        } else {
            let about = about_of(&DIRTS, &hand.sound.dirt.kind);
            let tapped = hand.unit(dirt, 1, Some((words.dirt, about)));
            menu = menu.or(tapped.head.then_some(Menu::Dirt));
            let [amount, tone] = knobs(look, dirt, step);
            let knob = Knob::new("Amount").says("Dirt amount");
            hand.knob(amount, knob, tapped.on, |p| Some(&mut p.dirt.amount));
            let knob = Knob::new("Tone").says("Dirt tone");
            hand.knob(tone, knob, tapped.on, |p| Some(&mut p.dirt.tone));
        }

        let amplifier = amplifier(&mut hand, &words, amp, step);
        menu = menu.or(amplifier.menu);

        if Menu::Motion.is_empty(&hand.sound) {
            let tapped = unit::empty(hand.ui, motion, style, "Motion", words.motion);
            menu = menu.or(tapped.then_some(Menu::Motion));
        } else {
            let about = about_of(&MOTIONS, &hand.sound.motion);
            let tapped = hand.unit(motion, 3, Some((words.motion, about)));
            menu = menu.or(tapped.head.then_some(Menu::Motion));
            let knob = Knob::new("Amount").says("Motion amount");
            hand.macro_knob(knobs::<1>(look, motion, step)[0], knob, tapped.on, MOTION);
        }

        let about = about_of(&ECHOES, &hand.sound.shape.echo_kind);
        let tapped = hand.unit(echo, 4, Some((words.echo, about)));
        menu = menu.or(tapped.head.then_some(Menu::Echo));
        let knob = Knob::new("Amount").says("Echo amount");
        hand.macro_knob(knobs::<1>(look, echo, step)[0], knob, tapped.on, ECHO);

        // The early room and the selected tank share one footswitch.
        let about = about_of(&SPACES, &hand.sound.shape.space_kind);
        let tapped = hand.unit(space, 5, Some((words.space, about)));
        menu = menu.or(tapped.head.then_some(Menu::Space));
        let on = tapped.on;
        let [reverb, room] = knobs(look, space, step);
        hand.macro_knob(reverb, Knob::new("Reverb"), on, SPACE);
        hand.knob(room, Knob::new("Room"), on, |p| Some(&mut p.shape.room));

        // The signal leaves the amplifier through its cabinet and the microphone, whose names stand in its way.
        let (painter, y) = (hand.ui.painter(), unit::ring(amp).y);
        let (before, after) = line.split_at(4);
        let cabinet = amp.left() + BESIDE_SWITCH - 10.0;
        signal(painter, y, before, starts, cabinet);
        let mut after = after.to_vec();
        after.insert(0, (0.0, Stop::Source));
        // It runs out of the window.
        let end = hand.ui.clip_rect().right();
        signal(painter, y, &after, amplifier.ends, end);

        if let Some(menu) = menu {
            self.menu = Some(Open::new(menu, menu.is_empty(&hand.sound)));
        }
        if let Some(open) = self.menu.take() {
            // The menu begins where the valves do. What stands at the foot of the amplifier has its own below that, and
            // higher up where there are so many kinds that only then all of them can be seen.
            let head = |unit: Rect| unit.with_max_y(unit.top() + style.head - 6.0);
            let [amp, circuit, cab, mic] = amplifier.parts;
            let screen = hand.ui.ctx().content_rect().bottom();
            let foot = |part: Rect, kinds: usize| {
                let all = screen - 60.0 * kinds.div_ceil(2) as f32 - 28.0;
                part.with_max_y(all.clamp(head(amp).bottom(), part.bottom()))
            };
            let anchor = match open.menu {
                Menu::Voice => head(voice),
                Menu::Comp => head(leveler),
                Menu::Dirt => head(dirt),
                Menu::Amp => head(amp),
                Menu::Circuit => head(circuit),
                Menu::Cab => foot(cab, CABS.len()),
                Menu::Mic => foot(mic, MICS.len()),
                Menu::Motion => head(motion),
                Menu::Echo => head(echo),
                Menu::Space => head(space),
            };
            self.choose(&mut hand, open, anchor);
        }
        let ctx = hand.ui.ctx();
        let hint = self.menu.as_ref().and_then(|open| open.hint(ctx));
        if self.hint != hint {
            self.hint = hint;
            ctx.request_repaint();
        }
    }

    /// What makes the sound. There is nothing to switch off, so the place of the footswitch lets it be heard. Also
    /// returns where the signal begins, after the words there.
    fn instrument(
        &mut self,
        hand: &mut Hand,
        words: &Words,
        rect: Rect,
        step: f32,
    ) -> (Option<Menu>, f32) {
        let voice = hand.sound.layers.first().map(|layer| &layer.voice);
        let about = voice.map(|voice| voices::about_of(voice, hand.studio.catalog()));
        let look = Look::Kind {
            name: "Instrument",
            with: words.with.as_deref(),
            kind: &words.voice,
            about: about.as_deref().unwrap_or_default(),
        };
        let live = matches!(voice, Some(VoiceParams::Live(_)));
        let foot = if live {
            Foot::Input(hand.studio.guitar_input())
        } else {
            Foot::Hear(hand.studio.demo_is_playing())
        };
        let tapped = unit::show(hand.ui, rect, hand.style, look, foot);
        let [first, second] = knobs(theme::measures(hand.ui.ctx()), rect, step);
        if live {
            // The amplifier has a knob that is called Gain.
            let knob = Knob::new("Input").says("Input gain").range(-24.0..=36.0);
            hand.knob(first, knob.origin(0.0).words(decibels), true, |p| {
                live_of(p).map(|live| &mut live.gain_db)
            });
            hand.knob(second, Knob::new("Gate"), true, |p| {
                live_of(p).map(|live| &mut live.gate)
            });
        } else {
            hand.macro_knob(first, Knob::new("Tone"), true, TONE);
            hand.macro_knob(second, Knob::new("Sustain"), true, SUSTAIN);
        }
        if tapped.foot && live {
            self.input = Some(input::Panel::open(hand.studio));
        }
        if let Some(panel) = &mut self.input {
            // Right below the name, which needs one line: in a low window every pixel counts.
            let head = rect.with_max_y(rect.top() + 40.0);
            if !live || panel.show(hand.ui.ctx(), head, hand.studio) {
                self.input = None;
            }
        }
        if tapped.foot && !live {
            if hand.studio.demo_is_playing() {
                hand.studio.stop_demo();
            } else {
                hand.studio.play_demo();
            }
        }
        (tapped.head.then_some(Menu::Voice), tapped.starts)
    }

    /// A menu with everything that can stand in this place, each with a line about it. It closes with the answer, unless
    /// that came from the space bar: so the keys try one after the other, and Enter takes the one that is right.
    fn choose(&mut self, hand: &mut Hand, mut open: Open, anchor: Rect) {
        let choice = match open.menu {
            Menu::Comp => hand.pick(
                &open,
                anchor,
                &COMPS,
                |p| &mut p.shape.comp,
                |p| {
                    p.bypass.leveler = false;
                    if p.shape.squash < 0.05 {
                        p.shape.squash = HEARD;
                    }
                },
            ),
            Menu::Circuit => hand.pick(
                &open,
                anchor,
                &AMP_MODS,
                |p| &mut p.shape.amp_mod,
                |p| p.bypass.amp = false,
            ),
            Menu::Echo => hand.pick(
                &open,
                anchor,
                &ECHOES,
                |p| &mut p.shape.echo_kind,
                |p| {
                    p.bypass.echo = false;
                    if p.macros[ECHO as usize] < 0.05 {
                        p.macros[ECHO as usize] = HEARD;
                    }
                },
            ),
            Menu::Space => hand.pick(
                &open,
                anchor,
                &SPACES,
                |p| &mut p.shape.space_kind,
                |p| {
                    p.bypass.space = false;
                    if p.macros[SPACE as usize] < 0.05 {
                        p.macros[SPACE as usize] = HEARD;
                    }
                },
            ),
            Menu::Dirt => hand.pick(
                &open,
                anchor,
                &DIRTS,
                |p| &mut p.dirt.kind,
                |p| p.bypass.dirt = false,
            ),
            Menu::Amp => hand.pick(
                &open,
                anchor,
                &AMPS,
                |p| &mut p.shape.amp,
                |p| p.bypass.amp = false,
            ),
            Menu::Cab => hand.pick(
                &open,
                anchor,
                &CABS,
                |p| &mut p.shape.cab,
                |p| p.bypass.amp = false,
            ),
            Menu::Mic => hand.pick(
                &open,
                anchor,
                &MICS,
                |p| &mut p.shape.mic,
                |p| p.bypass.amp = false,
            ),
            Menu::Motion => hand.pick(
                &open,
                anchor,
                &MOTIONS,
                |p| &mut p.motion,
                |p| {
                    p.bypass.motion = false;
                    let amount = &mut p.macros[MOTION as usize];
                    if *amount < 0.05 {
                        *amount = HEARD;
                    }
                },
            ),
            Menu::Voice => self.pick_instrument(hand, &mut open, anchor),
        };
        let tried = || hand.ui.input(|i| i.key_pressed(Key::Space));
        if choice == Choice::Open || matches!(choice, Choice::Picked(_)) && tried() {
            self.menu = Some(open);
        }
    }

    /// The menu of the instruments, which are more than somebody reads through. Typing leaves those whose name has the
    /// letters in it.
    fn pick_instrument(&mut self, hand: &mut Hand, open: &mut Open, anchor: Rect) -> Choice {
        let drums = hand.sound.category == Category::Drums;
        let there = self.voices.take().filter(|(is, _)| *is == drums);
        let make = || Rc::new(voices::choices(hand.studio.catalog(), drums));
        let all = there.map_or_else(make, |(_, all)| all);
        self.voices = Some((drums, all.clone()));

        let ctx = hand.ui.ctx();
        claim_letters(ctx);
        if type_a_name(ctx, &mut open.typed) {
            // The first one that is left is the one that Enter takes.
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
                m.move_focus(FocusDirection::Next);
            });
        }
        let typed = open.typed.trim().to_lowercase();
        let fits = |v: &&voices::Voice| v.name.to_lowercase().contains(&typed);
        let left: Vec<&voices::Voice> = all.iter().filter(fits).collect();
        open.found = left.len();
        let catalog = hand.studio.catalog();
        let on = left.iter().position(|v| v.plays(&hand.sound, catalog));
        let heading = format!("Names with “{}”", open.typed.trim());
        let mut items: Vec<Item> = vec![];
        for (i, v) in left.iter().enumerate() {
            let group = if typed.is_empty() {
                v.family.heading()
            } else {
                &heading
            };
            let item = Item::new(&v.name).detail(&v.about);
            items.push(item.checked(on == Some(i)).group(group));
        }
        if items.is_empty() {
            items.push(Item::new(NOT_FOUND).enabled(false).group(&heading));
        }
        let choice = choices(ctx, open.menu, anchor, &items);
        if let Choice::Picked(i) = choice {
            if on != Some(i) {
                hand.step(|sound| left[i].put_into(sound));
            }
        }
        choice
    }
}

/// What is typed while the instruments are listed belongs to the name of one. True when that has changed.
fn type_a_name(ctx: &Context, typed: &mut String) -> bool {
    let before = typed.clone();
    ctx.input_mut(|i| {
        i.events.retain(|event| match event {
            Event::Text(letters) if !(typed.is_empty() && letters.trim().is_empty()) => {
                typed.push_str(letters);
                false
            }
            Event::Key {
                key: Key::Backspace,
                pressed: true,
                ..
            } => {
                typed.pop();
                false
            }
            // Between two words it is a letter like any other.
            Event::Key {
                key: Key::Space, ..
            } => typed.is_empty(),
            _ => true,
        });
    });
    *typed != before
}

/// Echo and space stand after the amplifier or before it, in the line above the board: that is about both of them.
pub fn route(ui: &Ui, rect: Rect, studio: &mut Studio, track: &Track) {
    const NAME: &str = "Echo and space";
    let (at, from) = (rect.left_center(), Align2::LEFT_CENTER);
    let font = theme::text(size::SMALL);
    let name = line(ui.painter(), at, from, NAME, &font, theme::QUIET, 200.0);
    aloud(ui, name, "route", Role::Label, NAME);
    let start = pos2(name.right() + 24.0, at.y);
    let first = track.patch.shape.pre_echo;
    let ways = Ways::new(
        "route",
        &["After the amp", "Before the amp"],
        usize::from(first),
    );
    let ways = ways.fitted(ui, rect.right() - start.x);
    if let Some(way) = ways.at(ui, start) {
        step(studio, track.id, |sound| sound.shape.pre_echo = way == 1);
    }
}

/// What the unit in the middle has to tell.
struct Amplifier {
    menu: Option<Menu>,
    /// Where its menus open: the amplifier, its circuit, the cabinet and the microphone.
    parts: [Rect; 4],
    /// Where the signal goes on, behind the microphone.
    ends: f32,
}

/// The unit in the middle. At its head stand the amplifier and its circuit, the valves beside the knobs, and at its foot
/// the cabinet and the microphone, in the order that the signal takes.
fn amplifier(hand: &mut Hand, words: &Words, rect: Rect, step: f32) -> Amplifier {
    let look = theme::measures(hand.ui.ctx());
    let tapped = hand.unit(rect, 2, None);
    let (head, size) = (hand.style.head, hand.style.size);
    let shape = hand.sound.shape;
    let painter = hand.ui.painter().clone();
    let ink = if tapped.on {
        theme::IVORY
    } else {
        theme::QUIET
    };
    let across = |left: f32, right: f32, of: Rect| of.with_min_x(left).with_max_x(right);
    let (left, right) = (rect.left() - AROUND, rect.right() + AROUND);
    let mut menu = None;

    let top = unit::below_the_top(rect);
    let middle = rect.left() + circuit_at(step);
    let high = rect.with_max_y(rect.top() + head);
    let (ends, space) = match words.circuit {
        Some(_) => (middle - 2.0 * APART, room_of_amp(step)),
        None => (right, room(rect.width())),
    };
    let amp = Part {
        around: across(left, ends, high),
        at: top,
        name: "Amp",
        quiet: "Amp",
        says: "Amp",
        kind: words.amp,
        written: &Name::new(&painter, words.amp, size, space, 1),
        ink,
        about: if shape.amp == AmpKind::None {
            ""
        } else {
            about_of(&AMPS, &shape.amp)
        },
    };
    if amp.show(hand.ui) {
        menu = Some(Menu::Amp);
    }
    if let Some(circuit) = words.circuit {
        let part = Part {
            around: across(middle - APART, right, high),
            at: pos2(middle, top.y),
            name: "Mod",
            quiet: "Mod",
            says: "Mod",
            kind: circuit,
            written: &Name::new(&painter, circuit, size, room(rect.right() - middle), 1),
            about: about_of(&AMP_MODS, &shape.amp_mod),
            ..amp
        };
        if part.show(hand.ui) {
            menu = Some(Menu::Circuit);
        }
    }

    let beside = VALVES * step;
    let window = Rect::from_min_max(
        pos2(rect.left(), rect.top() + head + 4.0),
        pos2(rect.left() + beside, rect.bottom() - FOOT - 3.0),
    );
    if shape.amp == AmpKind::None {
        valves::paint_empty(&painter, window);
    } else {
        let gain = hand.sound.macros[DRIVE as usize];
        valves::paint(&painter, window, valves::heat(gain, tapped.on));
    }
    let [gain, bass, mid, treble] = knobs(look, rect.with_min_x(rect.left() + beside), step);
    hand.macro_knob(gain, Knob::new("Gain"), tapped.on, DRIVE);
    let band = |name| Knob::new(name).range(-1.0..=1.0).origin(0.0).words(boost);
    hand.knob(bass, band("Bass"), tapped.on, |p| Some(&mut p.shape.low));
    hand.knob(mid, band("Middle"), tapped.on, |p| Some(&mut p.shape.mid));
    hand.knob(treble, band("Treble"), tapped.on, |p| {
        Some(&mut p.shape.high)
    });

    let pair = Pair::new(&painter, words, size, rect.x_range());
    let low = rect.with_min_y(rect.bottom() - FOOT);
    let (cab, mic) = (
        rect.left() + BESIDE_SWITCH,
        pair.mic_at(rect.x_range(), middle),
    );
    // Both lines of names begin at the same height, and the taller one stands in the middle beside the ring.
    let y = unit::ring(rect).y - pair.cab.deep().max(pair.mic.deep()) / 2.0 - 0.5;
    let cabinet = Part {
        around: across(cab - APART, mic - 2.0 * APART, low),
        at: pos2(cab, y),
        name: "Cab",
        quiet: "Cab",
        says: "Cab",
        kind: words.cab,
        written: &pair.cab,
        about: about_of(&CABS, &shape.cab),
        ..amp
    };
    if cabinet.show(hand.ui) {
        menu = Some(Menu::Cab);
    }
    let microphone = Part {
        around: across(mic - APART, right, low),
        at: pos2(mic, y),
        name: "Mic",
        quiet: "Mic",
        says: "Mic",
        kind: words.mic,
        written: &pair.mic,
        ink: if words.idle.is_some() {
            theme::QUIET
        } else {
            ink
        },
        about: words.idle.unwrap_or(about_of(&MICS, &shape.mic)),
    };
    if microphone.show(hand.ui) {
        menu = Some(Menu::Mic);
    }
    Amplifier {
        menu,
        parts: [
            amp.around.with_min_x(rect.left()),
            high.with_min_x(middle),
            cabinet.around.with_min_x(cab),
            microphone.around.with_min_x(mic),
        ],
        ends: mic + pair.mic.wide + SIGN + 20.0,
    }
}

/// Cells for the knobs of a unit, between its head and its footswitch. The first ring begins where the name does.
fn knobs<const N: usize>(look: &Measures, unit: Rect, step: f32) -> [Rect; N] {
    let top = unit.top() + head(look, unit.height());
    let bottom = unit.bottom() - FOOT;
    let left = unit.left() + look.knob + 1.0 - step / 2.0;
    std::array::from_fn(|i| {
        let corner = pos2(left + step * i as f32, top);
        Rect::from_min_size(corner, vec2(step, bottom - top))
    })
}

/// "+6 dB" for a tone band at a half.
fn boost(value: f32) -> String {
    decibels(value * 12.0)
}

fn decibels(db: f32) -> String {
    let db = db.round() as i32;
    let sign = match db {
        1.. => "+",
        0 => "",
        _ => "\u{2212}",
    };
    format!("{sign}{} dB", db.abs())
}

/// The settings of the audio input, in a sound that is made of it.
fn live_of(sound: &mut Patch) -> Option<&mut LiveParams> {
    match &mut sound.layers.first_mut()?.voice {
        VoiceParams::Live(live) => Some(live),
        _ => None,
    }
}

// ---------------------------------------------------------------- where everything goes

struct Places {
    look: &'static Measures,
    units: [Rect; 7],
    /// Width of a column.
    step: f32,
}

impl Places {
    fn new(rect: Rect, look: &'static Measures) -> Self {
        let gap = if rect.width() < 1250.0 { 26.0 } else { 40.0 };
        // Two lines of a name and the knobs come first, then a little air.
        let high = rect.height();
        let high = (high - 6.0).max(high.min(202.0)).min(HIGHEST);
        // What is left over goes above, where the name is.
        let top = rect.bottom() - high - (rect.height() - high) * 0.4;
        let step = (rect.width() - gap * 6.0) / COLUMNS.iter().sum::<f32>();
        let mut left = rect.left();
        let units = COLUMNS.map(|columns| {
            let unit = Rect::from_min_size(pos2(left, top), vec2(columns * step, high));
            left = unit.right() + gap;
            unit
        });
        Self { look, units, step }
    }
}

// ---------------------------------------------------------------- changing the sound

/// Change the sound as it is now: another finger may have changed something else in this frame.
fn change(studio: &mut Studio, track: TrackId, edit: impl FnOnce(&mut Patch)) {
    let mut tracks = studio.view().project.tracks.iter();
    let Some(mut patch) = tracks.find(|t| t.id == track).map(|t| t.patch.clone()) else {
        return;
    };
    edit(&mut patch);
    studio.dispatch(Action::SetSound { track, patch });
}

/// Exchange something: a step of its own to undo.
fn step(studio: &mut Studio, track: TrackId, edit: impl FnOnce(&mut Patch)) {
    studio.dispatch(Action::EndGesture);
    change(studio, track, edit);
    studio.dispatch(Action::EndGesture);
}

/// What the units draw with and change.
struct Hand<'a> {
    ui: &'a mut Ui,
    studio: &'a mut Studio,
    style: Style,
    track: TrackId,
    /// As it was at the beginning of the frame.
    sound: Patch,
    /// As its maker left it.
    usual: Option<Patch>,
    pressed: Option<usize>,
}

struct Tapped {
    on: bool,
    head: bool,
}

impl Hand<'_> {
    /// A unit with a footswitch, which is one of [`PEDALS`], with what stands there and what that does. The caller draws
    /// the head of one without.
    fn unit(&mut self, rect: Rect, pedal: usize, kind: Option<(&str, &str)>) -> Tapped {
        let (name, command, switch) = PEDALS[pedal];
        let look = kind.map_or(Look::Custom, |(kind, about)| Look::Kind {
            name,
            with: None,
            kind,
            about,
        });
        let on = !switch(&self.sound.bypass);
        let foot = Foot::Switch {
            name,
            on,
            key: pedal + 1,
            fresh: self.pressed == Some(pedal),
        };
        let tapped = unit::show(self.ui, rect, self.style, look, foot);
        if tapped.foot {
            self.studio.dispatch(Action::RunRemote { command });
        }
        Tapped {
            on,
            head: tapped.head,
        }
    }

    /// A knob for one of the six macros.
    fn macro_knob(&mut self, rect: Rect, knob: Knob, on: bool, index: u8) {
        let i = usize::from(index);
        let mut value = self.sound.macros[i];
        let usual = self.usual.as_ref().map(|p| p.macros[i]);
        let drag = knob.usual(usual).dim(!on).at(self.ui, rect, &mut value);
        if drag.changed {
            let track = self.track;
            self.studio.dispatch(Action::SetMacro {
                track,
                index,
                value,
            });
        }
        if drag.ended {
            self.studio.dispatch(Action::EndGesture);
        }
    }

    /// A knob for any other number, as long as the sound has it.
    fn knob(&mut self, rect: Rect, knob: Knob, on: bool, part: fn(&mut Patch) -> Option<&mut f32>) {
        let Some(mut value) = part(&mut self.sound).copied() else {
            return;
        };
        let usual = self.usual.as_mut().and_then(part).copied();
        let drag = knob.usual(usual).dim(!on).at(self.ui, rect, &mut value);
        if drag.changed {
            change(self.studio, self.track, |sound| {
                if let Some(it) = part(sound) {
                    *it = value;
                }
            });
        }
        if drag.ended {
            self.studio.dispatch(Action::EndGesture);
        }
    }

    /// Exchange something: a step of its own to undo.
    fn step(&mut self, edit: impl FnOnce(&mut Patch)) {
        step(self.studio, self.track, edit);
    }

    /// The menu of a place. Whoever picks a fuzz wants to hear it, so `then` also switches it on.
    fn pick<T: Copy + PartialEq>(
        &mut self,
        open: &Open,
        anchor: Rect,
        kinds: &[Kind<T>],
        part: fn(&mut Patch) -> &mut T,
        then: fn(&mut Patch),
    ) -> Choice {
        let now = *part(&mut self.sound);
        // The first one is the empty place.
        let kinds = &kinds[usize::from(open.empty)..];
        let items: Vec<Item> = kinds
            .iter()
            .map(|k| {
                let item = Item::new(k.name).detail(k.about).group(k.group);
                item.checked(k.value == now)
            })
            .collect();
        let choice = choices(self.ui.ctx(), open.menu, anchor, &items);
        if let Choice::Picked(i) = choice {
            let value = kinds[i].value;
            if value != now {
                self.step(|sound| {
                    *part(sound) = value;
                    then(sound);
                });
            }
        }
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_fits_on_the_smallest_screen() {
        for (look, wide, high) in [
            (&theme::NARROW, 1076.0, 186.0),
            (&theme::NARROW, 1116.0, 212.0),
            (&theme::WIDE, 1008.0, 240.0),
            (&theme::WIDE, 1448.0, 262.0),
        ] {
            let rect = Rect::from_min_size(pos2(48.0, 200.0), vec2(wide, high));
            let places = Places::new(rect, look);
            let step = places.step;
            assert!((places.units[6].right() - rect.right()).abs() < 0.1);
            assert!(places.units[0].top() >= rect.top());
            for pair in places.units.windows(2) {
                assert!(pair[1].left() - pair[0].right() >= 26.0 - 0.1);
            }
            let [_, leveler, dirt, amp, ..] = places.units;
            let beside_valves = amp.with_min_x(amp.left() + VALVES * step);
            let cells = knobs::<4>(look, beside_valves, step);
            for cell in cells
                .into_iter()
                .chain(knobs::<2>(look, dirt, step))
                .chain(knobs::<2>(look, leveler, step))
            {
                let (w, h) = (cell.width(), cell.height());
                assert!(w >= size::TOUCH && h >= 64.0, "{wide}: {w} x {h}");
                assert!(w >= 2.0 * look.knob, "{wide}: the ring needs {w}");
            }
        }
    }

    #[test]
    fn boosts_are_told_in_decibels() {
        assert_eq!(boost(0.5), "+6 dB");
        assert_eq!(boost(0.0), "0 dB");
        assert_eq!(boost(-1.0), "\u{2212}12 dB");
    }

    #[test]
    fn what_a_pedal_did_is_told_once() {
        let mut session = rh_session::Session::new();
        let mut board = Board::default();
        assert_eq!(board.listen(session.view(), 0.0), None);
        let track = session.view().armed.unwrap();
        let mut patch = session.view().project.tracks[0].patch.clone();
        assert_eq!(patch.dirt.kind, DirtKind::None, "in the first sound");
        let press = |session: &mut rh_session::Session, command| {
            let _ = session.dispatch(Action::RunRemote { command });
        };
        press(&mut session, RemoteCommand::Stomp2);
        let words = board.listen(session.view(), 0.5);
        assert_eq!(words.as_deref(), Some("No dirt in this sound"));
        press(&mut session, RemoteCommand::Stomp2);
        let words = board.listen(session.view(), 0.6);
        assert_eq!(words.as_deref(), Some("No dirt in this sound"));

        patch.dirt.kind = DirtKind::Fuzz;
        let _ = session.dispatch(Action::SetSound { track, patch });
        assert_eq!(board.listen(session.view(), 0.7), None);
        press(&mut session, RemoteCommand::Stomp2);
        let words = board.listen(session.view(), 1.0);
        assert_eq!(words.as_deref(), Some("Dirt off"));
        assert_eq!(board.pressed, Some((1, 1.0)));
        assert_eq!(board.listen(session.view(), 1.1), None);
        press(&mut session, RemoteCommand::Stomp2);
        press(&mut session, RemoteCommand::Stomp6);
        let words = board.listen(session.view(), 2.0);
        assert_eq!(words.as_deref(), Some("Dirt on, Space off"));
        // Another sound with other switches is nobody's foot.
        let preset = "nylon-evening".into();
        let _ = session.dispatch(Action::SetPreset { track, preset });
        assert_eq!(board.listen(session.view(), 3.0), None);
    }
}
