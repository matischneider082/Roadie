//! The pedalboard: the current sound as a row of units a guitarist knows, in the order the signal takes.
//!
//! ```text
//! Instrument - Leveller - Dirt - Amp - Motion - Echo - Space
//! ```
//!
//! | file | |
//! |---|---|
//! | `unit.rs` | how a unit looks: its head, its footswitch, an empty place |
//! | `kinds.rs` | what can stand in a place, in words |
//! | `voices.rs` | the instruments |
//! | `input.rs` | the audio input, for the player's real guitar |
//! | `valves.rs` | the light of the amplifier |
//!
//! Everything a unit shows is a part of the track's [`Patch`]. The knobs that are also sliders beside the
//! sounds (Tone, Gain as Drive, Motion, Echo, Reverb as Space, Sustain) are the same six values here.

pub mod input;
mod kinds;
mod unit;
mod valves;
mod voices;

use crate::{
    studio::Studio,
    theme::{self, Measures},
    ui::{
        play::original,
        widgets::{choices, signal, Choice, Item, Knob, Stop},
    },
};
use eframe::egui::{pos2, vec2, Rect, Ui};
use kinds::{Kind, AMPS, AMP_MODS, CABS, COMPS, DIRTS, ECHOES, MICS, MOTIONS, SPACES};
use rh_model::*;
use std::rc::Rc;
use unit::{Foot, Look};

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

/// How many columns a unit takes: one for each of its knobs. The amplifier has its valves beside them, and the names of
/// the motions are longer than their knob is wide.
const COLUMNS: [f32; 7] = [2.0, 2.0, 2.0, 4.0 + VALVES, 1.25, 1.5, 2.0];
/// Columns that the valves take.
const VALVES: f32 = 1.0;
/// Of the part with the name and of the part with the footswitch.
const HEAD: f32 = 48.0;
const FOOT: f32 = 64.0;
/// Higher ones would only spread their parts.
const HIGHEST: f32 = 246.0;
/// For so many seconds the last footswitch that was pressed stands out.
const NEWS: f64 = 0.7;
/// Somebody who puts an effect there wants to hear it, so it does not start at nothing.
const HEARD: f32 = 0.4;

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

/// What the board remembers between frames.
#[derive(Default)]
pub struct Board {
    menu: Option<Menu>,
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
        self.menu = Some(if voices { Menu::Voice } else { Menu::Amp });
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
                    format!("No {} in this sound", name.to_lowercase())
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
        let y = unit::ring(places.units[0]).y;
        let mut hand = Hand {
            ui,
            track: track.id,
            usual: original(studio, &track.patch).cloned(),
            sound: track.patch.clone(),
            pressed: pressed.map(|(i, _)| i),
            studio,
        };
        let (look, step) = (places.look, places.step);
        let [voice, leveler, dirt, amp, motion, echo, space] = places.units;
        let (mut menu, starts) = self.instrument(&mut hand, voice, step);
        // It runs out of the window.
        let end = hand.ui.clip_rect().right();
        signal(hand.ui.painter(), y, &line, starts, end);

        // Input gating precedes the leveler, so its control stays live during bypass.
        let comp = kinds::name_of(&COMPS, &hand.sound.shape.comp);
        let tapped = hand.unit(leveler, 0, Look::Kind("Leveller", comp));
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

        if hand.sound.dirt.kind == DirtKind::None {
            menu = menu.or(unit::empty(hand.ui, dirt, "Dirt", "Add dirt").then_some(Menu::Dirt));
        } else {
            let name = kinds::name_of(&DIRTS, &hand.sound.dirt.kind);
            let tapped = hand.unit(dirt, 1, Look::Kind("Dirt", name));
            menu = menu.or(tapped.head.then_some(Menu::Dirt));
            let [amount, tone] = knobs(look, dirt, step);
            let knob = Knob::new("Amount").says("Dirt amount");
            hand.knob(amount, knob, tapped.on, |p| Some(&mut p.dirt.amount));
            let knob = Knob::new("Tone").says("Dirt tone");
            hand.knob(tone, knob, tapped.on, |p| Some(&mut p.dirt.tone));
        }

        let (amp_menu, amp_anchors) = amplifier(&mut hand, look, amp, step);
        menu = menu.or(amp_menu);

        if hand.sound.motion == MotionKind::None {
            menu = menu
                .or(unit::empty(hand.ui, motion, "Motion", "Add motion").then_some(Menu::Motion));
        } else {
            let name = kinds::name_of(&MOTIONS, &hand.sound.motion);
            let tapped = hand.unit(motion, 3, Look::Kind("Motion", name));
            menu = menu.or(tapped.head.then_some(Menu::Motion));
            let knob = Knob::new("Amount").says("Motion amount");
            hand.macro_knob(knobs::<1>(look, motion, step)[0], knob, tapped.on, MOTION);
        }

        // Put the shared route switch beside the echo knob, clear of the footswitch.
        let name = kinds::name_of(&ECHOES, &hand.sound.shape.echo_kind);
        let tapped = hand.unit(echo, 4, Look::Kind("Echo", name));
        menu = menu.or(tapped.head.then_some(Menu::Echo));
        let on = tapped.on;
        let route = Rect::from_min_size(
            pos2(echo.left() + step, echo.center().y - FOOT * 0.5),
            vec2(theme::size::TOUCH, HEAD),
        );
        let order = if hand.sound.shape.pre_echo {
            "Pre"
        } else {
            "Post"
        };
        if unit::sub_kind(hand.ui, route, "FX", order, true) {
            hand.step(|p| p.shape.pre_echo = !p.shape.pre_echo);
        }
        let knob = Knob::new("Amount").says("Echo amount");
        hand.macro_knob(knobs::<1>(look, echo, step)[0], knob, on, ECHO);

        // The early room and the selected tank share one footswitch.
        let name = kinds::name_of(&SPACES, &hand.sound.shape.space_kind);
        let tapped = hand.unit(space, 5, Look::Kind("Space", name));
        menu = menu.or(tapped.head.then_some(Menu::Space));
        let on = tapped.on;
        let [reverb, room] = knobs(look, space, step);
        hand.macro_knob(reverb, Knob::new("Reverb"), on, SPACE);
        hand.knob(room, Knob::new("Room"), on, |p| Some(&mut p.shape.room));

        if menu.is_some() {
            self.menu = menu;
        }
        if let Some(open) = self.menu {
            let anchor = match open {
                Menu::Voice => voice,
                Menu::Comp => leveler,
                Menu::Circuit => amp_anchors[3],
                Menu::Echo => echo,
                Menu::Space => space,
                Menu::Dirt => dirt,
                Menu::Amp => amp_anchors[0],
                Menu::Cab => amp_anchors[1],
                Menu::Mic => amp_anchors[2],
                Menu::Motion => motion,
            };
            // The menu begins where the valves do.
            let anchor = anchor.with_max_y(anchor.top() + HEAD - 6.0);
            self.choose(&mut hand, open, anchor);
        }
    }

    /// What makes the sound. There is nothing to switch off, so the place of the footswitch lets it be heard. Also
    /// returns where the signal begins, after the words there.
    fn instrument(&mut self, hand: &mut Hand, rect: Rect, step: f32) -> (Option<Menu>, f32) {
        let catalog = hand.studio.catalog();
        let layers = &hand.sound.layers;
        let name = layers.first().map(|l| voices::name_of(&l.voice, catalog));
        let name = name.unwrap_or_default();
        let second = layers.get(1).map(|l| voices::name_of(&l.voice, catalog));
        // Twice the same instrument is still one to the player.
        let look = match second.as_ref().filter(|second| **second != name) {
            Some(second) => Look::Both("Instrument", &name, second),
            None => Look::Kind("Instrument", &name),
        };
        let live = matches!(layers.first(), Some(l) if matches!(l.voice, VoiceParams::Live(_)));
        let foot = if live {
            Foot::Input(hand.studio.guitar_input())
        } else {
            Foot::Hear(hand.studio.demo_is_playing())
        };
        let tapped = unit::show(hand.ui, rect, look, foot);
        let [first, second] = knobs(theme::measures(hand.ui.ctx()), rect, step);
        if live {
            let knob = Knob::new("Gain").says("Input gain").range(-24.0..=36.0);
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
            if !live || panel.show(hand.ui.ctx(), rect, hand.studio) {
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

    /// A menu with everything that can stand in this place, each with a line about it.
    fn choose(&mut self, hand: &mut Hand, menu: Menu, anchor: Rect) {
        let choice = match menu {
            Menu::Comp => hand.pick(
                menu,
                anchor,
                &COMPS,
                false,
                |p| &mut p.shape.comp,
                |p| {
                    p.bypass.leveler = false;
                    if p.shape.squash < 0.05 {
                        p.shape.squash = HEARD;
                    }
                },
            ),
            Menu::Circuit => hand.pick(
                menu,
                anchor,
                &AMP_MODS,
                false,
                |p| &mut p.shape.amp_mod,
                |p| p.bypass.amp = false,
            ),
            Menu::Echo => hand.pick(
                menu,
                anchor,
                &ECHOES,
                false,
                |p| &mut p.shape.echo_kind,
                |p| {
                    p.bypass.echo = false;
                    if p.macros[ECHO as usize] < 0.05 {
                        p.macros[ECHO as usize] = HEARD;
                    }
                },
            ),
            Menu::Space => hand.pick(
                menu,
                anchor,
                &SPACES,
                false,
                |p| &mut p.shape.space_kind,
                |p| {
                    p.bypass.space = false;
                    if p.macros[SPACE as usize] < 0.05 {
                        p.macros[SPACE as usize] = HEARD;
                    }
                },
            ),
            Menu::Dirt => hand.pick(
                menu,
                anchor,
                &DIRTS,
                true,
                |p| &mut p.dirt.kind,
                |p| {
                    p.bypass.dirt = false;
                },
            ),
            Menu::Amp => hand.pick(
                menu,
                anchor,
                &AMPS,
                true,
                |p| &mut p.shape.amp,
                |p| {
                    p.bypass.amp = false;
                },
            ),
            Menu::Cab => hand.pick(
                menu,
                anchor,
                &CABS,
                false,
                |p| &mut p.shape.cab,
                |p| {
                    p.bypass.amp = false;
                },
            ),
            Menu::Mic => hand.pick(
                menu,
                anchor,
                &MICS,
                false,
                |p| &mut p.shape.mic,
                |p| {
                    p.bypass.amp = false;
                },
            ),
            Menu::Motion => hand.pick(
                menu,
                anchor,
                &MOTIONS,
                true,
                |p| &mut p.motion,
                |p| {
                    p.bypass.motion = false;
                    let amount = &mut p.macros[MOTION as usize];
                    if *amount < 0.05 {
                        *amount = HEARD;
                    }
                },
            ),
            Menu::Voice => {
                let drums = hand.sound.category == Category::Drums;
                let there = self.voices.take().filter(|(is, _)| *is == drums);
                let make = || Rc::new(voices::choices(hand.studio.catalog(), drums));
                let all = there.map_or_else(make, |(_, all)| all);
                self.voices = Some((drums, all.clone()));
                let catalog = hand.studio.catalog();
                let item = |v: &voices::Voice| v.plays(&hand.sound, catalog);
                let on = all.iter().position(item);
                let items: Vec<Item> = all
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let item = Item::new(&v.name).detail(&v.about);
                        item.checked(on == Some(i)).group(v.family.heading())
                    })
                    .collect();
                let choice = choices(hand.ui.ctx(), menu, anchor, &items);
                if let Choice::Picked(i) = choice {
                    if on != Some(i) {
                        hand.step(|sound| all[i].put_into(sound));
                    }
                }
                choice
            }
        };
        if choice != Choice::Open {
            self.menu = None;
        }
    }
}

/// The unit in the middle, whose valves stand under its head, cab, and mic pickers before the knobs.
/// Returns the tapped header menu (if any) and the four picker anchors.
fn amplifier(hand: &mut Hand, look: &Measures, rect: Rect, step: f32) -> (Option<Menu>, [Rect; 4]) {
    let kind = hand.sound.shape.amp;
    let cab = hand.sound.shape.cab;
    let mic = hand.sound.shape.mic;
    let none = kind == AmpKind::None;
    let name = if none {
        "Add an amp"
    } else {
        kinds::name_of(&AMPS, &kind)
    };
    let cab_name = kinds::name_of(&CABS, &cab);
    let mic_name = kinds::name_of(&MICS, &mic);
    let beside = VALVES * step;
    let tapped = hand.unit(rect, 2, Look::Custom);

    // Give each picker its own target so dialing the circuit never changes the cabinet.
    let head = rect.with_max_y(rect.top() + HEAD);
    let gap = 4.0;
    let usable = head.width() - 3.0 * gap;
    let w_amp = usable * 0.29;
    let w_cab = usable * 0.26;
    let w_mic = usable * 0.23;
    let amp_rect = Rect::from_min_size(head.min, vec2(w_amp, HEAD));
    let cab_rect = Rect::from_min_size(pos2(amp_rect.right() + gap, head.top()), vec2(w_cab, HEAD));
    let mic_rect = Rect::from_min_size(pos2(cab_rect.right() + gap, head.top()), vec2(w_mic, HEAD));

    let circuit_rect = head.with_min_x(mic_rect.right() + gap);
    let circuit = kinds::name_of(&AMP_MODS, &hand.sound.shape.amp_mod);
    // Direct cabs and clean adapters retain their selected settings without processing them.
    let mic_active = tapped.on && rh_dsp::fx::cab::resolve_cab(kind, cab) != CabKind::Direct;
    let mut open = None;
    if !matches!(kind, AmpKind::None | AmpKind::Tape)
        && unit::sub_kind(hand.ui, circuit_rect, "Mod", circuit, tapped.on)
    {
        open = Some(Menu::Circuit);
    }
    if unit::sub_kind(hand.ui, amp_rect, "Amp", name, tapped.on) {
        open = Some(Menu::Amp);
    }
    if unit::sub_kind(hand.ui, cab_rect, "Cab", cab_name, tapped.on) {
        open = Some(Menu::Cab);
    }
    if unit::sub_kind(hand.ui, mic_rect, "Mic", mic_name, mic_active) {
        open = Some(Menu::Mic);
    }

    let window = Rect::from_min_max(
        pos2(rect.left(), rect.top() + HEAD + 4.0),
        pos2(rect.left() + beside, rect.bottom() - FOOT - 3.0),
    );
    if none {
        valves::paint_empty(hand.ui.painter(), window);
    } else {
        let gain = hand.sound.macros[DRIVE as usize];
        valves::paint(hand.ui.painter(), window, valves::heat(gain, tapped.on));
    }
    let [gain, bass, middle, treble] = knobs(look, rect.with_min_x(rect.left() + beside), step);
    hand.macro_knob(gain, Knob::new("Gain"), tapped.on, DRIVE);
    let band = |name| Knob::new(name).range(-1.0..=1.0).origin(0.0).words(boost);
    hand.knob(bass, band("Bass"), tapped.on, |p| Some(&mut p.shape.low));
    hand.knob(middle, band("Middle"), tapped.on, |p| {
        Some(&mut p.shape.mid)
    });
    hand.knob(treble, band("Treble"), tapped.on, |p| {
        Some(&mut p.shape.high)
    });
    (open, [amp_rect, cab_rect, mic_rect, circuit_rect])
}

/// Cells for the knobs of a unit, between its head and its footswitch. The first ring begins where the name does.
fn knobs<const N: usize>(look: &Measures, unit: Rect, step: f32) -> [Rect; N] {
    let (top, bottom) = (unit.top() + HEAD, unit.bottom() - FOOT);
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
        let high = rect.height().min(HIGHEST);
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

/// What the units draw with and change.
struct Hand<'a> {
    ui: &'a mut Ui,
    studio: &'a mut Studio,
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
    /// A unit with a footswitch, which is one of [`PEDALS`].
    fn unit(&mut self, rect: Rect, pedal: usize, look: Look) -> Tapped {
        let (name, command, switch) = PEDALS[pedal];
        let on = !switch(&self.sound.bypass);
        let foot = Foot::Switch {
            name,
            on,
            key: pedal + 1,
            fresh: self.pressed == Some(pedal),
        };
        let tapped = unit::show(self.ui, rect, look, foot);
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
            self.change(|sound| {
                if let Some(it) = part(sound) {
                    *it = value;
                }
            });
        }
        if drag.ended {
            self.studio.dispatch(Action::EndGesture);
        }
    }

    /// Change the sound as it is now: another finger may have changed something else in this frame.
    fn change(&mut self, edit: impl FnOnce(&mut Patch)) {
        let mut tracks = self.studio.view().project.tracks.iter();
        let Some(track) = tracks.find(|t| t.id == self.track) else {
            return;
        };
        let (track, mut patch) = (track.id, track.patch.clone());
        edit(&mut patch);
        self.studio.dispatch(Action::SetSound { track, patch });
    }

    /// Exchange something: a step of its own to undo.
    fn step(&mut self, edit: impl FnOnce(&mut Patch)) {
        self.studio.dispatch(Action::EndGesture);
        self.change(edit);
        self.studio.dispatch(Action::EndGesture);
    }

    /// The menu of a place. Whoever picks a fuzz wants to hear it, so `then` also switches it on.
    fn pick<T: Copy + PartialEq>(
        &mut self,
        menu: Menu,
        anchor: Rect,
        kinds: &[Kind<T>],
        hide_first_when_empty: bool,
        part: fn(&mut Patch) -> &mut T,
        then: fn(&mut Patch),
    ) -> Choice {
        let now = *part(&mut self.sound);
        // An empty place has nothing to take away; non-empty pickers (Cab, Mic) keep every option.
        let empty = hide_first_when_empty && now == kinds[0].value;
        let kinds = &kinds[usize::from(empty)..];
        let items: Vec<Item> = kinds
            .iter()
            .map(|k| Item::new(k.name).detail(k.about).checked(k.value == now))
            .collect();
        let choice = choices(self.ui.ctx(), menu, anchor, &items);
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
    use crate::theme::size;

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
