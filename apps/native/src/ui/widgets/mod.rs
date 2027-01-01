//! The controls every view is made of, for fingers first and for mouse and keyboard as well. They are drawn by the
//! rules of docs/develop/look.md, so that a view is mostly placement.
//!
//! | | |
//! |---|---|
//! | [`Places`], [`places`] | where you are: words with a line under the chosen one |
//! | [`Button`], [`icon_button`] | tap; a deed, an answer, or a switch with a lamp |
//! | [`switch`], [`Statement`] | on or off, or one of a few ways, with an explanation |
//! | [`Fader`] | drag; a handle on a line, or a tall column with its number and name |
//! | [`Knob`] | drag; a ring with its name below |
//! | [`footswitch`], [`signal`] | the pedalboard's rings and the line through them |
//! | [`paint_name`], [`Entry`], [`scrolling`] | names in a list, with or without something about them |
//! | [`text_field`] | type one line |
//! | [`Sheet`] | a panel from the side |
//! | [`menu`], [`choices`], [`popover`], [`confirm`], [`ask`] | open on top; `choices` has room for descriptions |
//! | [`form`] | headings, notes and rows for the inside of a sheet |
//! | [`Fretboard`] | the strings, wherever they are shown |
//! | [`paint`] | the ground, lamps, hairlines, and what shows under a finger |
//! | [`Icon`] | icons in thin lines |
//! | [`line`], [`headline`] | one line of text that never runs out of its space |
//! | [`balanced`] | a sentence on several lines of about the same length |
//! | [`long_pressed`] | hold to get more |
//!
//! Most of them take the exact rectangle (`at(ui, rect)`), which is what can be touched, because the views calculate
//! their own layout; [`Button::show`] and [`switch`] follow the layout of the `Ui`. They dispatch nothing: they
//! say what happened, and the caller talks to the `Studio`.
//!
//! Widgets are told apart by their label and the `Ui` they are in. When the same label appears more
//! than once, for example on every track, add `.tag(track.id)`.

mod button;
#[cfg(test)]
pub(in crate::ui) mod by_keyboard;
mod fader;
mod focus;
mod footswitch;
pub mod form;
mod icons;
mod knob;
pub mod paint;
mod places;
mod rows;
mod sheet;
mod slide;
mod strings;

pub use button::{
    chevron, field, icon_button, in_words, long_pressed, switch, switch_if, text_field, Button,
    Statement,
};
pub use fader::{Dragged, Fader};
pub(in crate::ui) use focus::among;
pub use footswitch::{empty_ring, footswitch, plain_ring, signal, Stop, RING};
pub use icons::{square, station_mark, Icon};
pub(in crate::ui) use knob::{below, bubble, place};
pub use knob::{dial, is_changed, Knob};
pub use paint::{focus_ring, touched};
pub use places::{places, Places};
pub use rows::{paint_name, scrolling, Entry, NAME_AIR};
pub use sheet::{
    ask, choices, close_button, confirm, menu, popover, Choice, Item, Sheet, Side, POPOVER_MARGIN,
};
pub(in crate::ui) use slide::Slide;
pub use strings::{gauge, paint_swing, Fretboard, Sounding, Swings};

use crate::theme;
use eframe::egui::{
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2, Align, Align2, Color32, FontId, Galley, Painter, Pos2, Rect,
};
use std::sync::Arc;

/// Draw one line of text. It is cut with "…" when it is wider than `room`. Returns where it is. With an anchor in the
/// middle of its height, `pos` is the middle of its capitals.
pub fn line(
    painter: &Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: &FontId,
    color: Color32,
    room: f32,
) -> Rect {
    let job = LayoutJob::simple_singleline(text.into(), font.clone(), color);
    lay(painter, pos, anchor, job, room, font.size, color)
}

fn lay(
    painter: &Painter,
    pos: Pos2,
    anchor: Align2,
    mut job: LayoutJob,
    room: f32,
    size: f32,
    color: Color32,
) -> Rect {
    job.wrap = TextWrapping {
        max_width: room.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let mut galley = painter.layout_job(job.clone());
    if let Some(words) = cut_after_a_word(&galley) {
        job.sections.truncate(1);
        if let Some(all) = job.sections.first_mut() {
            all.byte_range.end = words.len().into();
        }
        job.text = words;
        galley = painter.layout_job(job);
    }
    let rect = anchor.anchor_size(pos, galley.size());
    let rect = rect.translate(vec2(0.0, theme::lift(anchor, size)));
    painter.galley(rect.min, galley, color);
    rect
}

/// What a line says that had to be cut right after a word: "in the back…", without the space or comma before the dots.
fn cut_after_a_word(galley: &Galley) -> Option<String> {
    let row = galley.rows.first().filter(|_| galley.elided)?;
    let shown: String = row.glyphs.iter().map(|g| g.chr).collect();
    let words = shown.strip_suffix('…')?;
    let kept = words.trim_end_matches([' ', ',', '.', ';', ':', '-']);
    (kept.len() < words.len() && !kept.is_empty()).then(|| format!("{kept}…"))
}

/// A sentence on as many lines as it needs, all of them about as long: a single word on the last one looks like a mistake.
/// Drawn with `painter.galley`; with `Align::Center` its position is the middle of the upper edge.
pub fn balanced(
    painter: &Painter,
    text: &str,
    font: &FontId,
    color: Color32,
    room: f32,
    align: Align,
) -> Arc<Galley> {
    let lay = |room: f32| {
        let mut job = LayoutJob::simple(text.into(), font.clone(), color, room);
        job.halign = align;
        painter.layout_job(job)
    };
    let widest = lay(room);
    let rows = widest.rows.len();
    if rows < 2 {
        return widest;
    }
    let narrower = (1..=12).map(|i| lay(room * (1.0 - 0.04 * i as f32)));
    let same = narrower.take_while(|galley| galley.rows.len() == rows);
    same.last().unwrap_or(widest)
}

/// The width [`line`] needs to show all of the text.
pub fn line_width(painter: &Painter, text: &str, font: &FontId) -> f32 {
    painter
        .layout_no_wrap(text.into(), font.clone(), Color32::WHITE)
        .size()
        .x
}

/// The name of a sound: Barlow Medium, a little closer than usual, in the first of these sizes that fits. `pos` is the
/// left end of its baseline. Returns where it is; the size is the height divided by 1.2.
pub fn headline(
    painter: &Painter,
    pos: Pos2,
    text: &str,
    sizes: &[f32],
    room: f32,
    color: Color32,
) -> Rect {
    let job = |size: f32| {
        let format = TextFormat {
            font_id: theme::medium(size),
            extra_letter_spacing: -0.02 * size,
            color,
            ..TextFormat::default()
        };
        LayoutJob::single_section(text.into(), format)
    };
    let fits = |s: &&f32| painter.layout_job(job(**s)).size().x <= room;
    let last = sizes.last().copied().unwrap_or(theme::size::HEADING);
    let size = sizes.iter().find(fits).copied().unwrap_or(last);
    // Large letters have air on their left, which would make the text edge look uneven.
    let corner = pos - vec2(size * 0.03, size);
    lay(
        painter,
        corner,
        Align2::LEFT_TOP,
        job(size),
        room,
        size,
        color,
    )
}

/// A share of 0 to 1 as a player reads it.
pub(crate) fn theme_value(share: f32) -> String {
    format!("{:.0}", share * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;

    #[test]
    fn a_line_is_cut_without_a_loose_space_or_comma() {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let font = theme::medium(20.0);
            let said = |text: &str, room: f32| {
                let painter = ui.painter();
                let mut job = LayoutJob::simple_singleline(text.into(), font.clone(), theme::IVORY);
                job.wrap = TextWrapping::truncate_at_width(room);
                cut_after_a_word(&painter.layout_job(job))
            };
            let dots = line_width(ui.painter(), "…", &font);
            for start in ["Late night in ", "Late night,"] {
                let room = line_width(ui.painter(), start, &font) + dots + 1.0;
                let all = format!("{start}the back room");
                let words = start.trim_end_matches([' ', ',']);
                assert_eq!(said(&all, room), Some(format!("{words}…")));
            }
            assert_eq!(said("Late night", 500.0), None);
        });
        output.textures_delta.clear();
    }
}
