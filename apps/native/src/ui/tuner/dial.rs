//! The note to reach, how far away the string is, and what to do about it.
//!
//! From two metres away a colour alone says little, least of all on the A and D strings, which are nearly as warm as the
//! lamp. So everything changes at once when a string is right: the note, the light around it, the words, and the band on
//! the strings below.

use super::words::{distance, Words};
use crate::{
    theme::{self, size},
    ui::widgets::{balanced, line, line_width},
};
use eframe::egui::{
    lerp, pos2,
    text::{LayoutJob, TextWrapping},
    vec2, Align, Align2, Color32, Galley, Id, Mesh, Painter, Pos2, Rect, Stroke, Ui, Vec2,
};
use rh_tuner::{Accidental, Choice, Reading, Source, State};
use std::{f32::consts::TAU, sync::Arc};

/// Capital letters of Barlow, as a share of the font size, and how far their middle lies above the middle of the row.
const CAPITALS: f32 = 0.7;
const LIFT: f32 = 0.05;

/// How strongly a reading is drawn: it fades after the string has died away.
pub fn presence(reading: &Reading) -> f32 {
    if reading.state == State::Waiting {
        return 0.0;
    }
    1.0 - ((reading.age - 0.4) / 3.0).clamp(0.0, 1.0) * 0.7
}

/// 1 when the string is in tune. It lights up at once and cools down more slowly, like a lamp.
pub fn tuned(ui: &Ui, reading: &Reading) -> f32 {
    let id = Id::unique("tuner is in tune");
    let on = reading.state == State::InTune;
    if !theme::motion() {
        return f32::from(on);
    }
    let seconds = if on { 0.05 } else { 0.18 };
    ui.ctx().animate_bool_with_time(id, on, seconds)
}

/// The colour in which the string that is being tuned is shown. A note without a string has none.
pub fn ink(reading: &Reading, choice: Choice) -> Color32 {
    if choice == Choice::Chromatic || reading.string == 0 {
        theme::IVORY
    } else {
        theme::string_color(reading.string)
    }
}

/// The figures that are written. They change a few times a second, as nobody could read them faster.
#[derive(Clone, Copy, Debug, Default)]
pub struct Figures {
    cents: f32,
    hz: f32,
    string: u8,
    since: f64,
}

impl Figures {
    pub fn follow(&mut self, reading: &Reading, now: f64) {
        const EVERY: f64 = 0.12;
        let another = reading.string != self.string;
        if another || !(0.0..EVERY).contains(&(now - self.since)) {
            *self = Self {
                cents: reading.cents,
                hz: reading.hz,
                string: reading.string,
                since: now,
            };
        }
    }
}

/// Everything about the note: itself in the middle of `rect`, the distance at its left, what to do at its right.
pub fn show(
    ui: &Ui,
    rect: Rect,
    reading: &Reading,
    choice: Choice,
    words: &Words,
    figures: Option<Figures>,
) {
    let look = theme::measures(ui.ctx());
    // The note, and from its middle to what stands beside it.
    let (largest, beside) = if look.wide {
        (300.0, 234.0)
    } else {
        (236.0, 176.0)
    };
    let size = f32::min(largest, rect.height() / (CAPITALS + 0.06)).round();
    let middle = rect.center();
    let green = tuned(ui, reading);
    if green > 0.0 {
        // It reaches beyond the view, so that no edge of that can be seen.
        let window = ui.ctx().content_rect().with_max_x(ui.clip_rect().right());
        let mut painter = ui.painter().clone();
        painter.set_clip_rect(window);
        light(&painter, middle, size, 0.4 * green);
    }
    note(ui, middle, size, reading, choice);
    let left = rect.with_max_x(middle.x - beside);
    let right = rect.with_min_x(middle.x + beside);
    let figures = figures.filter(|_| presence(reading) > 0.0);
    if let Some(figures) = &figures {
        how_far(ui, left, reading, figures);
    }
    what_to_do(ui, right, reading, words, figures);
}

/// The light of the lamp around the note. It falls off softly, so there is no edge to be seen anywhere.
fn light(painter: &Painter, center: Pos2, radius: f32, strength: f32) {
    const AROUND: u32 = 72;
    const RINGS: u32 = 14;
    let glow = |far: f32| {
        // A bell curve that has come down to nothing at the edge.
        let bell = (-(far * 2.1).powi(2)).exp() * (1.0 - far * far);
        theme::HALO.gamma_multiply(bell * strength)
    };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, glow(0.0));
    for ring in 1..=RINGS {
        let far = ring as f32 / RINGS as f32;
        for i in 0..AROUND {
            let way = Vec2::angled(TAU * i as f32 / AROUND as f32);
            // A little wider than high, as the room around the letter is.
            let way = vec2(way.x * 1.35, way.y);
            mesh.colored_vertex(center + radius * far * way, glow(far));
        }
        let here = 1 + (ring - 1) * AROUND;
        for i in 0..AROUND {
            let (a, b) = (here + i, here + (i + 1) % AROUND);
            if ring == 1 {
                mesh.add_triangle(0, a, b);
            } else {
                mesh.add_triangle(a - AROUND, a, b);
                mesh.add_triangle(a - AROUND, b, b - AROUND);
            }
        }
    }
    painter.add(mesh);
}

/// The note to reach, as large as the space allows, its octave small beside it.
fn note(ui: &Ui, middle: Pos2, size: f32, reading: &Reading, choice: Choice) {
    let painter = ui.painter();
    let live = presence(reading);
    let own = ink(reading, choice);
    let ink = if live == 0.0 {
        // While nothing sounds it only says what is to come.
        theme::at_rest(own)
    } else {
        let lit = own.lerp_to_gamma(theme::LAMP, tuned(ui, reading));
        theme::GROUND.lerp_to_gamma(lit, lerp(0.35..=1.0, live))
    };
    let font = theme::text(size);
    let letter = reading.note.letter.to_string();
    let wide = line_width(painter, &letter, &font);
    let sign = reading.note.accidental;
    let sign_height = size * 0.34;
    let after = match sign {
        Accidental::Natural => 0.0,
        sign => sign_width(sign, sign_height) + size * 0.03,
    };
    let left = middle.x - (wide + after) / 2.0;
    let at = pos2(left, middle.y - LIFT * size);
    painter.text(at, Align2::LEFT_CENTER, &letter, font, ink);
    let right = left + wide;
    let top = middle.y - CAPITALS / 2.0 * size;
    let corner = pos2(right + size * 0.03, top);
    paint_sign(painter, corner, sign_height, sign, ink);
    let octave = theme::text(44.0);
    let base = middle.y + CAPITALS / 2.0 * size;
    // Below the sign, when there is one.
    let at = pos2(
        right + size * 0.035,
        base - octave.size * (CAPITALS / 2.0 + LIFT),
    );
    let quiet = theme::GROUND.lerp_to_gamma(theme::QUIET, lerp(0.6..=1.0, live));
    painter.text(at, Align2::LEFT_CENTER, reading.note.octave, octave, quiet);
}

/// The fonts have no signs for sharp and flat, so they are drawn: as wide as this.
pub fn sign_width(sign: Accidental, height: f32) -> f32 {
    height
        * match sign {
            Accidental::Natural => 0.0,
            Accidental::Sharp => 0.62,
            Accidental::Flat => 0.46,
        }
}

/// Draw the sign with its upper left corner here.
pub fn paint_sign(painter: &Painter, at: Pos2, height: f32, sign: Accidental, ink: Color32) {
    let wide = sign_width(sign, height);
    let spot = |x: f32, y: f32| at + vec2(x * wide, y * height);
    let thin = Stroke::new((height * 0.09).max(1.4), ink);
    let thick = Stroke::new((height * 0.13).max(1.8), ink);
    match sign {
        Accidental::Natural => {}
        Accidental::Sharp => {
            painter.line_segment([spot(0.33, 0.06), spot(0.33, 1.0)], thin);
            painter.line_segment([spot(0.67, 0.0), spot(0.67, 0.94)], thin);
            painter.line_segment([spot(0.0, 0.39), spot(1.0, 0.27)], thick);
            painter.line_segment([spot(0.0, 0.73), spot(1.0, 0.61)], thick);
        }
        Accidental::Flat => {
            let x = thin.width / 2.0 / wide;
            painter.line_segment([spot(x, 0.0), spot(x, 1.0)], thin);
            let bowl = eframe::egui::epaint::CubicBezierShape::from_points_stroke(
                [
                    spot(x, 0.6),
                    spot(0.75, 0.3),
                    spot(1.4, 0.63),
                    spot(x * 1.4, 0.93),
                ],
                false,
                Color32::TRANSPARENT,
                Stroke::new((height * 0.105).max(1.6), ink),
            );
            painter.add(bowl);
        }
    }
}

/// Of the words beside the note, and of what explains them.
fn beside(wide: bool) -> (f32, f32) {
    if wide {
        (72.0, 26.0)
    } else {
        (56.0, 21.0)
    }
}

/// From the middle of the words beside the note to the middle of the line below them.
fn below(wide: bool) -> f32 {
    if wide {
        61.0
    } else {
        48.0
    }
}

/// "8", and under it "cents low". It ends at the right edge of `rect`.
fn how_far(ui: &Ui, rect: Rect, reading: &Reading, figures: &Figures) {
    let painter = ui.painter();
    let wide = theme::measures(ui.ctx()).wide;
    let live = presence(reading);
    let (number, unit) = distance(figures.cents, reading.source == Source::Microphone);
    // Once it is right, only that is worth reading.
    let ink = theme::IVORY.lerp_to_gamma(theme::QUIET, tuned(ui, reading));
    let ink = theme::GROUND.lerp_to_gamma(ink, live);
    let (large, small) = beside(wide);
    let end = pos2(rect.right(), rect.center().y);
    let from = Align2::RIGHT_CENTER;
    // It ends where the words below it end. Figures of equal width would leave a hole beside every 1.
    let font = theme::medium(large);
    line(painter, end, from, &number, &font, ink, rect.width());
    let quiet = theme::GROUND.lerp_to_gamma(theme::QUIET, live);
    let at = end + vec2(0.0, below(wide));
    let font = theme::text(small);
    line(painter, at, from, unit, &font, quiet, rect.width());
}

/// What to do, as large as it fits; under it which string that is and how it sounds, and a sentence when there is more
/// to say.
fn what_to_do(ui: &Ui, rect: Rect, reading: &Reading, words: &Words, figures: Option<Figures>) {
    let painter = ui.painter();
    let wide = theme::measures(ui.ctx()).wide;
    let ink = theme::IVORY.lerp_to_gamma(theme::LAMP, tuned(ui, reading));
    let said = fitted(painter, &words.line, wide, rect.width(), ink);
    let size = said.rows.first().map_or(0.0, |r| r.height()) / 1.2;
    // One line stands beside the middle of the note, two around it.
    let more = said.size().y - size * 1.2;
    let top = rect.center().y - said.size().y / 2.0 - size * LIFT;
    painter.galley(pos2(rect.left(), top), said, ink);
    let small = theme::text(beside(wide).1);
    let mut y = rect.center().y + more / 2.0 + below(wide);
    let string = match (reading.string, figures) {
        (0, None) => String::new(),
        (0, Some(f)) => format!("{:.1} Hz", f.hz),
        (string, None) => format!("String {string}"),
        (string, Some(f)) => format!("String {string}, {:.1} Hz", f.hz),
    };
    if !string.is_empty() {
        let live = if figures.is_some() {
            presence(reading)
        } else {
            1.0
        };
        let quiet = theme::GROUND.lerp_to_gamma(theme::QUIET, live);
        let at = pos2(rect.left() + 1.0, y);
        let from = Align2::LEFT_CENTER;
        line(painter, at, from, &string, &small, quiet, rect.width());
        y += small.size * 1.35;
    }
    if !words.detail.is_empty() {
        let room = rect.width();
        let detail = balanced(
            painter,
            &words.detail,
            &small,
            theme::QUIET,
            room,
            Align::LEFT,
        );
        let at = pos2(rect.left() + 1.0, y - small.size * (0.6 + LIFT));
        painter.galley(at, detail, theme::QUIET);
    }
}

/// These words in the largest type that fits: on one line if they can still be large there, otherwise on two.
fn fitted(painter: &Painter, words: &str, wide: bool, room: f32, ink: Color32) -> Arc<Galley> {
    const WIDE: [(f32, usize); 7] = [
        (72.0, 1),
        (62.0, 1),
        (52.0, 1),
        (52.0, 2),
        (44.0, 2),
        (36.0, 3),
        (30.0, 3),
    ];
    const NARROW: [(f32, usize); 7] = [
        (56.0, 1),
        (48.0, 1),
        (42.0, 1),
        (42.0, 2),
        (36.0, 2),
        (30.0, 3),
        (26.0, 3),
    ];
    let longest = |size: f32| {
        let wide = |word| line_width(painter, word, &theme::medium(size));
        words.split(' ').map(wide).fold(0.0, f32::max)
    };
    let lay = |size: f32, rows: usize| {
        let mut job = LayoutJob::simple(words.into(), theme::medium(size), ink, room);
        job.halign = Align::LEFT;
        job.wrap = TextWrapping {
            max_width: room,
            max_rows: rows,
            break_anywhere: false,
            overflow_character: Some('…'),
        };
        painter.layout_job(job)
    };
    let mut ways = if wide { WIDE } else { NARROW }.into_iter();
    let good = ways.find_map(|(size, rows)| {
        let galley = (longest(size) <= room).then(|| lay(size, rows))?;
        (!galley.elided).then_some(galley)
    });
    good.unwrap_or_else(|| lay(size::VIEW, 4))
}
