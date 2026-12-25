//! Small panels that open from the first line, and the menu of the tracks.

use super::{tempo_words, RecordHow, Shell};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::widgets::{
        focus_ring, icon_button, line, menu,
        paint::{answer, divider, stroke, surface},
        places, popover, switch, text_field, Button, Choice, Fader, Icon, Item, Statement,
        POPOVER_MARGIN,
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Context, Id, Rect, Response, Sense, Ui, Vec2, WidgetInfo,
};
use rh_model::{Action, Metronome, TimeSig, MAX_TRACKS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popup {
    Tempo,
    Record,
    Click,
    Tracks,
}

const SIGNATURES: [(u8, u8); 7] = [(2, 4), (3, 4), (4, 4), (5, 4), (6, 8), (7, 8), (12, 8)];
pub const TEMPO: std::ops::RangeInclusive<f32> = 30.0..=300.0;

/// Tapping the beat, and the number while it is typed.
#[derive(Default)]
pub struct TempoPad {
    taps: Vec<f64>,
    typed: Option<String>,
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
const CAPTION: f32 = 26.0;

/// A panel with this much inside.
fn around(content: Vec2) -> Vec2 {
    content + 2.0 * POPOVER_MARGIN
}

/// Quiet words above a control, at the top of this part of a panel.
fn caption(ui: &Ui, rect: Rect, words: &str) {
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

impl Shell {
    /// Show whatever is open. Call after everything else has been drawn.
    pub fn popups(&mut self, ctx: &Context, studio: &mut Studio, popup: &mut Option<Popup>) {
        let close = match popup {
            None => return,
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
    }

    fn tempo_popup(&mut self, ctx: &Context, studio: &mut Studio) -> bool {
        const SIDE: f32 = 64.0;
        let size = around(vec2(
            420.0,
            SIDE + 14.0 + PAD + 14.0 + CAPTION + size::TOUCH,
        ));
        let pad = &mut self.tempo;
        let (_, close) = popover(ctx, "tempo", self.anchors.tempo, size, |ui| {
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
                    pad.typed = None;
                }
            }
            let across = minus.right() + 12.0..=plus.left() - 12.0;
            type_tempo(
                ui,
                Rect::from_x_y_ranges(across, row.y_range()),
                pad,
                studio,
            );

            let top = row.bottom() + 14.0;
            let tap = Rect::from_x_y_ranges(area.x_range().expand(12.0), top..=top + PAD);
            if tap_pad(ui, tap, pad.taps.len()) {
                let time = ui.input(|i| i.time);
                if let Some(bpm) = pad.tap(time) {
                    studio.dispatch(Action::SetTempo { bpm });
                    pad.typed = None;
                }
            }

            let rest = area.with_min_y(tap.bottom() + 14.0);
            caption(ui, rest, "Beats in a bar");
            let row = rest.with_min_y(rest.bottom() - size::TOUCH);
            let names: Vec<String> = SIGNATURES.iter().map(|(n, d)| format!("{n}/{d}")).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let sig = studio.view().project.time_sig;
            let on = SIGNATURES.iter().position(|s| *s == (sig.num, sig.den));
            if let Some(i) = places(ui, row, "signature", &names, on) {
                let (num, den) = SIGNATURES[i];
                let sig = TimeSig { num, den };
                studio.dispatch(Action::SetTimeSig { sig });
            }
        });
        close
    }

    fn record_popup(&mut self, ctx: &Context, studio: &mut Studio) -> bool {
        const WAY: f32 = 68.0;
        let size = around(vec2(370.0, 2.0 * WAY + 28.0 + CAPTION + size::TOUCH));
        let how = RecordHow::of(studio);
        let (picked, close) = popover(ctx, "record", self.anchors.record, size, |ui| {
            let area = ui.max_rect();
            let metronome = studio.view().project.metronome;
            let mut picked = false;
            let bars = match metronome.count_in_bars {
                0 => "Recording starts at once.".to_string(),
                1 => "One bar of clicks, then recording starts.".to_string(),
                n => format!("{n} bars of clicks, then recording starts."),
            };
            let mut row = area.with_max_y(area.top() + WAY);
            for (label, detail, value) in [
                ("Count me in", bars.as_str(), RecordHow::CountIn),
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
            let rest = area.with_min_y(row.top() + 28.0);
            let across = area.x_range().expand(POPOVER_MARGIN.x);
            divider(ui.painter(), across, rest.top() - 14.0);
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
        const SWITCH: f32 = 66.0;
        let size = around(vec2(320.0, SWITCH + 12.0 + CAPTION + size::TOUCH));
        let (_, close) = popover(ctx, "click", self.anchors.click, size, |ui| {
            let area = ui.max_rect();
            let metronome = studio.view().project.metronome;
            let set = |studio: &mut Studio, metronome| {
                studio.dispatch(Action::SetMetronome { metronome });
            };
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
                set(studio, metronome);
            }
            let words = "Click volume";
            let rest = area.with_min_y(area.top() + SWITCH + 12.0);
            caption(ui, rest, words);
            let rect = rest.with_min_y(rest.bottom() - size::TOUCH);
            let mut volume = metronome.volume;
            let drag = Fader::horizontal(words).at(ui, rect, &mut volume);
            if drag.changed {
                set(
                    studio,
                    Metronome {
                        volume,
                        ..metronome
                    },
                );
            }
            if drag.ended {
                studio.dispatch(Action::EndGesture);
            }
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

fn type_tempo(ui: &mut Ui, rect: Rect, pad: &mut TempoPad, studio: &mut Studio) {
    let id = Id::unique("typed tempo");
    let mut text = pad
        .typed
        .clone()
        .unwrap_or_else(|| tempo_words(studio.view().project.tempo));
    let response = text_field(ui, rect, id, &mut text, theme::label(40.0));
    if response.changed() || response.gained_focus() {
        text.retain(|c| c.is_ascii_digit() || matches!(c, '.' | ','));
        text.truncate(5);
        pad.typed = Some(text);
    } else if response.lost_focus() {
        if let Some(bpm) = pad.typed.take().and_then(|t| read_tempo(&t)) {
            studio.dispatch(Action::SetTempo { bpm });
        }
    }
    let at = pos2(rect.right() - 16.0, rect.center().y + 8.0);
    let (font, right) = (theme::label(size::LABEL), Align2::RIGHT_CENTER);
    line(ui.painter(), at, right, "bpm", &font, theme::QUIET, 60.0);
}

fn read_tempo(text: &str) -> Option<f32> {
    let bpm: f32 = text.replace(',', ".").parse().ok()?;
    let bpm = (bpm * 10.0).round() / 10.0;
    (bpm > 0.0).then(|| bpm.clamp(*TEMPO.start(), *TEMPO.end()))
}

/// Reacts when the finger lands, not when it lifts, as a drum does. The whole of it can be hit; the ring shows where.
fn tap_pad(ui: &Ui, rect: Rect, taps: usize) -> bool {
    const RING: f32 = 30.0;
    let id = ui.unique_id().with("tap");
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Tap the beat"));
    let down = response.is_pointer_button_down_on();
    let hit = answer(ui, id, down);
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
    down && ui.input(|i| i.pointer.primary_pressed())
}

/// One of a few ways to do something, with an explanation. The lamp before it hangs left of `rect`.
pub fn option(ui: &Ui, rect: Rect, label: &str, detail: &str, on: bool) -> Response {
    let response = ui.interact(rect, ui.unique_id().with(("option", label)), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, label));
    let place = Statement::new(ui, label, detail, rect.width());
    place.paint(ui, rect, &response, true, on);
    response
}

/// For views that have nothing to show yet: what to do, and the button that does it.
pub fn no_track(ui: &Ui, rect: Rect, studio: &mut Studio) {
    let look = theme::measures(ui.ctx());
    let left = rect.left() + look.left;
    let y = rect.center().y;
    let font = theme::medium(if look.wide { 44.0 } else { 38.0 });
    let (at, from) = (pos2(left, y - 40.0), Align2::LEFT_CENTER);
    let words = "Add a track to start playing";
    line(
        ui.painter(),
        at,
        from,
        words,
        &font,
        theme::IVORY,
        rect.right() - left,
    );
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
