//! Things that look like the guitar: its switch, its strings, and the frets of the remote.

use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        frame::{note_name, note_names},
        widgets::{focus_ring, form, gauge, line, paint, paint_swing, Button},
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Color32, Pos2, Rangef, Rect, Sense, StrokeKind, Ui,
    WidgetInfo,
};
use rh_model::{GuitarMode, ModeSetting, RemoteCommand, STRINGS};

/// Six thin meters, the high e on top.
pub fn string_meters(ui: &mut Ui, studio: &Studio) {
    let area = form::row(ui, 6.0 * 30.0 + 20.0);
    let painter = ui.painter();
    let tuning = studio.view().input.tuning;
    for (i, key) in tuning.into_iter().enumerate() {
        let string = i as u8 + 1;
        let live = studio.status().strings[i];
        let color = theme::string_color(string);
        let y = area.top() + 10.0 + (i as f32 + 0.5) * 30.0;
        let font = theme::label(size::LABEL);
        let open = note_names(key);
        let at = pos2(area.left(), y);
        line(painter, at, Align2::LEFT_CENTER, open, &font, color, 40.0);
        let across = Rangef::new(area.left() + 34.0, area.right() - 150.0);
        let thick = gauge(string);
        paint::across(painter, across, y, thick, theme::at_rest(color));
        if !live.on {
            continue;
        }
        // Real picking is far softer than a keyboard's 127, most of it between 10 and 50.
        let hard = (live.vel as f32 / 64.0).min(1.0).sqrt();
        let share = (hard * live.level).clamp(0.02, 1.0);
        // It swings as wide as it is loud.
        let (from, to) = (pos2(across.min, y), pos2(across.max, y));
        paint_swing(painter, from, to, 13.0 * share, color);
        paint::across(painter, across, y, thick + 0.6, color);
        let place = match live.fret {
            0 => "open".to_string(),
            n => format!("fret {n}"),
        };
        let at = pos2(area.right() - 132.0, y);
        let note = note_name(live.key);
        let first = line(
            painter,
            at,
            Align2::LEFT_CENTER,
            &note,
            &font,
            theme::IVORY,
            50.0,
        );
        let at = pos2(first.left() + 48.0, y);
        let font = theme::text(size::BODY);
        line(
            painter,
            at,
            Align2::LEFT_CENTER,
            &place,
            &font,
            theme::QUIET,
            80.0,
        );
    }
}

/// Auto, and next to it the three-position slide switch as it is on the guitar.
/// `found` is where the guitar has it, once known; it is shown while the choice is automatic.
pub fn mode_switch(
    ui: &mut Ui,
    mode: ModeSetting,
    found: Option<GuitarMode>,
) -> Option<ModeSetting> {
    let row = form::row(ui, 108.0);
    let auto = Rect::from_min_size(row.min + vec2(-26.0, 8.0), vec2(170.0, 64.0));
    let mut picked = None;
    let button = Button::new("Automatic");
    let on = mode == ModeSetting::Auto;
    if button.lamp(on).left().at(ui, auto).clicked() {
        picked = Some(ModeSetting::Auto);
    }

    let body = Rect::from_min_max(pos2(auto.right() + 24.0, row.top()), row.max);
    let painter = ui.painter();
    let slot = Rect::from_min_size(body.min + vec2(0.0, 8.0), vec2(body.width(), 64.0));
    // The slot, as it is on the guitar: one line around it.
    let edge = paint::stroke(painter, 1.5, theme::ENGRAVED);
    painter.rect_stroke(slot, 32, edge, StrokeKind::Inside);
    let step = slot.width() / 3.0;
    let positions = [
        (ModeSetting::Single, GuitarMode::Single, "I", "Mode I"),
        (ModeSetting::Multi, GuitarMode::Multi, "II", "Mode II"),
        (ModeSetting::Mpe, GuitarMode::Mpe, "III", "Mode III"),
    ];
    for (i, (value, there, numeral, name)) in positions.into_iter().enumerate() {
        let x = slot.left() + step * i as f32;
        let cell = Rect::from_min_size(pos2(x, slot.top()), vec2(step, row.bottom() - slot.top()));
        let response = ui.interact(cell, ui.unique_id().with(("mode", i)), Sense::click());
        let on = mode == value;
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
        if response.clicked() {
            picked = Some(value);
        }
        let middle = pos2(cell.center().x, slot.center().y);
        let follows = mode == ModeSetting::Auto && found == Some(there);
        if on || follows {
            // The knob, ridged for the fingertip. Like every control it is a line, and nothing is filled.
            let knob = Rect::from_center_size(middle, vec2(step - 12.0, 52.0));
            let ink = if on { theme::IVORY } else { theme::QUIET };
            let edge = paint::stroke(painter, 2.0, ink);
            painter.rect_stroke(knob, 26, edge, StrokeKind::Inside);
            let mut ridges = paint::Lines::new(painter);
            for n in -2..=2 {
                let x = middle.x + n as f32 * 6.0;
                ridges.down(x, middle.y - 11.0..=middle.y + 11.0, 1.5, ink);
            }
            ridges.paint(painter);
        } else {
            let hot = response.is_pointer_button_down_on();
            let ink = if hot { theme::IVORY } else { theme::ENGRAVED };
            painter.circle_filled(middle, 3.5, ink);
        }
        if response.has_focus() {
            focus_ring(ui, cell);
        }
        let lit = on || follows;
        let ink = if lit { theme::IVORY } else { theme::QUIET };
        let at = pos2(middle.x, slot.bottom() + 18.0);
        let font = theme::label(size::TITLE);
        line(
            painter,
            at,
            Align2::CENTER_CENTER,
            numeral,
            &font,
            ink,
            step,
        );
    }
    picked
}

/// The frets that are buttons, and the strings, in the order of the drawing: the A string is above the low E.
const FRETS: std::ops::RangeInclusive<u8> = 15..=20;
const BUTTONS: [u8; 2] = [5, 6];

/// What a fret does, in as few words as fit below it.
fn does(string: u8, fret: u8) -> &'static str {
    use RemoteCommand::*;
    match rh_guitar::remote_command(string, fret) {
        Some(Capture) => "Capture",
        Some(PrevSound) => "Previous sound",
        Some(NextSound) => "Next sound",
        Some(Undo) => "Undo",
        Some(PlayStop) => "Play or stop",
        Some(Record) => "Record",
        Some(Stomp1) => "Leveler",
        Some(Stomp2) => "Dirt",
        Some(Stomp3) => "Amp",
        Some(Stomp4) => "Motion",
        Some(Stomp5) => "Echo",
        Some(Stomp6) => "Space",
        _ => "",
    }
}

/// The top of the neck, with what each fret does on the two lowest strings.
pub fn remote_neck(ui: &mut Ui, on: bool) {
    const NUMBERS: f32 = 26.0;
    const BOARD: f32 = 126.0;
    /// Of the line with the footswitches, and of a line of words.
    const FIRST: f32 = 30.0;
    const LINE: f32 = 21.0;
    // "Previous sound" takes two lines.
    let area = form::row(ui, NUMBERS + BOARD + 16.0 + FIRST + 2.0 * LINE);
    let painter = ui.painter();
    let corner = area.min + vec2(0.0, NUMBERS);
    let board = Rect::from_min_size(corner, vec2(area.width(), BOARD));
    painter.rect_filled(board, 0, theme::NECK);
    let count = FRETS.count() as f32;
    let step = board.width() / count;
    let row = board.height() / STRINGS as f32;
    let fade = |c: Color32| {
        if on {
            c
        } else {
            c.lerp_to_gamma(theme::GROUND, 0.6)
        }
    };
    let middle = |i: usize| board.left() + step * (i as f32 + 0.5);
    for (i, fret) in FRETS.enumerate() {
        if i > 0 {
            let x = board.left() + step * i as f32;
            paint::down(painter, x, board.y_range(), 1.0, theme::HAIR);
        }
        if matches!(fret, 15 | 17 | 19) {
            let at = pos2(middle(i), board.center().y);
            painter.circle_filled(at, 3.0, theme::ENGRAVED);
        }
        let at = pos2(middle(i), area.top() + NUMBERS / 2.0 - 2.0);
        let (font, ink) = (theme::label(size::LABEL), fade(theme::QUIET));
        painter.text(at, Align2::CENTER_CENTER, fret, font, ink);
    }
    let y = |string: u8| board.top() + (string as f32 - 0.5) * row;
    for string in 1..=STRINGS as u8 {
        let color = theme::string_color(string);
        let ink = if BUTTONS.contains(&string) {
            fade(color)
        } else {
            color.lerp_to_gamma(theme::GROUND, 0.7)
        };
        paint::across(painter, board.x_range(), y(string), gauge(string), ink);
    }
    let words = [16.0 + FIRST / 2.0 - 4.0, 16.0 + FIRST + LINE / 2.0];
    for (string, down) in BUTTONS.into_iter().zip(words) {
        let ink = fade(theme::string_color(string));
        for (i, fret) in FRETS.enumerate() {
            painter.circle_filled(pos2(middle(i), y(string)), 8.0, ink);
            let at = pos2(middle(i), board.bottom() + down);
            named(
                ui,
                at,
                step - 6.0,
                does(string, fret),
                ink,
                fade(theme::IVORY),
            );
        }
    }
}

/// What a fret does, with the colour of its string beside it. Long names go on in a second line.
fn named(ui: &Ui, at: Pos2, room: f32, words: &str, mark: Color32, ink: Color32) {
    const MARK: f32 = 14.0;
    let font = theme::label(size::DENSE);
    let painter = ui.painter();
    let text = painter.layout(words.into(), font.clone(), ink, room - MARK);
    let left = at.x - (text.size().x + MARK) / 2.0;
    painter.circle_filled(pos2(left + 4.0, at.y), 4.0, mark);
    painter.galley(pos2(left + MARK, at.y - 10.5), text, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fret_that_is_a_button_is_drawn() {
        for string in 1..=6 {
            for fret in 0..=24 {
                let button = rh_guitar::remote_command(string, fret).is_some();
                let drawn = BUTTONS.contains(&string) && FRETS.contains(&fret);
                assert_eq!(button, drawn, "string {string}, fret {fret}");
                assert_eq!(button, !does(string, fret).is_empty(), "{string}, {fret}");
            }
        }
        assert_eq!(does(5, 15), "Leveler");
        assert_eq!(does(6, 20), "Record");
    }
}
