//! Mix: one strip per track and one for the whole song, and one scale for all of them at the left.
//!
//! A strip has a tall fader with its meter, a pan and a Space knob, mute and solo. Tapping its name gives the track to
//! the guitar, and tapping the number under the fader is the way to type it. The strips share the width; with many
//! tracks they get narrower, down to what fingers need, and then swiping sideways anywhere scrolls.
//!
//! | file | |
//! |---|---|
//! | `knob.rs` | pan and Space |
//! | `level.rs` | loudness in decibels, the meters, and when it is too much |
//! | `typed.rs` | the panel for a level as a number |
//! | `whole.rs` | the name of a track where its strip has no room for it |

#[cfg(test)]
mod by_player;
mod knob;
pub mod level;
mod typed;
mod whole;

use super::{
    arrange::{
        gesture::{Gesture, Gestures, Glide},
        sound_of,
    },
    frame::first_track,
    jam::Dot,
    play::original,
    state::UiState,
    widgets::{
        among, focus_ring, in_words, line, line_width,
        paint::{answer, down, fade_sides, lamp, surface, Lines},
        touched, Button, Dragged, Fader,
    },
};
use crate::{
    studio::{jam::Player, Studio},
    theme::{self, size, Measures},
};
use eframe::egui::{
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2, Align2, Color32, Context, Event, FontId, Galley, Id, Painter, PointerButton, Rect,
    Response, Sense, Tooltip, Ui, UiBuilder, Vec2, WidgetInfo,
};
use knob::knob;
use level::{too_loud, Meter, Meters};
use rh_model::{Action, Mix, Project, Track, TrackId};
use std::sync::{Arc, Mutex};
use typed::{Typed, UNITY};
use whole::Whole;

/// The macro called Space, and what guitarists call it.
const SPACE: u8 = 3;
const REVERB: &str = "Reverb: how much room is around the sound";
/// From one strip to the next: two fingers side by side at least, and never so far that they fall apart.
const PITCH: (f32, f32) = (96.0, 324.0);
/// From this pitch on, the knobs stand beside the fader instead of above it.
const BESIDE: f32 = 184.0;
/// The most that a strip fills of its pitch.
const WIDE: f32 = 200.0;
/// Below this one Mute and Solo stand one below the other, and a name may take both lines at the top.
const SLIM: f32 = 152.0;
/// The strip of the whole song: a fader and two meters.
const MAIN: f32 = 84.0;
/// The faders keep this much of their rectangle free at both ends for half a cap.
const CAP_END: f32 = Fader::END;

/// Fill the available space with the mixer.
pub fn show(ui: &mut Ui, studio: &mut Studio, _: &mut UiState) {
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    let memory: Arc<Mutex<Mixer>> = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<Mutex<Mixer>>>(Id::unique("mixer"))
            .clone()
    });
    let mut mixer = memory.lock().unwrap_or_else(|e| e.into_inner());
    mixer.show(ui, area, studio);
}

/// Where a message covers no button: over the lower part of the faders, which can be taken hold of anywhere else. It ends
/// above the numbers, or above Mute where that stands beside the faders.
pub fn between_the_buttons(area: Rect, look: &Measures, tracks: usize) -> Rect {
    let strip = Desk::new(area, look, tracks).strip(0, 0.0);
    let foot = strip.number.top().min(strip.mute.top()) - 2.0;
    Rect::from_x_y_ranges(area.x_range().shrink(24.0), foot - 52.0..=foot)
}

#[derive(Default)]
struct Mixer {
    meters: Meters,
    scroll: f32,
    glide: Glide,
    surface: Gestures,
    /// A swipe is scrolling; whatever it began on is left alone.
    scrolling: bool,
    /// What the keys have led to in the strips, and in which of them.
    focus: Option<Id>,
    led: Option<usize>,
    /// The number that was tapped.
    typed: Option<Typed>,
}

/// Where the strips are, before anything is scrolled.
#[derive(Clone, Copy, Debug)]
struct Desk {
    /// The part of the window in which the tracks are, with the lamp of the first one.
    tracks: Rect,
    /// Where the text of the first strip begins.
    first: f32,
    pitch: f32,
    count: usize,
    /// Where the text of the last strip begins, the one for the whole song.
    main: f32,
    /// The ends of all faders.
    top: f32,
    floor: f32,
    /// The middle of the lines with the name and with what is under it.
    name: f32,
    about: f32,
    wide: bool,
}

/// What can be touched in a strip, and where the rest is.
struct Parts {
    /// Where its text begins.
    left: f32,
    /// How long that can be.
    room: f32,
    name: Rect,
    pan: Rect,
    space: Rect,
    fader: Rect,
    /// Its middle is that of the meter.
    meter: Rect,
    /// What the fader is set to.
    number: Rect,
    mute: Rect,
    solo: Rect,
}

impl Desk {
    fn new(area: Rect, look: &Measures, count: usize) -> Self {
        // The numbers of the scale begin at the text edge.
        let first = area.left() + look.left + if look.wide { 56.0 } else { 48.0 };
        let main = area.right() - look.right - MAIN;
        // The controls of the last strip begin a little before its text.
        let pitch = ((main - 8.0 - first) / count.max(1) as f32).floor();
        let pitch = pitch.clamp(PITCH.0, PITCH.1);
        // If they do not fit, a line divides those that can be scrolled from the last one.
        let fits = pitch * count as f32 <= main - first;
        let end = main - if fits { 6.0 } else { 24.0 };
        let tracks = Rect::from_min_max(pos2(first - 26.0, area.top()), pos2(end, area.bottom()));
        let beside = pitch >= BESIDE;
        let (above, below) = match (beside, look.wide) {
            (true, true) => (104.0, 82.0),
            (true, false) => (88.0, 70.0),
            // Knobs above the faders; Mute and Solo under them, beside each other or one below the other.
            (false, wide) => {
                let above = if wide { 176.0 } else { 160.0 };
                let buttons = if pitch < SLIM { 96.0 } else { 48.0 };
                (above, 54.0 + buttons)
            }
        };
        let (name, about) = if look.wide {
            (34.0, 58.0)
        } else {
            (28.0, 50.0)
        };
        Self {
            tracks,
            first,
            pitch,
            count,
            main,
            top: area.top() + above,
            floor: area.bottom() - below,
            name: area.top() + name,
            about: area.top() + about,
            wide: look.wide,
        }
    }

    /// How far the strips can be scrolled.
    fn farthest(&self) -> f32 {
        let seen = self.tracks.right() - self.first;
        (self.pitch * self.count as f32 - 6.0 - seen).max(0.0)
    }

    /// Which strip is at this place, when they are scrolled this far.
    fn under(&self, x: f32, scroll: f32) -> usize {
        let i = (x - self.first + 24.0 + scroll) / self.pitch;
        (i.max(0.0) as usize).min(self.count.saturating_sub(1))
    }

    /// How far to scroll so that the whole strip at `x` can be seen, no farther than it takes.
    fn scroll_for(&self, x: f32, scroll: f32) -> f32 {
        let left = self.under(x, scroll) as f32 * self.pitch;
        let seen = self.tracks.right() - self.first;
        scroll.max(left + self.pitch - 6.0 - seen).min(left)
    }

    fn strip(&self, i: usize, scroll: f32) -> Parts {
        self.parts(self.first + i as f32 * self.pitch - scroll, self.pitch)
    }

    /// The size of the names.
    fn letters(&self) -> f32 {
        if self.wide && self.pitch >= BESIDE {
            size::TITLE
        } else {
            size::LABEL
        }
    }

    fn master(&self) -> Parts {
        self.parts(self.main, MAIN)
    }

    fn parts(&self, left: f32, pitch: f32) -> Parts {
        let r = |x0: f32, y0: f32, x1: f32, y1: f32| {
            Rect::from_min_max(pos2(left + x0, y0), pos2(left + x1, y1))
        };
        let touch = size::TOUCH;
        let (top, floor) = (self.top, self.floor);
        let lines = r(-24.0, self.name - 26.0, pitch - 26.0, self.about + 14.0);
        let fader = r(-4.0, top - CAP_END, 52.0, floor + CAP_END);
        let meter = r(61.0, fader.top(), 77.0, fader.bottom());
        // At one height in all strips.
        let number = if self.pitch >= BESIDE {
            r(-14.0, floor + 10.0, 96.0, floor + 58.0)
        } else {
            r(-14.0, floor + 6.0, 82.0, floor + 54.0)
        };
        if pitch >= BESIDE {
            // Everything that is not the fader in a column of its own, as high as that.
            let column = |y: f32, tall: f32| {
                let middle = pitch.min(WIDE + 24.0) - 72.0;
                r(middle - 40.0, y, middle + 40.0, y + tall)
            };
            let knob = if self.wide { 92.0 } else { 80.0 };
            let pan = column(top - 6.0, knob);
            let solo = column(floor + 10.0 - touch, touch);
            let mute = column(solo.top() - touch, touch);
            let between = (pan.bottom() + mute.top()) / 2.0;
            Parts {
                left,
                room: pitch - 30.0,
                name: lines,
                pan,
                space: column(between - knob / 2.0, knob),
                fader,
                meter,
                number,
                mute,
                solo,
            }
        } else {
            let half = (pitch / 2.0).clamp(touch, 64.0);
            let knobs = lines.bottom() + if self.wide { 8.0 } else { 4.0 };
            let ends = fader.top() - 6.0;
            let pair = |i: f32| r(-6.0 + i * half, knobs, -6.0 + (i + 1.0) * half, ends);
            let under = floor + 54.0;
            let button = |i: f32| {
                if pitch < SLIM {
                    let y = under + i * touch;
                    r(-14.0, y, 74.0, y + touch)
                } else {
                    let half = SLIM / 2.0;
                    let x = -14.0 + i * half;
                    r(x, under, x + half, under + touch)
                }
            };
            Parts {
                left,
                room: pitch - 22.0,
                name: lines,
                pan: pair(0.0),
                space: pair(1.0),
                fader,
                meter,
                number,
                mute: button(0.0),
                solo: button(1.0),
            }
        }
    }
}

fn pan_words(pan: f32) -> String {
    let n = (pan.abs() * 100.0).round();
    if n == 0.0 {
        "Centre".into()
    } else if pan < 0.0 {
        format!("Left {n:.0}")
    } else {
        format!("Right {n:.0}")
    }
}

impl Mixer {
    fn show(&mut self, ui: &mut Ui, area: Rect, studio: &mut Studio) {
        let now = ui.input(|i| i.time);
        if self.meters.feed(studio.status(), now) {
            theme::keep_moving(ui.ctx());
        }
        let count = studio.view().project.tracks.len();
        let desk = Desk::new(area, theme::measures(ui.ctx()), count);
        self.swipe(ui, studio, &desk);

        let mut wanted: Vec<Action> = vec![];
        // The fader whose number was tapped: that of a track, or of the whole song.
        let mut tapped: Option<Option<TrackId>> = None;
        let tracks = desk.tracks;
        let mut inner = ui.new_child(UiBuilder::new().max_rect(tracks).id_salt("strips"));
        inner.set_clip_rect(tracks.intersect(ui.clip_rect()));
        let view = studio.view();
        let alone = view.project.tracks.iter().find(|t| t.mix.solo);
        let resting = self.surface.resting();
        let ((), has) = among(&mut inner, |ui| {
            for (i, track) in view.project.tracks.iter().enumerate() {
                let at = desk.strip(i, self.scroll);
                // Even those out of sight keep their fingers; only painting is skipped.
                let look = Look {
                    armed: view.armed == Some(track.id),
                    alone: alone
                        .filter(|_| !track.mix.mute && !track.mix.solo)
                        .map(|t| t.name.as_str()),
                    touched: resting.is_some_and(|p| at.name.contains(p)),
                    led: self.led == Some(i),
                    meter: self.meters.track(track.id),
                    guest: studio.jam().player_on(track.id),
                    space: original(studio, &track.patch).map(|p| p.macros[SPACE as usize]),
                };
                if track_strip(ui, &desk, &at, track, look, &mut wanted) {
                    tapped = Some(Some(track.id));
                }
            }
        });
        self.led = has.map(|(_, rect)| desk.under(rect.center().x, self.scroll));
        let before = std::mem::replace(&mut self.focus, has.map(|(id, _)| id));
        if let Some((_, rect)) = has.filter(|_| self.focus != before) {
            self.glide.stop();
            self.scroll = desk.scroll_for(rect.center().x, self.scroll);
            ui.ctx().request_repaint();
        }
        let farthest = desk.farthest();
        if farthest > 0.0 {
            // What is scrolled out leaves softly, and a line says that Main is not one of them.
            fade_sides(
                inner.painter(),
                tracks,
                [self.scroll, farthest - self.scroll],
            );
            let x = tracks.right() + 1.0;
            let y = area.top() + 8.0..=area.bottom() - 8.0;
            down(ui.painter(), x, y, 1.0, theme::HAIR);
        }
        few(ui.painter(), &desk);
        scale(
            ui.painter(),
            &desk,
            area.left() + theme::measures(ui.ctx()).left,
        );
        let loud = too_loud(ui, studio.status().master_peak);
        let meters = self.meters.master;
        if master_strip(ui, &desk, &view.project, meters, loud, &mut wanted) {
            tapped = Some(None);
        }
        for action in wanted {
            // A swipe that began on a fader does not move it.
            if !self.scrolling {
                studio.dispatch(action);
            }
        }
        if count == 0 {
            let free = area
                .with_max_x(tracks.right() - 16.0)
                .with_min_x(desk.first);
            first_track(ui, free, "Each track gets a fader here", studio);
        }
        if let Some(whose) = tapped {
            let finger = |event: &Event| matches!(event, Event::Touch { .. });
            let by_finger = ui.input(|i| i.events.iter().any(finger));
            self.typed = Some(Typed::new(whose, !by_finger));
        }
        self.type_a_level(ui.ctx(), studio, &desk);
    }

    /// The panel that opens from a number, until it is closed. All that is done in it is one step to undo.
    fn type_a_level(&mut self, ctx: &Context, studio: &mut Studio, desk: &Desk) {
        let Some(typed) = &mut self.typed else {
            return;
        };
        let project = &studio.view().project;
        let place = |id| project.tracks.iter().position(|t| t.id == id);
        let (name, at, was, mix) = match typed.whose.map(place) {
            None => {
                let was = project.master_volume;
                ("Main volume".to_string(), desk.master(), was, None)
            }
            Some(Some(i)) => {
                let Track { id, name, mix, .. } = &project.tracks[i];
                let at = desk.strip(i, self.scroll);
                (format!("Volume, {name}"), at, mix.volume, Some((*id, *mix)))
            }
            Some(None) => {
                // Somebody else in the session has deleted it.
                self.typed = None;
                return;
            }
        };
        let (volume, goes_on) = typed.show(ctx, &name, at.number, was);
        if let Some(volume) = volume {
            studio.dispatch(match mix {
                Some((track, mix)) => Action::SetMix {
                    track,
                    mix: Mix { volume, ..mix },
                },
                None => Action::SetMaster { volume },
            });
        }
        if !goes_on {
            self.typed = None;
            studio.dispatch(Action::EndGesture);
        }
    }

    fn swipe(&mut self, ui: &Ui, studio: &mut Studio, desk: &Desk) {
        let (tracks, farthest) = (desk.tracks, desk.farthest());
        for gesture in self.surface.track(ui, tracks) {
            match gesture {
                Gesture::Down { .. } => self.glide.stop(),
                Gesture::Tap { pos, .. } => {
                    let i = desk.under(pos.x, self.scroll);
                    let track = studio.view().project.tracks.get(i).map(|t| t.id);
                    let on_name = desk.strip(i, self.scroll).name.contains(pos);
                    if let Some(track) = track.filter(|_| on_name) {
                        studio.dispatch(Action::ArmTrack { track });
                    }
                }
                Gesture::Drag {
                    from,
                    pos,
                    delta,
                    first,
                    ..
                } => {
                    if first {
                        let way = pos - from;
                        let at = desk.strip(desk.under(from.x, self.scroll), self.scroll);
                        // Knobs also turn sideways.
                        let knob = at.pan.contains(from) || at.space.contains(from);
                        self.scrolling = farthest > 0.0 && !knob && way.x.abs() > way.y.abs();
                    }
                    if self.scrolling {
                        self.scroll -= delta.x;
                    }
                }
                Gesture::Drop { velocity } => {
                    if std::mem::take(&mut self.scrolling) {
                        self.glide = Glide::start(vec2(velocity.x, 0.0));
                    }
                }
                Gesture::Cancel => self.scrolling = false,
                Gesture::Pinch { .. } => {}
            }
        }
        if !self.surface.is_down() {
            self.scrolling = false;
        }
        let over = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| tracks.contains(p) && ui.ctx().layer_id_at(p) == Some(ui.layer_id()));
        if over && !ui.input(|i| i.any_touches()) {
            let delta = ui.input(|i| i.smooth_scroll_delta());
            if delta != Vec2::ZERO {
                self.scroll -= delta.x + delta.y;
            }
        }
        if self.glide.moving() {
            let dt = ui.input(|i| i.stable_dt);
            self.scroll -= self.glide.step(dt).x;
            theme::keep_moving(ui.ctx());
        }
        self.scroll = self.scroll.clamp(0.0, farthest);
    }
}

struct Look<'a> {
    armed: bool,
    /// The track that is on solo, if this one is silent because of that alone.
    alone: Option<&'a str>,
    /// A finger is on its name.
    touched: bool,
    /// The keys have led to one of its controls.
    led: bool,
    meter: Meter,
    /// Who plays on it from another computer.
    guest: Option<&'a Player>,
    /// How much Space its sound came with, if anybody knows.
    space: Option<f32>,
}

/// Dispatch a value while it is dragged, and close the undo step when the finger lifts.
fn follow(drag: Dragged, action: Action, wanted: &mut Vec<Action>) {
    if drag.changed {
        wanted.push(action);
    }
    if drag.ended {
        wanted.push(Action::EndGesture);
    }
}

/// A fader for a level. Whoever holds Shift while taking hold of it moves it a tenth as far, and then it does not stop at
/// 0 dB by itself either.
fn level_fader(
    ui: &Ui,
    fader: Fader,
    whose: Option<TrackId>,
    rect: Rect,
    volume: &mut f32,
) -> Dragged {
    let id = ui.unique_id().with(("taken with Shift", whose));
    // Known as long as a finger is on it.
    let taken: Option<bool> = ui.ctx().data(|d| d.get_temp(id));
    let fader = if taken == Some(true) {
        let slowly = 10.0 * (rect.height() - 2.0 * CAP_END);
        fader.neutral(-1.0).travel_px(slowly)
    } else {
        fader
    };
    let drag = fader.at(ui, rect, volume);
    let shift = ui.input(|i| i.modifiers.shift);
    ui.ctx().data_mut(|d| {
        if drag.held {
            d.insert_temp(id, taken.unwrap_or(shift));
        } else {
            d.remove::<bool>(id);
        }
    });
    drag
}

/// Returns whether its number was tapped.
fn track_strip(
    ui: &Ui,
    desk: &Desk,
    at: &Parts,
    track: &Track,
    look: Look,
    wanted: &mut Vec<Action>,
) -> bool {
    let painter = ui.painter();
    let whole = at.name.union(at.fader).union(at.solo).union(at.space);
    let visible = ui.is_rect_visible(whole);
    let id: TrackId = track.id;
    let ink = if track.mix.mute || look.alone.is_some() {
        theme::QUIET
    } else {
        theme::IVORY
    };
    let about = match look.alone {
        Some(alone) => format!("Silent, {alone} is on solo").into(),
        None => sound_of(track, look.guest),
    };
    let mut read = Read::default();
    if visible {
        let share = answer(ui, ui.unique_id().with(("strip", id)), look.touched);
        surface(ui, at.name, share);
        read = head(painter, desk, at, track, &look, &about, ink);
    }
    // For a screen reader. Fingers and the mouse are followed by the surface, and the arrows choose a track as well.
    let title = ui.interact(at.name, ui.unique_id().with(("head", id)), Sense::CLICK);
    title.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, look.armed, &track.name));
    ui.ctx()
        .accesskit_node_builder(title.id, |node| node.set_description(about.as_ref()));
    if title.clicked() && !title.clicked_by(PointerButton::Primary) {
        wanted.push(Action::ArmTrack { track: id });
    }

    let mix = track.mix;
    let mut pan = mix.pan;
    // Every strip has the same words, so a screen reader also says whose they are.
    let named = |what: &str| format!("{what}, {}", track.name);
    let of = &track.name;
    let drag = knob(
        ui,
        at.pan,
        "Pan",
        of,
        id,
        -1.0..=1.0,
        0.0,
        &mut pan,
        pan_words,
    );
    let action = Action::SetMix {
        track: id,
        mix: Mix { pan, ..mix },
    };
    follow(drag, action, wanted);
    let mut held = drag.held.then_some(at.pan);
    let mut space = track.patch.macros[SPACE as usize];
    let percent = |v: f32| format!("{:.0} %", v * 100.0);
    let drag = knob(
        ui,
        at.space,
        "Space",
        of,
        id,
        0.0..=1.0,
        (0.0, look.space),
        &mut space,
        percent,
    );
    let action = Action::SetMacro {
        track: id,
        index: SPACE,
        value: space,
    };
    follow(drag, action, wanted);
    held = held.or(drag.held.then_some(at.space));
    explain(ui, knob::id(ui, "Space", id), REVERB);

    let mut volume = mix.volume;
    if visible {
        marks(painter, at);
        meter(painter, at.meter, &[look.meter]);
    }
    let says = named("Volume");
    let fader = Fader::vertical(&says)
        .tag(id)
        .neutral(UNITY)
        .words(level::fader_words);
    let drag = level_fader(ui, fader, Some(id), at.fader, &mut volume);
    let action = Action::SetMix {
        track: id,
        mix: Mix { volume, ..mix },
    };
    follow(drag, action, wanted);
    let level = number(ui, at.number, Some(id), &track.name, volume);
    if visible {
        readout(painter, desk, at, volume, drag.held, ink);
    }

    let says = named("Mute");
    let mute = Button::new("Mute").says(&says).lamp(mix.mute).left();
    if mute.tag(id).at(ui, at.mute).clicked() {
        let mix = Mix {
            mute: !mix.mute,
            ..mix
        };
        wanted.extend([Action::SetMix { track: id, mix }, Action::EndGesture]);
    }
    let says = named("Solo");
    let solo = Button::new("Solo").says(&says).lamp(mix.solo).left();
    if solo.tag(id).at(ui, at.solo).clicked() {
        let mix = Mix {
            solo: !mix.solo,
            ..mix
        };
        wanted.extend([Action::SetMix { track: id, mix }, Action::EndGesture]);
    }

    // What a held knob says is painted over the name in a narrow strip.
    let bubble = held.map(|cell| knob::bubble_of(ui, cell));
    let covered = bubble.is_some_and(|b| b.y_range().contains(desk.name));
    let busy = drag.held || held.is_some() || look.led;
    let cut = !(read.name && read.about);
    if visible && (covered || (busy && !read.name) || (rests(&title) && cut)) {
        let whole = Whole {
            name: &track.name,
            about: &about,
            font: name_font(desk, &look),
            left: at.left + ring(&look),
            lines: [desk.name, desk.about],
        };
        whole.show(ui, title.id.with("whole"), bubble);
    }
    level.clicked()
}

/// A mouse, or a finger, rests on it. Once that was so, it may move on it.
fn rests(response: &Response) -> bool {
    let id = response.id.with("rests");
    let before = response.ctx.data(|d| d.get_temp(id)).unwrap_or(false);
    let rests = if before {
        response.hovered()
    } else {
        Tooltip::should_show_tooltip(response, false)
    };
    response.ctx.data_mut(|d| d.insert_temp(id, rests));
    rests
}

/// What a control does, for whoever listens to it or rests on it.
fn explain(ui: &Ui, control: Id, words: &str) {
    ui.ctx()
        .accesskit_node_builder(control, |node| node.set_description(words));
    if let Some(control) = ui.ctx().read_response(control) {
        in_words(&control, words);
    }
}

/// Which of the two lines of a head can be read as a whole.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Read {
    name: bool,
    about: bool,
}

/// The room of the ring before the name of a guest's track.
fn ring(look: &Look) -> f32 {
    if look.guest.is_some() {
        36.0
    } else {
        0.0
    }
}

fn name_font(desk: &Desk, look: &Look) -> FontId {
    if look.armed {
        theme::medium(desk.letters())
    } else {
        theme::text(desk.letters())
    }
}

/// The name of the track and what it plays, or why it is silent. Before that of a guest's track stands the ring that is
/// theirs everywhere.
fn head(
    painter: &Painter,
    desk: &Desk,
    at: &Parts,
    track: &Track,
    look: &Look,
    about: &str,
    ink: Color32,
) -> Read {
    if look.armed {
        lamp(painter, pos2(at.left - 15.0, desk.name), true, 1.0);
    }
    if let Some(guest) = look.guest {
        let middle = (desk.name + desk.about) / 2.0;
        let center = pos2(at.left + 13.0, middle);
        Dot::of(guest).ring(painter, center, 13.0, &guest.name);
    }
    let left = at.left + ring(look);
    let room = at.left + at.room - left;
    if desk.pitch < SLIM {
        let ring = look.guest.is_some();
        let name = both_lines(painter, desk, &track.name, ink, left, room, ring);
        return Read { name, about: false };
    }
    let whole = |words: &str, font: &FontId| line_width(painter, words, font) <= room;
    let from = Align2::LEFT_CENTER;
    let font = name_font(desk, look);
    line(
        painter,
        pos2(left, desk.name),
        from,
        &track.name,
        &font,
        ink,
        room,
    );
    let small = theme::text(size::SMALL);
    // That it is silent for another one matters more than for which.
    let shorter = ["Silent, another is on solo", "Silent, solo is on"];
    let shorter = shorter.into_iter().filter(|_| look.alone.is_some());
    let shown = std::iter::once(about)
        .chain(shorter)
        .find(|words| whole(words, &small))
        .unwrap_or(about);
    let below = pos2(left, desk.about);
    line(painter, below, from, shown, &small, theme::QUIET, room);
    Read {
        name: whole(&track.name, &font),
        about: whole(about, &small),
    }
}

/// A name that takes the place of what is said about it as well. Returns whether that was enough.
fn both_lines(
    painter: &Painter,
    desk: &Desk,
    name: &str,
    ink: Color32,
    left: f32,
    room: f32,
    ring: bool,
) -> bool {
    let (letters, galley) = on_two_lines(painter, name, ink, room, desk.about - desk.name);
    let whole = !galley.elided && galley.text() == name;
    // Beside a ring a single line stands in the middle of it.
    let middle = (desk.name + desk.about) / 2.0;
    let alone = galley.rows.len() == 1 && ring;
    let top = if alone { middle } else { desk.name };
    let at = pos2(left, top);
    // The middle of the capitals of its first line stands where that of a single one would.
    let middle = galley.rows.first().map_or(0.0, |row| row.rect().center().y);
    let lift = theme::lift(Align2::LEFT_CENTER, letters);
    painter.galley(at + vec2(0.0, lift - middle), galley, ink);
    whole
}

/// As much of a name as goes on two lines: a little smaller before anything is left out, and then whole words of it.
/// Returns the size of its letters as well.
fn on_two_lines(
    painter: &Painter,
    name: &str,
    ink: Color32,
    room: f32,
    apart: f32,
) -> (f32, Arc<Galley>) {
    let lay = |words: String, letters: f32| {
        let format = TextFormat {
            line_height: Some(apart),
            ..TextFormat::simple(theme::text(letters), ink)
        };
        let mut job = LayoutJob::single_section(words, format);
        job.wrap = TextWrapping {
            max_width: room,
            max_rows: 2,
            break_anywhere: false,
            overflow_character: Some('…'),
        };
        painter.layout_job(job)
    };
    let sizes = [size::DENSE, size::BODY, size::SMALL];
    let mut whole = sizes.into_iter().map(|s| (s, lay(name.into(), s)));
    let shorter = || {
        let ends = name.char_indices().rev().filter(|(_, c)| *c == ' ');
        let mut shorter = ends.map(|(end, _)| {
            let words = name[..end].trim_end_matches([' ', ',', '.', '-']);
            (size::DENSE, lay(format!("{words}…"), size::DENSE))
        });
        shorter.find(|(_, g)| !g.elided)
    };
    let fits = whole.find(|(_, g)| !g.elided).or_else(shorter);
    fits.unwrap_or_else(|| (size::DENSE, lay(name.into(), size::DENSE)))
}

/// The strip of the whole song. Returns whether its number was tapped.
fn master_strip(
    ui: &Ui,
    desk: &Desk,
    project: &Project,
    meters: [Meter; 2],
    loud: bool,
    wanted: &mut Vec<Action>,
) -> bool {
    let painter = ui.painter();
    let at = desk.master();
    let font = theme::medium(desk.letters());
    let from = Align2::LEFT_CENTER;
    let place = pos2(at.left, desk.name);
    line(painter, place, from, "Main", &font, theme::IVORY, MAIN);
    let small = theme::text(size::SMALL);
    let mut alone = project.tracks.iter().filter(|t| t.mix.solo).peekable();
    let ends = if alone.peek().is_some() {
        // The lamps themselves may be far apart, or out of sight.
        let middle = pos2(at.left + 35.0, desk.about);
        let rect = Rect::from_center_size(middle, vec2(MAIN + Button::AIR, size::TOUCH));
        let button = Button::new("Solo").says("End solo").lamp(true).left();
        Some(button.at(ui, rect)).filter(Response::clicked)
    } else {
        let below = pos2(at.left, desk.about);
        let words = "All tracks";
        line(painter, below, from, words, &small, theme::QUIET, MAIN);
        None
    };
    if let Some(ends) = ends {
        for track in alone {
            let mix = Mix {
                solo: false,
                ..track.mix
            };
            wanted.push(Action::SetMix {
                track: track.id,
                mix,
            });
        }
        wanted.push(Action::EndGesture);
        if !ends.clicked_by(PointerButton::Primary) {
            // The button goes away with the last solo. Below it the keys find the fader.
            let fader = ui.unique_id().with(("fader", "Main volume", Id::NULL));
            ui.memory_mut(|m| m.request_focus(fader));
        }
    }
    if loud {
        let words = level::TOO_LOUD;
        let place = pos2(at.left, desk.about + 21.0);
        let place = line(painter, place, from, words, &small, theme::IVORY, MAIN);
        let said = ui.interact(place, ui.unique_id().with("too loud"), Sense::hover());
        said.widget_info(|| WidgetInfo::labeled(Role::Label, true, words));
        in_words(&said, level::ABOUT_TOO_LOUD);
    }
    marks(painter, &at);
    meter(painter, at.meter.translate(vec2(4.5, 0.0)), &meters);
    let mut volume = project.master_volume;
    let fader = Fader::vertical("Main volume")
        .neutral(UNITY)
        .words(level::fader_words);
    let drag = level_fader(ui, fader, None, at.fader, &mut volume);
    follow(drag, Action::SetMaster { volume }, wanted);
    let level = number(ui, at.number, None, "Main", volume);
    readout(painter, desk, &at, volume, drag.held, theme::IVORY);
    level.clicked()
}

/// The height at which the cap of the fader beside it would stand for this position.
fn height(rect: Rect, position: f32) -> f32 {
    let (low, high) = (rect.bottom() - CAP_END, rect.top() + CAP_END);
    low + (high - low) * position
}

/// The one scale, at the left. It means the same for faders and meters.
fn scale(painter: &Painter, desk: &Desk, left: f32) {
    let font = theme::text(size::SMALL);
    let fader = desk.master().fader;
    for db in level::MARKS {
        let words = if db == 0.0 {
            "0".into()
        } else if db > 0.0 {
            format!("+{db:.0}")
        } else {
            format!("\u{2212}{:.0}", -db)
        };
        let at = pos2(left + 27.0, height(fader, level::fader_position(db)));
        let end = Align2::RIGHT_CENTER;
        line(painter, at, end, &words, &font, theme::QUIET, 40.0);
    }
}

/// With only a few tracks the lines of the scale go on to the last strip, so that it does not stand alone.
fn few(painter: &Painter, desk: &Desk) {
    let from = desk.first + desk.count as f32 * desk.pitch;
    let to = desk.main - 24.0;
    if desk.count == 0 || to - from < desk.pitch * 0.5 {
        return;
    }
    let fader = desk.master().fader;
    let mut lines = Lines::new(painter);
    for db in level::MARKS {
        let y = height(fader, level::fader_position(db));
        lines.across(from..=to, y, 1.0, theme::HAIR.gamma_multiply(0.4));
    }
    lines.paint(painter);
}

/// The lines of the scale behind one fader and its meter.
fn marks(painter: &Painter, at: &Parts) {
    let mut lines = Lines::new(painter);
    let ends = at.left - 2.0..=at.meter.right() + 4.0;
    for db in level::MARKS {
        let y = height(at.fader, level::fader_position(db));
        let ink = theme::HAIR.gamma_multiply(0.7);
        lines.across(ends.clone(), y, 1.0, ink);
    }
    lines.paint(painter);
}

/// One bar per channel: quieter than the handle beside it. What is above 0 dB is ivory, and the loudest moment stays
/// marked for a while.
fn meter(painter: &Painter, rect: Rect, channels: &[Meter]) {
    const WIDE: f32 = 5.0;
    const APART: f32 = 9.0;
    let (floor, top) = (height(rect, 0.0), height(rect, 1.0));
    let full = height(rect, 0.8);
    let first = rect.center().x - APART * (channels.len() - 1) as f32 / 2.0;
    let mut lines = Lines::new(painter);
    for (i, channel) in channels.iter().enumerate() {
        let x = first + i as f32 * APART;
        lines.down(x, top..=floor, WIDE, theme::HAIR);
        let y = height(rect, level::share(channel.level));
        if y < floor - 0.5 {
            lines.down(x, y.max(full)..=floor, WIDE, theme::QUIET);
        }
        if y < full {
            lines.down(x, y..=full, WIDE, theme::IVORY);
        }
        let peak = height(rect, level::share(channel.peak));
        if peak < floor - 2.0 {
            lines.across(x - WIDE / 2.0..=x + WIDE / 2.0, peak, 2.0, theme::IVORY);
        }
    }
    lines.paint(painter);
}

/// The place of the number under a fader, which leads to typing it.
fn number(ui: &Ui, rect: Rect, whose: Option<TrackId>, name: &str, volume: f32) -> Response {
    const TYPE: &str = "Type a level";
    let response = ui.interact(rect, ui.unique_id().with(("number", whose)), Sense::click());
    let level = level::fader_words(volume);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{level}, {name}")));
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_description(TYPE));
    touched(ui, rect, &response);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    in_words(&response, TYPE);
    response
}

fn readout(painter: &Painter, desk: &Desk, at: &Parts, volume: f32, held: bool, ink: Color32) {
    let words = level::fader_words(volume);
    let ink = if held { theme::IVORY } else { ink };
    let letters = match (desk.pitch < BESIDE, desk.wide) {
        (true, _) => size::VIEW,
        (false, true) => 24.0,
        (false, false) => 21.0,
    };
    let font = theme::label(letters);
    let place = pos2(at.left, at.number.center().y);
    let room = at.number.right() - at.left;
    line(
        painter,
        place,
        Align2::LEFT_CENTER,
        &words,
        &font,
        ink,
        room,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{
        arrange::tests::Bench,
        state::View,
        tests::Stage,
        widgets::by_keyboard::{walk, Room, Stop},
    };
    use eframe::egui::accesskit::Role;
    use rh_model::Template;

    #[test]
    fn strips_are_wide_enough_and_the_master_is_always_there() {
        for (window, tall) in [(1536.0, 668.0), (1180.0, 600.0), (1140.0, 540.0)] {
            let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(window, tall));
            for tracks in [0, 1, 3, 4, 6, 8, 11, 16] {
                let desk = Desk::new(area, theme::measures_at(window), tracks);
                let what = format!("{tracks} tracks in {window}");
                assert!((PITCH.0..=PITCH.1).contains(&desk.pitch), "{what}");
                let mut all = vec![("main", desk.master().fader)];
                for i in 0..tracks {
                    let p = desk.strip(i, 0.0);
                    all.extend([
                        ("name", p.name),
                        ("pan", p.pan),
                        ("space", p.space),
                        ("fader", p.fader),
                        ("mute", p.mute),
                        ("solo", p.solo),
                    ]);
                    assert!(p.fader.height() > 220.0, "{what}: {}", p.fader.height());
                }
                let seen = |r: &Rect, name: &str| {
                    if name == "main" {
                        *r
                    } else {
                        r.intersect(desk.tracks)
                    }
                };
                for (i, (name, a)) in all.iter().enumerate() {
                    assert!(
                        a.top() >= -0.1 && a.bottom() <= tall + 0.1,
                        "{what}: {name}"
                    );
                    let least = a.size().min_elem();
                    assert!(least >= size::TOUCH - 0.1, "{what}: {name} is {least}");
                    for (other, b) in &all[i + 1..] {
                        let both = seen(a, name).intersect(seen(b, other)).shrink(0.1);
                        assert!(!both.is_positive(), "{what}: {name} {a:?} {other} {b:?}");
                    }
                }
            }
        }
    }

    fn desk(bench: &Bench) -> Desk {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1500.0, 740.0));
        let count = bench.project().tracks.len();
        Desk::new(area, theme::measures_at(1500.0), count)
    }

    fn strip(bench: &Bench, i: usize) -> Parts {
        desk(bench).strip(i, 0.0)
    }

    #[test]
    fn faders_and_knobs_change_the_mix_in_one_step_each() {
        let mut b = Bench::new("mix", Template::SlowSoul);
        b.state.view = View::Mix;
        b.rest(2);
        let at = strip(&b, 1);
        let mix = |b: &Bench| b.project().tracks[1].mix;

        let before = b.project().clone();
        let cap = pos2(at.fader.center().x, height(at.fader, mix(&b).volume));
        b.swipe(cap, cap + vec2(2.0, 120.0));
        assert!(mix(&b).volume < 0.6);
        b.undoes(&before);

        let before = b.project().clone();
        let from = at.pan.center();
        b.swipe(from, from + vec2(30.0, 0.0));
        assert!(mix(&b).pan > 0.2);
        b.undoes(&before);

        let before = b.project().clone();
        let from = at.space.center();
        b.swipe(from, from - vec2(0.0, 60.0));
        assert!(b.project().tracks[1].patch.macros[3] > before.tracks[1].patch.macros[3] + 0.2);
        b.undoes(&before);

        for (place, on) in [(at.mute, (true, false)), (at.solo, (true, true))] {
            let before = b.project().clone();
            b.tap(place.center());
            assert_eq!((mix(&b).mute, mix(&b).solo), on);
            b.undoes(&before);
        }

        let before = b.project().clone();
        let master = desk(&b).master();
        let cap = pos2(master.fader.center().x, height(master.fader, 0.8));
        b.swipe(cap, cap + vec2(0.0, 60.0));
        assert!(b.project().master_volume < 0.75);
        b.undoes(&before);

        b.tap(at.name.center());
        assert_eq!(b.studio.view().armed, Some(b.project().tracks[1].id));
    }

    #[test]
    fn swiping_sideways_over_a_fader_scrolls_and_leaves_it_alone() {
        let mut b = Bench::new("mixswipe", Template::SlowSoul);
        while b.project().tracks.len() < 16 {
            let track = b.project().tracks[0].id;
            b.studio.dispatch(Action::DuplicateTrack { track });
        }
        b.state.view = View::Mix;
        b.rest(2);
        let before = b.project().clone();
        let at = strip(&b, 8).fader.center();
        b.swipe(at, at + vec2(-400.0, 30.0));
        assert_eq!(b.project(), &before);
        // What was the ninth strip is now further left: tapping there arms a later track.
        b.tap(strip(&b, 5).name.center());
        let armed = b.studio.view().armed;
        let index = b.project().tracks.iter().position(|t| Some(t.id) == armed);
        assert!(index > Some(7), "{index:?}");
    }

    #[test]
    fn a_name_takes_two_lines_and_is_cut_between_words() {
        let ctx = eframe::egui::Context::default();
        theme::install(&ctx);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let lines = |name: &str| {
                let room = PITCH.0 - 22.0;
                let (_, galley) = on_two_lines(ui.painter(), name, theme::IVORY, room, 24.0);
                assert!(!galley.elided && galley.size().x <= room + 0.5, "{name}");
                let mut said = vec![];
                for row in &galley.rows {
                    let words: String = row.glyphs.iter().map(|g| g.chr).collect();
                    said.push(words.trim_end().to_string());
                }
                said
            };
            assert_eq!(lines("Molasses Bass"), ["Molasses", "Bass"]);
            assert_eq!(lines("Soft Shoe Brushes"), ["Soft Shoe", "Brushes"]);
            assert_eq!(lines("Silver Screen Strings"), ["Silver", "Screen…"]);
            let long = lines("Second guitar, fingerpicked quietly");
            assert_eq!(long, ["Second", "guitar…"]);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn a_level_is_heard_as_it_is_written() {
        let bench = Bench::new("mixheard", Template::SlowSoul);
        let mut room = Room::new(bench, |ui, bench| {
            show(ui, &mut bench.studio, &mut bench.state);
        });
        for track in &room.now.project().tracks {
            let level = level::fader_words(track.mix.volume);
            assert_eq!(room.values(&format!("Volume, {}", track.name)), [level]);
        }
        let volume = 0.4;
        room.now.studio.dispatch(Action::SetMaster { volume });
        room.rest(1);
        let level = level::fader_words(volume);
        assert_eq!(room.node("Main volume").value(), Some(level.as_str()));
    }

    #[test]
    fn the_mixer_moves_to_the_strip_that_the_keys_lead_to() {
        let mut s = Stage::new("many strips");
        s.screen = vec2(1140.0, 660.0);
        while s.studio().view().project.tracks.len() < 16 {
            let track = s.studio().view().project.tracks[0].id;
            s.studio().dispatch(Action::DuplicateTrack { track });
        }
        s.tap(Role::RadioButton, "Mix");
        s.rest(20);
        let mut hidden = vec![];
        let stops = walk(&mut s);
        assert!(stops.len() > 16 * 5, "only {} stops", stops.len());
        for Stop { name, rect, seen } in stops {
            if !seen.expand(1.0).contains_rect(rect) {
                hidden.push(format!("{name} at {rect:?}, seen {seen:?}"));
            }
        }
        assert!(hidden.is_empty(), "{hidden:#?}");
    }

    #[test]
    fn pan_is_said_in_words() {
        assert_eq!(pan_words(0.0), "Centre");
        assert_eq!(pan_words(-0.3), "Left 30");
        assert_eq!(pan_words(1.0), "Right 100");
    }
}
