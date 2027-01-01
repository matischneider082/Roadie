//! A level as a number: typed, in steps of half a decibel, or back to 0 dB in one tap. All of this opens from the number
//! under a fader, because nearly every fader stands somewhere else than at 0 dB, and a stray tap must not lose a level.

use super::level::{decibels, fader_position, fader_words};
use crate::{
    theme::{self, size},
    ui::{
        frame::{caption, limits, repeats, CAPTION},
        widgets::{icon_button, line, popover, text_field, Button, Icon, POPOVER_MARGIN},
    },
};
use eframe::egui::{pos2, vec2, Align2, Context, Id, Key, Rect, Ui};
use rh_model::{fader_gain, TrackId};

/// The loudest that a fader goes.
const MOST: f32 = 6.0;
/// The steps begin here, and below it is nothing.
const LEAST: f32 = -60.0;

/// The panel of one fader, as long as it is open.
pub struct Typed {
    /// The track, or nothing for the whole song.
    pub whose: Option<TrackId>,
    /// What stands in the field once somebody has changed it.
    text: Option<String>,
    /// What was wrong with what was typed last.
    wrong: Option<&'static str>,
    /// The field is to get the keys: at first, and again after a mistake.
    ready: bool,
}

impl Typed {
    /// With `keys` one can type at once. For a finger that would bring up the touch keyboard before anybody wants it.
    pub fn new(whose: Option<TrackId>, keys: bool) -> Self {
        Self {
            whose,
            text: None,
            wrong: None,
            ready: keys,
        }
    }

    /// Show it for a fader that stands at `position`. `name` says which one it is, and `number` is where it opened from.
    /// Returns the new position, if there is one, and whether to go on.
    pub fn show(
        &mut self,
        ctx: &Context,
        name: &str,
        number: Rect,
        position: f32,
    ) -> (Option<f32>, bool) {
        const SIDE: f32 = 64.0;
        const LIMITS: f32 = 22.0;
        const AIR: f32 = 12.0;
        let high = CAPTION + SIDE + LIMITS + AIR + size::TOUCH;
        let size = vec2(344.0, high) + 2.0 * POPOVER_MARGIN;
        let escaped = ctx.input(|i| i.key_pressed(Key::Escape));
        if escaped {
            // The field loses the keys now, and must not take that for an answer.
            self.text = None;
        }
        let mut now = position;
        let (done, close) = popover(ctx, name, number, size, |ui| {
            let area = ui.max_rect();
            caption(ui, area, name);
            let row = area.with_min_y(area.top() + CAPTION);
            let row = row.with_max_y(row.top() + SIDE);
            let quieter = row.with_max_x(row.left() + SIDE);
            let louder = row.with_min_x(row.right() - SIDE);
            let across = quieter.right() + 12.0..=louder.left() - 12.0;
            let field = Rect::from_x_y_ranges(across, row.y_range());
            // First, so that the keys come to it first.
            let done = self.field(ui, field, &mut now);
            for (rect, icon, name, up) in [
                (quieter, Icon::Minus, "Quieter", false),
                (louder, Icon::Plus, "Louder", true),
            ] {
                let button = icon_button(icon, name).icon_size(32.0).at(ui, rect);
                if repeats(ui, &button) {
                    self.take(&mut now);
                    now = fader_position(stepped(decibels(fader_gain(now)), up));
                    self.wrong = None;
                }
            }
            let foot = area.with_min_y(area.bottom() - size::TOUCH);
            let back = Button::new("Back to 0 dB")
                .icon(Icon::Reset)
                .enabled(now != UNITY || self.text.is_some())
                .left();
            let wide = back.size(ui).x;
            // Its sign begins where the lines above it do.
            let at =
                Rect::from_min_size(foot.min - vec2(Button::AIR, 0.0), vec2(wide, size::TOUCH));
            if back.at(ui, at).clicked() {
                (now, self.text, self.wrong) = (UNITY, None, None);
                return true;
            }
            done
        });
        if close && !escaped {
            // A tap beside it is as good as Enter.
            self.take(&mut now);
        }
        ((now != position).then_some(now), !(done || close))
    }

    /// Returns whether Enter was pressed after something that makes sense.
    fn field(&mut self, ui: &mut Ui, rect: Rect, now: &mut f32) -> bool {
        let id = Id::unique("typed level");
        let shown = || fader_words(*now).trim_end_matches(" dB").to_string();
        let mut text = self.text.clone().unwrap_or_else(shown);
        if self.ready {
            // Before the field is shown, so that it selects what stands there.
            ui.memory_mut(|m| m.request_focus(id));
        }
        let field = text_field(ui, rect, id, &mut text, theme::label(34.0));
        // Not yet in the frame of the click that has opened the panel: whatever is clicked beside it takes the keys from
        // a field.
        self.ready &= !field.has_focus();
        if field.changed() {
            let short = text.chars().take(12).collect();
            (self.text, self.wrong) = (Some(short), None);
        }
        let mut done = false;
        if field.lost_focus() {
            self.take(now);
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                done = self.wrong.is_none();
                self.ready = !done;
            }
        }
        let at = pos2(rect.right() - 16.0, rect.center().y + 6.0);
        let (font, right) = (theme::label(size::LABEL), Align2::RIGHT_CENTER);
        line(ui.painter(), at, right, "dB", &font, theme::QUIET, 60.0);
        let below = pos2(rect.left() + 14.0, rect.bottom());
        let below = Rect::from_min_size(below, vec2(ui.max_rect().right() - below.x, 22.0));
        limits(ui, below, "Off to +6 dB", self.wrong, &field);
        done
    }

    /// Set what was typed, if somebody has typed anything.
    fn take(&mut self, now: &mut f32) {
        let Some(text) = self.text.take() else {
            return;
        };
        match read(&text) {
            Ok(db) => (*now, self.wrong) = (fader_position(db), None),
            Err(wrong) => self.wrong = Some(wrong),
        }
    }
}

/// Where 0 dB is.
pub const UNITY: f32 = 0.8;

/// The next half of a decibel, up or down.
fn stepped(db: f32, up: bool) -> f32 {
    // What is written is rounded, and a step goes on from there.
    let halves = (db * 10.0).round() / 5.0;
    let next = if up {
        ((halves + 0.1).floor() + 1.0) / 2.0
    } else {
        ((halves - 0.1).ceil() - 1.0) / 2.0
    };
    match up {
        true => next.clamp(LEAST, MOST),
        false if next < LEAST => f32::NEG_INFINITY,
        false => next,
    }
}

/// The decibels that somebody means who types this, or what to say about it.
fn read(text: &str) -> Result<f32, &'static str> {
    let plain = text
        .to_lowercase()
        .replace(['\u{2212}', '\u{2013}'], "-")
        .replace(',', ".")
        .replace(' ', "");
    let plain = plain.trim_end_matches("db");
    if plain == "off" {
        return Ok(f32::NEG_INFINITY);
    }
    let db = match plain.parse::<f32>() {
        Ok(db) if !db.is_nan() => (db * 10.0).round() / 10.0,
        _ => return Err("Type a number up to +6, or Off."),
    };
    if db > MOST {
        return Err("Too much. A fader goes up to +6 dB.");
    }
    // Quieter than this is written "Off", and then it should be.
    Ok(if db < -80.0 { f32::NEG_INFINITY } else { db })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_read_as_it_is_meant() {
        for (text, db) in [
            ("-3", -3.0),
            ("\u{2212}7.5", -7.5),
            ("\u{2013}7,5 dB", -7.5),
            (" - 3 ", -3.0),
            ("+2", 2.0),
            ("4DB", 4.0),
            ("6", 6.0),
            ("0", 0.0),
            ("-3.04", -3.0),
            ("Off", f32::NEG_INFINITY),
            ("-inf", f32::NEG_INFINITY),
            ("-200", f32::NEG_INFINITY),
        ] {
            assert_eq!(read(text), Ok(db), "{text}");
            // And what it does is what is written under the fader afterwards.
            let again = fader_words(fader_position(db));
            assert_eq!(again == "Off", db == f32::NEG_INFINITY, "{text}: {again}");
        }
        for text in ["", "dB", "loud", "nan", "3 4 x", "--3"] {
            let said = read(text).unwrap_err();
            assert_eq!(said, "Type a number up to +6, or Off.", "{text}");
        }
        for text in ["6.1", "12 dB", "+9", "inf"] {
            let said = read(text).unwrap_err();
            assert_eq!(said, "Too much. A fader goes up to +6 dB.", "{text}");
        }
    }

    #[test]
    fn a_step_goes_to_the_next_half_and_stops_at_the_ends() {
        for (from, down, up) in [
            (-7.5, -8.0, -7.0),
            (-7.3, -7.5, -7.0),
            (-0.1, -0.5, 0.0),
            (0.0, -0.5, 0.5),
            (5.8, 5.5, 6.0),
            (6.0, 5.5, 6.0),
            (-60.0, f32::NEG_INFINITY, -59.5),
            (-71.0, f32::NEG_INFINITY, -60.0),
            (f32::NEG_INFINITY, f32::NEG_INFINITY, -60.0),
        ] {
            assert_eq!(stepped(from, false), down, "down from {from}");
            assert_eq!(stepped(from, true), up, "up from {from}");
            // From where the fader really stands, which is not exactly that.
            let there = decibels(fader_gain(fader_position(from)));
            assert_eq!(stepped(there, false), down, "down from {there}");
            assert_eq!(stepped(there, true), up, "up from {there}");
        }
    }
}
