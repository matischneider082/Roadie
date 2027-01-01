//! Small panels that open from the first line, and the menu of the tracks.

use super::{aloud, tempo_words, RecordHow, Shell};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        layout,
        widgets::{
            focus_ring, icon_button, line, line_width, menu,
            paint::{across, answer, divider, stroke, surface, touched},
            places, popover, switch, text_field, Button, Choice, Fader, Icon, Item, POPOVER_MARGIN,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Context, Event, Id, PointerButton, Rect, Response, Sense,
    Ui, UiBuilder, Vec2, WidgetInfo,
};
use rh_model::{Action, Metronome, TimeSig, MAX_TRACKS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popup {
    Tempo,
    Record,
    Click,
    Tracks,
}

/// The way to record that counts bars, or does not.
const COUNTED: &str = "Count me in";
const AT_ONCE: &str = "Start at once";

const SIGNATURES: [(u8, u8); 7] = [(2, 4), (3, 4), (4, 4), (5, 4), (6, 8), (7, 8), (12, 8)];
pub const TEMPO: std::ops::RangeInclusive<f32> = 30.0..=300.0;

/// Tapping the beat, and the number while it is typed.
#[derive(Default)]
pub struct TempoPad {
    taps: Vec<f64>,
    typed: Option<String>,
    /// What was wrong with the number that was typed last.
    wrong: Option<String>,
}

impl TempoPad {
    /// Another tap; returns the tempo once there are enough of them.
    fn tap(&mut self, now: f64) -> Option<f32> {
        const PAUSE: f64 = 2.2;
        if self.taps.last().is_some_and(|last| now - last > PAUSE) {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > 9 {
            self.taps.remove(0);
        }
        let beats = self.taps.len() as f64 - 1.0;
        if beats < 2.0 {
            return None;
        }
        let bpm = 60.0 * beats / (now - self.taps[0]).max(1e-3);
        Some((bpm.round() as f32).clamp(*TEMPO.start(), *TEMPO.end()))
    }
}

/// Height of the pad to tap the beat on.
const PAD: f32 = 96.0;
/// Height of the quiet words above a control.
pub const CAPTION: f32 = 26.0;
/// Between two parts of a panel, half of it on each side of the line that divides them.
const APART: f32 = 28.0;
/// Height of the switch in the settings of the click, and of all of them.
const SWITCH: f32 = 66.0;
const CLICK: f32 = SWITCH + 12.0 + CAPTION + size::TOUCH;

/// A panel with this much inside.
fn around(content: Vec2) -> Vec2 {
    content + 2.0 * POPOVER_MARGIN
}

/// Quiet words above a control, at the top of this part of a panel.
pub fn caption(ui: &Ui, rect: Rect, words: &str) {
    let at = pos2(rect.left(), rect.top() + CAPTION / 2.0);
    let font = theme::text(size::SMALL);
    let left = Align2::LEFT_CENTER;
    line(
        ui.painter(),
        at,
        left,
        words,
        &font,
        theme::QUIET,
        rect.width(),
    );
}

/// Where a panel belongs that opens from the first line: at the control, but beyond both lines. Nothing around it is
/// dimmed, and half words at its edges look like a mistake.
fn beyond_the_lines(ctx: &Context, studio: &Studio, control: Rect) -> Rect {
    let window = ctx.content_rect();
    let view = layout::content(window, theme::measures(ctx), studio.workspace());
    let row = if control.center().y < view.center().y {
        window.top()..=view.top()
    } else {
        view.bottom()..=window.bottom()
    };
    Rect::from_x_y_ranges(control.x_range(), row)
}

impl Shell {
    /// Show whatever is open. Call after everything else has been drawn.
    pub fn popups(&mut self, ctx: &Context, studio: &mut Studio, popup: &mut Option<Popup>) {
        let close = match popup {
            None => false,
            Some(Popup::Tempo) => self.tempo_popup(ctx, studio),
            Some(Popup::Record) => self.record_popup(ctx, studio),
            Some(Popup::Click) => self.click_popup(ctx, studio),
            Some(Popup::Tracks) => self.tracks_popup(ctx, studio),
        };
        if close {
            *popup = None;
            self.tempo = TempoPad::default();
            studio.dispatch(Action::EndGesture);
        }
        self.note_the_step(studio);
    }

    fn tempo_popup(&mut self, ctx: &Context, studio: &mut Studio) -> bool {
        const SIDE: f32 = 64.0;
        /// The line under the number, and the space around the pad.
        const LIMITS: f32 = 22.0;
        const AIR: f32 = 12.0;
        let beat = SIDE + LIMITS + AIR + PAD + AIR + CAPTION + size::TOUCH;
        let size = around(vec2(420.0, beat + APART + CLICK));
        let anchor = beyond_the_lines(ctx, studio, self.anchors.tempo);
        let pad = &mut self.tempo;
        let (_, close) = popover(ctx, "tempo", anchor, size, |ui| {
            let area = ui.max_rect();
            let now = studio.view().project.tempo;
            let row = area.with_max_y(area.top() + SIDE);
            let minus = Rect::from_min_size(row.min, vec2(SIDE, SIDE));
            let plus = minus.translate(vec2(row.width() - SIDE, 0.0));
            for (rect, icon, name, step) in [
                (minus, Icon::Minus, "Slower", -1.0),
                (plus, Icon::Plus, "Faster", 1.0),
            ] {
                let button = icon_button(icon, name).icon_size(32.0).at(ui, rect);
                if repeats(ui, &button) {
                    // The first step goes to a whole number.
                    let bpm = if step < 0.0 {
                        (now - 0.01).floor()
                    } else {
                        (now + 0.01).ceil()
                    };
                    let bpm = bpm.clamp(*TEMPO.start(), *TEMPO.end());
                    studio.dispatch(Action::SetTempo { bpm });
                    (pad.typed, pad.wrong) = (None, None);
                }
            }
            let across = minus.right() + 12.0..=plus.left() - 12.0;
            let field = Rect::from_x_y_ranges(across, row.y_range());
            let typed = type_tempo(ui, field, pad, studio);
            let below = Rect::from_min_max(
                pos2(field.left() + 14.0, row.bottom()),
                pos2(area.right(), row.bottom() + LIMITS),
            );
            let usual = format!("{} to {}", TEMPO.start(), TEMPO.end());
            limits(ui, below, &usual, pad.wrong.as_deref(), &typed);

            let top = below.bottom() + AIR;
            let tap = Rect::from_x_y_ranges(area.x_range().expand(12.0), top..=top + PAD);
            if tap_pad(ui, tap, pad.taps.len()) {
                let time = ui.input(|i| i.time);
                if let Some(bpm) = pad.tap(time) {
                    studio.dispatch(Action::SetTempo { bpm });
                    (pad.typed, pad.wrong) = (None, None);
                }
            }

            let rest = area.with_min_y(tap.bottom() + AIR);
            caption(ui, rest, "Time signature");
            let row = rest.with_min_y(rest.top() + CAPTION);
            let row = row.with_max_y(row.top() + size::TOUCH);
            let names: Vec<String> = SIGNATURES.iter().map(|(n, d)| format!("{n}/{d}")).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let sig = studio.view().project.time_sig;
            let on = SIGNATURES.iter().position(|s| *s == (sig.num, sig.den));
            if let Some(i) = places(ui, row, "signature", &names, on) {
                let (num, den) = SIGNATURES[i];
                let sig = TimeSig { num, den };
                studio.dispatch(Action::SetTimeSig { sig });
            }

            let rest = area.with_min_y(area.bottom() - CLICK);
            let wide = area.x_range().expand(POPOVER_MARGIN.x);
            divider(ui.painter(), wide, rest.top() - APART / 2.0);
            click_settings(ui, rest, studio);
        });
        close
    }

    fn record_popup(&mut self, ctx: &Context, studio: &mut Studio) -> bool {
        const WAY: f32 = 76.0;
        let size = around(vec2(370.0, 2.0 * WAY + APART + CAPTION + size::TOUCH));
        let anchor = beyond_the_lines(ctx, studio, self.anchors.record);
        let how = RecordHow::of(studio);
        let (picked, close) = popover(ctx, "record", anchor, size, |ui| {
            let area = ui.max_rect();
            let metronome = studio.view().project.metronome;
            let mut picked = false;
            // Whoever wants no count is not counted in, and the name says so.
            let bars = metronome.count_in_bars;
            let first = if bars == 0 { AT_ONCE } else { COUNTED };
            let about = match bars {
                0 => "Recording starts as soon as you tap Record.".to_string(),
                1 => "One bar of clicks, then recording starts.".to_string(),
                n => format!("{n} bars of clicks, then recording starts."),
            };
            let mut row = area.with_max_y(area.top() + WAY);
            for (label, detail, value) in [
                (first, about.as_str(), RecordHow::CountIn),
                (
                    "Start when I play",
                    "No clicks. Your first note starts it.",
                    RecordHow::FirstNote,
                ),
            ] {
                if option(ui, row, label, detail, how == value).clicked() {
                    studio.set_record_on_first_note(value == RecordHow::FirstNote);
                    picked = true;
                }
                row = row.translate(vec2(0.0, WAY));
            }
            let rest = area.with_min_y(row.top() + APART);
            let across = area.x_range().expand(POPOVER_MARGIN.x);
            divider(ui.painter(), across, rest.top() - APART / 2.0);
            caption(ui, rest, "Count-in");
            let row = rest.with_min_y(rest.bottom() - size::TOUCH);
            let names = ["None", "1 bar", "2 bars"];
            let on = metronome.count_in_bars as usize;
            if let Some(i) = places(ui, row, "count-in", &names, on) {
                let metronome = Metronome {
                    count_in_bars: i as u8,
                    ..metronome
                };
                studio.dispatch(Action::SetMetronome { metronome });
            }
            picked
        });
        close || picked
    }

    fn click_popup(&mut self, ctx: &Context, studio: &mut Studio) -> bool {
        let anchor = beyond_the_lines(ctx, studio, self.anchors.click);
        let size = around(vec2(320.0, CLICK));
        let (_, close) = popover(ctx, "click", anchor, size, |ui| {
            click_settings(ui, ui.max_rect(), studio);
        });
        close
    }

    fn tracks_popup(&mut self, ctx: &Context, studio: &mut Studio) -> bool {
        let view = studio.view();
        let tracks = &view.project.tracks;
        let mut items: Vec<Item> = tracks
            .iter()
            .map(|t| {
                let detail = if t.name == t.patch.name {
                    ""
                } else {
                    &t.patch.name
                };
                Item::new(&t.name)
                    .detail(detail)
                    .icon(Icon::of(t.patch.category))
                    .checked(Some(t.id) == view.armed)
            })
            .collect();
        let full = tracks.len() >= MAX_TRACKS;
        let add = Item::new(if full {
            "All 16 tracks are in use"
        } else {
            "Add a track"
        });
        items.push(add.icon(Icon::Plus).enabled(!full));
        let anchor = self.track_words.get().unwrap_or(Rect::ZERO);
        let action = match menu(ctx, "tracks", anchor, &items) {
            Choice::Open => return false,
            Choice::Closed => return true,
            Choice::Picked(i) => match tracks.get(i) {
                Some(track) => Action::ArmTrack { track: track.id },
                None => add_track(studio),
            },
        };
        studio.dispatch(action);
        true
    }
}

/// How loud the click is, and whether it sounds while recording: where the tempo is, and behind a long press on Click.
fn click_settings(ui: &mut Ui, area: Rect, studio: &mut Studio) {
    let mut part = ui.new_child(UiBuilder::new().max_rect(area).id_salt("click"));
    let ui = &mut part;
    let metronome = studio.view().project.metronome;
    if let Some(on_while_recording) = switch(
        ui,
        "Click while recording",
        "Even when the click is off",
        metronome.on_while_recording,
    ) {
        let metronome = Metronome {
            on_while_recording,
            ..metronome
        };
        studio.dispatch(Action::SetMetronome { metronome });
    }
    let words = "Click volume";
    let rest = area.with_min_y(area.top() + SWITCH + 12.0);
    caption(ui, rest, words);
    let rect = rest.with_min_y(rest.bottom() - size::TOUCH);
    let mut volume = metronome.volume;
    let drag = Fader::horizontal(words).at(ui, rect, &mut volume);
    if drag.changed {
        let metronome = Metronome {
            volume,
            ..metronome
        };
        studio.dispatch(Action::SetMetronome { metronome });
    }
    if drag.ended {
        studio.dispatch(Action::EndGesture);
    }
}

/// A new track with the sound of the current one, or the first sound there is.
pub fn add_track(studio: &Studio) -> Action {
    let view = studio.view();
    let mut tracks = view.project.tracks.iter();
    let current = tracks.find(|t| Some(t.id) == view.armed);
    let current = current.map(|t| t.patch.id.clone());
    let first = || studio.catalog().patches.first().map(|p| p.id.clone());
    Action::AddTrack {
        preset: current.or_else(first).unwrap_or_default(),
    }
}

/// True when tapped, and again and again while held.
pub fn repeats(ui: &Ui, button: &Response) -> bool {
    let id = button.id.with("repeats");
    if !button.is_pointer_button_down_on() {
        let repeated = ui.ctx().data_mut(|d| d.remove_temp::<f64>(id)).is_some();
        return button.clicked() && !repeated;
    }
    let (now, since) = ui.input(|i| (i.time, i.pointer.press_start_time().unwrap_or(i.time)));
    let last = ui.ctx().data(|d| d.get_temp::<f64>(id));
    let due = last.map_or(since + 0.4, |last| last + 0.07);
    if now >= due {
        ui.ctx().data_mut(|d| d.insert_temp(id, now));
        ui.ctx().request_repaint_after_secs(0.07);
        return true;
    }
    ui.ctx().request_repaint_after_secs((due - now) as f32);
    false
}

fn type_tempo(ui: &mut Ui, rect: Rect, pad: &mut TempoPad, studio: &mut Studio) -> Response {
    let id = Id::unique("typed tempo");
    let mut text = pad
        .typed
        .clone()
        .unwrap_or_else(|| tempo_words(studio.view().project.tempo));
    let response = text_field(ui, rect, id, &mut text, theme::label(40.0));
    if response.changed() || response.gained_focus() {
        text.retain(|c| c.is_ascii_digit() || matches!(c, '.' | ','));
        text.truncate(5);
        (pad.typed, pad.wrong) = (Some(text), None);
    } else if response.lost_focus() {
        if let Some(text) = pad.typed.take() {
            pad.wrong = what_is_wrong(&text);
            if let Some(bpm) = read_tempo(&text) {
                studio.dispatch(Action::SetTempo { bpm });
            }
        }
    }
    let at = pos2(rect.right() - 16.0, rect.center().y + 8.0);
    let (font, right) = (theme::label(size::LABEL), Align2::RIGHT_CENTER);
    line(ui.painter(), at, right, "bpm", &font, theme::QUIET, 60.0);
    response
}

/// Under a number that can be typed: which there are, or what became of one that does not exist.
pub fn limits(ui: &Ui, rect: Rect, usual: &str, wrong: Option<&str>, field: &Response) {
    let (words, ink) = match wrong {
        Some(wrong) => (wrong, theme::IVORY),
        None => (usual, theme::QUIET),
    };
    let left = Align2::LEFT_CENTER;
    let font = theme::text(size::SMALL);
    let (painter, room) = (ui.painter(), rect.width());
    line(painter, rect.left_center(), left, words, &font, ink, room);
    // It belongs to the field, and is read out when something was wrong.
    ui.ctx()
        .accesskit_node_builder(field.id, |node| node.set_description(words));
    if wrong.is_some() {
        let id = field.id.with("wrong");
        let said = ui.interact(rect, id, Sense::hover());
        said.widget_info(|| WidgetInfo::labeled(Role::Status, true, words));
        aloud(ui, &said, false);
    }
}

fn typed_tempo(text: &str) -> Option<f32> {
    let bpm: f32 = text.replace(',', ".").parse().ok()?;
    let bpm = (bpm * 10.0).round() / 10.0;
    (bpm > 0.0).then_some(bpm)
}

fn read_tempo(text: &str) -> Option<f32> {
    typed_tempo(text).map(|bpm| bpm.clamp(*TEMPO.start(), *TEMPO.end()))
}

/// What to say when what was typed is no tempo that Roadie has. The nearest one is set instead.
fn what_is_wrong(text: &str) -> Option<String> {
    let (from, to) = (TEMPO.start(), TEMPO.end());
    let bpm = typed_tempo(text);
    let how = match bpm {
        None => return Some(format!("Type a number from {from} to {to}.")),
        Some(bpm) if bpm < *from => "slow",
        Some(bpm) if bpm > *to => "fast",
        Some(_) => return None,
    };
    Some(format!(
        "{text} is too {how}. The tempo goes from {from} to {to}."
    ))
}

/// Reacts when the finger or the key lands, not when it lifts, as a drum does. The whole of it can be hit; the ring shows
/// where.
fn tap_pad(ui: &Ui, rect: Rect, taps: usize) -> bool {
    const RING: f32 = 30.0;
    /// A key gives no sign of how long it is down.
    const FLASH: f64 = 0.08;
    let id = ui.unique_id().with("tap");
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Tap the beat"));
    let down = response.is_pointer_button_down_on();
    let struck = down && ui.input(|i| i.pointer.primary_pressed());
    // A key that is held down says so again and again, and is one beat.
    let held = |event: &Event| matches!(event, Event::Key { repeat: true, .. });
    let typed = response.clicked()
        && !response.clicked_by(PointerButton::Primary)
        && !ui.input(|i| i.events.iter().any(held));
    let now = ui.input(|i| i.time);
    if typed {
        ui.ctx().data_mut(|d| d.insert_temp(id, now + FLASH));
    }
    let flash = ui.ctx().data(|d| d.get_temp::<f64>(id)).unwrap_or(0.0) - now;
    if flash > 0.0 {
        ui.ctx().request_repaint_after_secs(flash as f32);
    }
    let hit = answer(ui, id, down || flash > 0.0);
    surface(ui, rect, hit);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    let painter = ui.painter();
    // The pad reaches past the text edge, the ring begins there.
    let center = pos2(rect.left() + Button::AIR + RING + 1.0, rect.center().y);
    let body = theme::IVORY.gamma_multiply(0.9 * hit);
    painter.circle(center, RING, body, stroke(painter, 1.75, theme::IVORY));
    let words = match taps {
        0 => "Tap the beat here",
        1 | 2 => "Keep tapping",
        _ => "Got it. Tap on to refine it",
    };
    let at = pos2(center.x + RING + 22.0, rect.center().y);
    let (font, left) = (theme::label(size::VIEW), Align2::LEFT_CENTER);
    line(
        painter,
        at,
        left,
        words,
        &font,
        theme::IVORY,
        rect.right() - at.x,
    );
    struck || typed
}

/// One of a few ways to do something, with an explanation. The chosen one has a line under it, like every choice.
pub fn option(ui: &Ui, rect: Rect, label: &str, detail: &str, on: bool) -> Response {
    let response = ui.interact(rect, ui.unique_id().with(("option", label)), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, label));
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_description(detail));
    let around = rect.expand2(vec2(POPOVER_MARGIN.x - 4.0, 0.0));
    touched(ui, around, &response);
    if response.has_focus() {
        focus_ring(ui, around);
    }
    let (painter, left, room) = (ui.painter(), Align2::LEFT_CENTER, rect.width());
    let ink = if on { theme::IVORY } else { theme::CHOICE };
    let first = pos2(rect.left(), rect.top() + 22.0);
    let font = theme::label(size::LABEL);
    let word = line(painter, first, left, label, &font, ink, room);
    if on {
        across(painter, word.x_range(), first.y + 15.0, 2.0, ink);
    }
    let below = pos2(rect.left(), first.y + 30.0);
    let font = theme::text(size::BODY);
    line(painter, below, left, detail, &font, theme::QUIET, room);
    response
}

/// For a view that has nothing to show yet: what to do, and the button that does it.
pub fn no_track(ui: &Ui, rect: Rect, studio: &mut Studio) {
    let rect = rect.with_min_x(rect.left() + theme::measures(ui.ctx()).left);
    first_track(ui, rect, "Add a track to start playing", studio);
}

/// What a view needs a track for, from the left edge of `rect`, and the button that adds the first one.
pub fn first_track(ui: &Ui, rect: Rect, words: &str, studio: &mut Studio) {
    let look = theme::measures(ui.ctx());
    let (left, y) = (rect.left(), rect.center().y);
    let (at, from) = (pos2(left, y - 40.0), Align2::LEFT_CENTER);
    // Smaller letters are better than half of the words.
    let largest = if look.wide { 44.0 } else { 38.0 };
    let fits = |s: &f32| line_width(ui.painter(), words, &theme::medium(*s)) <= rect.width();
    let letters = [largest, size::HEADING].into_iter().find(fits);
    let letters = letters.unwrap_or(size::TITLE);
    let (font, ink) = (theme::medium(letters), theme::IVORY);
    line(ui.painter(), at, from, words, &font, ink, rect.width());
    let button = Button::new("Add a track").answer();
    let at = Rect::from_min_size(pos2(left, y + 8.0), button.size(ui));
    if button.at(ui, at).clicked() {
        let action = add_track(studio);
        studio.dispatch(action);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tapping_finds_the_tempo_and_a_pause_starts_over() {
        let mut pad = TempoPad::default();
        assert_eq!(pad.tap(0.0), None);
        assert_eq!(pad.tap(0.7), None);
        assert_eq!(pad.tap(1.4), Some(86.0));
        assert_eq!(pad.tap(2.1), Some(86.0));
        assert_eq!(pad.tap(60.0), None, "a new try");
        assert_eq!(pad.tap(60.5), None);
        assert_eq!(pad.tap(61.0), Some(120.0));
    }

    #[test]
    fn typed_tempos_are_read_kindly() {
        assert_eq!(read_tempo("92"), Some(92.0));
        assert_eq!(read_tempo("92,5"), Some(92.5));
        assert_eq!(read_tempo("9999"), Some(300.0));
        assert_eq!(read_tempo(""), None);
        assert_eq!(read_tempo("0"), None);
    }
}
