//! How notes and strings are read: tuning, capo, clean-up, velocity feel, bends and string mapping.

use super::{choice, set, setup::tuner_button};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        frame::note_name,
        widgets::{form, gauge, icon_button, line, paint, switch, Icon},
    },
};
use eframe::egui::{pos2, vec2, Align2, Rect, Ui};
use rh_model::{Cleanup, PickFeel, StringOrder, STRINGS};

/// Open strings, the high e first.
const TUNINGS: [([u8; STRINGS], &str, &str); 5] = [
    ([64, 59, 55, 50, 45, 40], "Standard", ""),
    ([64, 59, 55, 50, 45, 38], "Drop D", ""),
    ([63, 58, 54, 49, 44, 39], "Half step down", ""),
    ([62, 57, 55, 50, 45, 38], "DADGAD", ""),
    ([62, 59, 55, 50, 43, 38], "Open G", ""),
];

/// Returns true when the player wants the tuner.
pub fn show(ui: &mut Ui, studio: &mut Studio) -> bool {
    let top = ui.cursor().min;
    let end = pos2(top.x + ui.available_width(), top.y + size::TOUCH / 2.0);
    let to_tuner = tuner_button(ui, end, Align2::RIGHT_CENTER);
    ui.add_space(11.0);
    form::heading(ui, "Tuning", true);
    ui.add_space(11.0);
    let config = studio.view().input;
    if let Some(tuning) = choice(ui, "tuning", &TUNINGS, config.tuning) {
        set(studio, |c| c.tuning = tuning);
    }
    if let Some(tuning) = strings(ui, config.tuning) {
        set(studio, |c| c.tuning = tuning);
    }

    form::heading(ui, "Capo", false);
    let row = form::row(ui, 56.0);
    let words = match config.transpose {
        0 => "No capo".to_string(),
        n => format!(
            "{} {} {}",
            n.abs(),
            if n.abs() == 1 { "fret" } else { "frets" },
            if n > 0 { "higher" } else { "lower" }
        ),
    };
    let rect = stepper_place(row);
    let capo = config.transpose;
    let step = form::stepper(ui, rect, "Capo", &words, capo > -12, capo < 12);
    if step != 0 {
        set(studio, |c| c.transpose = capo + step as i8);
    }

    form::heading(ui, "Clean-up", false);
    let options = [
        (
            Cleanup::Off,
            "Off",
            "You hear everything your controller sends, stray notes too.",
        ),
        (
            Cleanup::Light,
            "Light",
            "Keeps soft notes. Drops only what you clearly did not mean.",
        ),
        (
            Cleanup::Medium,
            "Medium",
            "Removes most stray notes. Very soft playing may lose some.",
        ),
        (
            Cleanup::Strong,
            "Strong",
            "Only clear notes get through. For a firm hand.",
        ),
    ];
    if let Some(cleanup) = choice(ui, "clean-up", &options, config.cleanup) {
        set(studio, |c| c.cleanup = cleanup);
    }

    form::heading(ui, "Feel", false);
    let options = [
        (
            PickFeel::Auto,
            "Automatic",
            "Learns how hard you play, and gives you the whole range from soft to loud.",
        ),
        (PickFeel::Soft, "Soft", "Light playing still speaks up."),
        (PickFeel::Natural, "Natural", "As hard as you play it."),
        (PickFeel::Firm, "Firm", "Loud notes need a firm touch."),
        (PickFeel::Even, "Even", "Every note is equally loud."),
    ];
    if let Some(feel) = choice(ui, "feel", &options, config.feel) {
        set(studio, |c| c.feel = feel);
    }
    if let Some(envelope) = switch(
        ui,
        "Notes follow the string",
        "Notes swell and fade with each string in MPE mode (III).",
        config.envelope,
    ) {
        set(studio, |c| c.envelope = envelope);
    }

    form::heading(ui, "Bends", false);
    let about = "How many frets a full bend covers. Change it only if bends sound out of tune.";
    let options = [
        (None, "Automatic", "Set by your controller."),
        (Some(2.0), "2", about),
        (Some(12.0), "12", about),
        (Some(24.0), "24", about),
        (Some(48.0), "48", about),
    ];
    if let Some(range) = choice(ui, "bend range", &options, config.bend_range) {
        set(studio, |c| c.bend_range = range);
    }

    form::heading(ui, "String order", false);
    let status = studio.status();
    let found = match (status.mode_known, status.high_first) {
        (false, _) => "Detected automatically as soon as you play.",
        (true, true) => "Detected automatically: your guitar counts from the high string.",
        (true, false) => "Detected automatically: your guitar counts from the low string.",
    };
    let about = "Change it only if the strings light up the wrong way round.";
    let options = [
        (StringOrder::Auto, "Automatic", found),
        (StringOrder::HighFirst, "High string first", about),
        (StringOrder::LowFirst, "Low string first", about),
    ];
    if let Some(order) = choice(ui, "string order", &options, config.string_order) {
        set(studio, |c| c.string_order = order);
    }

    form::heading(ui, "First channel", false);
    let row = form::row(ui, 56.0);
    let rect = stepper_place(row);
    let first = config.first_channel;
    let words = first.to_string();
    let step = form::stepper(ui, rect, "First channel", &words, first > 1, first < 16);
    if step != 0 {
        let channel = (first as i32 + step) as u8;
        set(studio, |c| c.first_channel = channel);
    }
    form::note(
        ui,
        "Used in modes I and II when your controller does not start on channel 1.",
    );
    to_tuner
}

/// For two buttons with a value between them. The glyph of the first one begins at the text edge.
fn stepper_place(row: Rect) -> Rect {
    let before = (row.height() - 24.0) / 2.0;
    Rect::from_min_size(row.min - vec2(before, 0.0), vec2(300.0, row.height()))
}

/// Individual open-string pitch controls, ordered from low E on the left to high e on the right.
fn strings(ui: &mut Ui, tuning: [u8; STRINGS]) -> Option<[u8; STRINGS]> {
    const RANGE: std::ops::RangeInclusive<u8> = 28..=76;
    let row = form::row(ui, 156.0);
    let mut changed = None;
    for (rect, string) in form::cells::<STRINGS>(row).into_iter().zip((1..=6u8).rev()) {
        let i = string as usize - 1;
        let key = tuning[i];
        let button =
            |top: f32| Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), size::TOUCH));
        for (at, icon, name, by) in [
            (button(rect.top()), Icon::ChevronUp, "Higher", 1),
            (
                button(rect.bottom() - size::TOUCH),
                Icon::ChevronDown,
                "Lower",
                -1,
            ),
        ] {
            let next = (key as i8 + by) as u8;
            let name = format!("String {string}, {}", name.to_lowercase());
            let button = icon_button(icon, &name).enabled(RANGE.contains(&next));
            if button.at(ui, at).clicked() {
                let mut tuning = tuning;
                tuning[i] = next;
                changed = Some(tuning);
            }
        }
        let font = theme::label(size::TITLE);
        let at = pos2(rect.center().x, rect.center().y - 2.0);
        let name = note_name(key);
        line(
            ui.painter(),
            at,
            Align2::CENTER_CENTER,
            &name,
            &font,
            theme::IVORY,
            rect.width(),
        );
        // As thick as the string.
        let across = rect.center().x - 16.0..=rect.center().x + 16.0;
        let ink = theme::string_color(string);
        paint::across(
            ui.painter(),
            across,
            rect.center().y + 16.0,
            gauge(string),
            ink,
        );
    }
    changed
}
