//! The six strings as the scale, the high e on top as on the neck, with cents where the frets are there. Left of the band
//! in the middle a string is too low, right of it too high.
//!
//! The string that is being tuned shows its windings. They run to the left while it is low and to the right while it is
//! high, finer than any needle, and stand still when it is right.

use super::{
    dial::{self, paint_sign, presence, sign_width, tuned},
    words,
};
use crate::{
    theme::{self, size, Measures},
    ui::widgets::{
        focus_ring, gauge, line, line_width,
        paint::{self, across, touched, Lines},
    },
};
use eframe::egui::{
    accesskit::{self, Role},
    pos2, vec2, Align2, Color32, FontId, Mesh, Painter, Pos2, Rangef, Rect, Sense, Shape, Stroke,
    Ui, WidgetInfo,
};
use rh_model::STRINGS;
use rh_tuner::{Choice, NoteName, Reading, State, StringState};
use std::ops::RangeInclusive;

/// Cents at the ends of the scale.
const FULL: f32 = 50.0;
/// Cents on both sides that count as in tune.
const BAND: f32 = 2.0;
/// Of the round marks: of a string that was heard, and of the one that is being tuned.
const MARK: f32 = 9.0;
const LIVE: f32 = 16.0;
/// The clear ground around them, which keeps them apart from the band when it is lit.
const RING: f32 = 3.0;
/// How thick the string is drawn whose windings are seen, and from one of them to the next.
const WOUND: f32 = 9.0;
const WINDING: f32 = 16.0;
/// So many of them pass while the strobe turns once. That is less than half of one from one picture to the next, even at
/// its fastest, so they never seem to run backwards.
const EACH_TURN: f32 = 5.0;
/// From the end of the scale to the end of the strings, and from there to the words.
const BEYOND: f32 = 52.0;
const CLEAR: f32 = 22.0;

/// A mark that follows its string.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mark {
    /// Eased, so that six marks do not jump about after a strum.
    cents: f32,
    known: bool,
}

impl Mark {
    fn follow(&mut self, string: &StringState, secs: f32) {
        if string.known && !self.known {
            self.cents = string.cents;
        }
        self.known = string.known;
        self.cents += (string.cents - self.cents) * (1.0 - (-secs / 0.09).exp());
    }
}

/// Where the strings and the cents are.
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    /// Six rows, each with its string in the middle, from one edge of the view to the other.
    rect: Rect,
    /// Where the strings begin.
    nut: f32,
    /// In tune.
    middle: f32,
    /// From there to the end of the scale.
    half: f32,
    /// Where the strings end. The words begin [`CLEAR`] after that.
    end: f32,
    /// The room for those words, and their size.
    room: f32,
    size: f32,
}

impl Scale {
    pub fn new(rect: Rect, look: &Measures) -> Self {
        let (nut, room, size) = if look.wide {
            (100.0, 128.0, 22.0)
        } else {
            (84.0, 111.0, 19.0)
        };
        let end = rect.right() - look.right - room - CLEAR;
        // The note stands over the middle, and so does the band.
        let middle = rect.center().x;
        Self {
            rect,
            nut: rect.left() + nut,
            middle,
            half: end - BEYOND - middle,
            end,
            room,
            size,
        }
    }

    fn x(&self, cents: f32) -> f32 {
        self.middle + cents.clamp(-FULL, FULL) / FULL * self.half
    }

    fn row(&self) -> f32 {
        self.rect.height() / STRINGS as f32
    }

    /// Height of string 1 (high e, on top) to 6. A note without a string stands between them.
    fn y(&self, string: u8) -> f32 {
        if string == 0 {
            return self.rect.center().y;
        }
        self.rect.top() + (f32::from(string) - 0.5) * self.row()
    }

    fn band(&self) -> Rect {
        Rect::from_x_y_ranges(self.x(-BAND)..=self.x(BAND), self.rect.y_range())
    }

    /// Radius of the mark that is being tuned: it never hides the band that it has to reach.
    fn live(&self) -> f32 {
        LIVE.min(self.half / FULL * BAND - 1.0).max(MARK)
    }
}

/// How things are while the strings are drawn.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    /// A string that is plucked can be heard. Otherwise nothing is said about those that were not heard.
    pub listens: bool,
    /// There is something to read.
    pub awake: bool,
    /// All six are right and silent.
    pub done: bool,
}

/// Draw the strings and let a finger choose one, which is returned, 1..=6.
pub fn show(
    ui: &Ui,
    scale: &Scale,
    reading: &Reading,
    choice: Choice,
    now: Now,
    marks: &mut [Mark; STRINGS],
) -> Option<u8> {
    let secs = ui.input(|i| i.stable_dt).min(0.1);
    let painter = ui.painter();
    let look = theme::measures(ui.ctx());
    let live = if now.awake { presence(reading) } else { 0.0 };
    // Listening for any note, it does not matter how far the strings are from theirs.
    let any_note = choice == Choice::Chromatic;
    let notes = reading.strings.map(|s| s.note);
    let strings = reading.strings.map(|mut string| {
        string.known &= !any_note;
        string
    });
    // The string that is being tuned, 0 for a note that has none.
    let tuned_one = if any_note { 0 } else { reading.string };
    let color = dial::ink(reading, choice);
    let ink = theme::GROUND.lerp_to_gamma(color, live);

    board(painter, scale);
    // The strings run through the band, and its light falls on them.
    painter.rect_filled(scale.band(), 0, theme::BODY);
    let mut tapped = None;
    for (string, state) in (1u8..).zip(&strings) {
        let y = scale.y(string);
        let row = Rangef::point(y).expand(scale.row() / 2.0);
        let row = Rect::from_x_y_ranges(scale.rect.x_range(), row);
        let held = choice == Choice::String(string);
        let id = ui.unique_id().with(("string", string));
        let response = ui.interact(row, id, Sense::click());
        response.widget_info(|| {
            let name = words::string_words(string, &notes);
            WidgetInfo::selected(Role::Button, true, held, name)
        });
        if !any_note && (state.known || now.listens) {
            let stands = words::mark(state.known, state.in_tune, state.cents);
            let about = |node: &mut accesskit::Node| node.set_description(stands);
            ui.ctx().accesskit_node_builder(id, about);
        }
        let inside = row.shrink2(vec2(8.0, 0.0));
        touched(ui, inside, &response);
        if response.has_focus() {
            focus_ring(ui, inside);
        }
        if response.clicked() {
            tapped = Some(string);
        }
        let left = pos2(scale.rect.left() + look.left + 2.0, y);
        letter(painter, scale, left, string, state.note, held);
        marks[usize::from(string) - 1].follow(state, secs);
        let own = theme::string_color(string);
        let own = match state.live {
            true if !any_note => own,
            false if any_note => theme::mix(own, theme::GROUND, 0.7),
            _ => theme::at_rest(own),
        };
        let along = scale.nut + 1.5..=scale.end;
        if live > 0.0 && string == tuned_one {
            wound(painter, along, y, ink, reading.strobe);
        } else {
            across(painter, along, y, gauge(string), own);
        }
    }
    if live > 0.0 && tuned_one == 0 {
        let along = scale.nut + 1.5..=scale.end;
        wound(painter, along, scale.y(0), ink, reading.strobe);
    }

    // What has been reached: the band lights up as a whole. Until then it fills while the string settles.
    let lit = (tuned(ui, reading) * live).max(f32::from(now.done));
    band(painter, scale, lit, reading.hold * live);
    heads(painter, scale, lit);

    for (string, state) in (1u8..).zip(&strings) {
        let tuning = live > 0.0 && string == tuned_one;
        if state.known && !tuning {
            let own = theme::string_color(string);
            let cents = marks[usize::from(string) - 1].cents;
            mark(painter, scale, scale.y(string), cents, MARK, own);
        }
        if !any_note && (state.known || tuning || now.listens) {
            end(painter, scale, string, state, tuning.then_some(reading));
        }
    }
    if live > 0.0 {
        let y = scale.y(tuned_one);
        mark(painter, scale, y, reading.cents, scale.live(), ink);
    }
    tapped
}

/// The nut, and a hairline for every ten cents where the frets are on the neck.
fn board(painter: &Painter, scale: &Scale) {
    let down = scale.rect.y_range();
    let mut lines = Lines::new(painter);
    for ten in (-5..=5).filter(|ten| *ten != 0) {
        lines.down(scale.x(ten as f32 * 10.0), down, 1.0, theme::HAIR);
    }
    lines.down(scale.nut, down, 3.0, theme::QUIET);
    lines.paint(painter);
}

/// The middle four cents. `lit` is 1 when the string is in tune.
fn band(painter: &Painter, scale: &Scale, lit: f32, hold: f32) {
    let band = scale.band();
    if lit < 1.0 && hold > 0.0 {
        let part = Rect::from_center_size(band.center(), vec2(band.width() * hold, band.height()));
        let ink = theme::LAMP.gamma_multiply(0.35 * (1.0 - lit));
        theme::moving_rect(painter, part, 0, ink);
    }
    if lit > 0.0 {
        // Its light falls on the strings beside it.
        let glow = theme::HALO.gamma_multiply(0.42 * lit);
        beam(painter, band, scale.half * 0.15, glow);
        painter.rect_filled(band, 0, theme::LAMP.gamma_multiply(lit));
    }
    let ink = theme::IVORY.lerp_to_gamma(theme::LAMP, lit);
    let mut lines = Lines::new(painter);
    for x in [band.left(), band.right()] {
        lines.down(x, band.y_range(), 1.5, ink);
    }
    lines.paint(painter);
}

/// Light around `lit` that is gone `reach` away from it, on all sides.
fn beam(painter: &Painter, lit: Rect, reach: f32, color: Color32) {
    const STEPS: usize = 9;
    let steps = |from: f32, to: f32| -> Vec<f32> {
        let far = |i: usize| reach * i as f32 / STEPS as f32;
        let before = (0..=STEPS).rev().map(|i| from - far(i));
        before.chain((0..=STEPS).map(|i| to + far(i))).collect()
    };
    let (across, down) = (
        steps(lit.left(), lit.right()),
        steps(lit.top(), lit.bottom()),
    );
    let mut mesh = Mesh::default();
    for y in &down {
        for x in &across {
            let at = pos2(*x, *y);
            let left = 1.0 - (lit.distance_to_pos(at) / reach).min(1.0);
            mesh.colored_vertex(at, color.gamma_multiply(left * left));
        }
    }
    let row = across.len() as u32;
    for j in 0..down.len() as u32 - 1 {
        for i in 0..row - 1 {
            let n = j * row + i;
            mesh.add_triangle(n, n + 1, n + row);
            mesh.add_triangle(n + 1, n + row, n + row + 1);
        }
    }
    painter.add(mesh);
}

/// What the scale means, above it.
fn heads(painter: &Painter, scale: &Scale, lit: f32) {
    let y = scale.rect.top() - 20.0;
    let middle = Align2::CENTER_CENTER;
    let small = theme::text(size::DENSE);
    for (cents, words) in [(-FULL, "Low"), (FULL, "High")] {
        let at = pos2(scale.x(cents), y);
        line(painter, at, middle, words, &small, theme::QUIET, 60.0);
    }
    let ink = theme::IVORY.lerp_to_gamma(theme::LAMP, lit);
    let font = theme::medium(size::VIEW);
    let at = pos2(scale.middle, y);
    line(painter, at, middle, "In tune", &font, ink, 90.0);
}

/// The note of an open string in the colour of the string, with a line under it while the tuner stays with it.
fn letter(painter: &Painter, scale: &Scale, at: Pos2, string: u8, note: NoteName, held: bool) {
    let ink = theme::string_color(string);
    let tall = scale.size + 4.0;
    let from = Align2::LEFT_CENTER;
    let font = theme::medium(tall);
    let word = line(
        painter,
        at,
        from,
        &note.letter.to_string(),
        &font,
        ink,
        40.0,
    );
    let sign = tall * 0.42;
    let right = word.right() + 1.5;
    let corner = pos2(right, at.y - tall * 0.36);
    paint_sign(painter, corner, sign, note.accidental, ink);
    // On the same line as the letter.
    let small = theme::label(size::SMALL);
    let octave = pos2(right + 1.5, at.y + (tall - small.size) * 0.35);
    let number = note.octave.to_string();
    let octave = line(painter, octave, from, &number, &small, theme::QUIET, 20.0);
    if held {
        let wide = octave
            .right()
            .max(right + sign_width(note.accidental, sign));
        let under = at.y + tall * 0.35 + 6.0;
        across(painter, at.x..=wide, under, 2.0, theme::IVORY);
    }
}

/// A string that shows its windings, which have run on by `turns`.
fn wound(painter: &Painter, x: RangeInclusive<f32>, y: f32, ink: Color32, turns: f32) {
    let x = Rangef::new(*x.start(), *x.end());
    across(painter, x, y, WOUND, ink);
    if !theme::motion() {
        // Standing still, they would say that the string is right.
        return;
    }
    let part = Rect::from_x_y_ranges(x, Rangef::point(y).expand(WOUND / 2.0));
    let clipped = painter.with_clip_rect(part.intersect(painter.clip_rect()));
    // Dark and slanted, a quarter as wide as what is between them.
    let gap = theme::LOW.gamma_multiply(0.72);
    let (wide, slant) = (4.0, WOUND * 0.7);
    let (top, bottom) = (part.top() - 0.5, part.bottom() + 0.5);
    let mut mesh = Mesh::default();
    let mut left = x.min + ((turns * EACH_TURN).rem_euclid(1.0) - 1.0) * WINDING;
    while left < x.max {
        let n = mesh.vertices.len() as u32;
        for at in [
            pos2(left, top),
            pos2(left + wide, top),
            pos2(left + wide + slant, bottom),
            pos2(left + slant, bottom),
        ] {
            mesh.colored_vertex(at, gap);
        }
        mesh.add_triangle(n, n + 1, n + 2);
        mesh.add_triangle(n, n + 2, n + 3);
        left += WINDING;
    }
    clipped.add(mesh);
}

/// Where a string is: a round mark, or an arrow at the end of the scale when it is further away than that.
fn mark(painter: &Painter, scale: &Scale, y: f32, cents: f32, radius: f32, ink: Color32) {
    let x = scale.x(cents);
    let ground = paint::ground_at(painter, y);
    let shape = |r: f32, ink: Color32| {
        if cents.abs() <= FULL {
            painter.circle_filled(pos2(x, y), r, ink);
            return;
        }
        let out = cents.signum();
        let back = x - out * r * 0.4;
        let points = vec![
            pos2(x + out * (r * 1.5 + 6.0), y),
            pos2(back, y + out * r * 1.15),
            pos2(back, y - out * r * 1.15),
        ];
        painter.add(Shape::convex_polygon(points, ink, Stroke::NONE));
    };
    shape(radius + RING, ground);
    shape(radius, ink);
}

/// What is known about a string, at its end. `tuning` is what is read while it is being tuned.
fn end(
    painter: &Painter,
    scale: &Scale,
    string: u8,
    state: &StringState,
    tuning: Option<&Reading>,
) {
    let (known, right, cents) = match tuning {
        Some(reading) => (true, reading.state == State::InTune, reading.cents),
        None => (state.known, state.in_tune, state.cents),
    };
    let says = words::mark(known, right, cents);
    let ink = match (tuning.is_some(), known) {
        (true, _) if right => theme::LAMP,
        (true, _) => theme::IVORY,
        (false, true) => theme::CHOICE,
        (false, false) => theme::QUIET,
    };
    let usual = if tuning.is_some() {
        theme::medium(scale.size)
    } else {
        theme::text(scale.size)
    };
    // "2 semitones low" is longer than the others, and takes the narrower letters.
    let narrow = [2.0, 3.0, 4.0].map(|less| theme::label(scale.size - less));
    let mut fonts = std::iter::once(usual).chain(narrow);
    let fits = |font: &FontId| line_width(painter, &says, font) <= scale.room + 2.0;
    let font = fonts.find(fits).unwrap_or(theme::label(size::SMALL));
    let at = pos2(scale.end + CLEAR, scale.y(string));
    let room = scale.room + 14.0;
    line(painter, at, Align2::LEFT_CENTER, &says, &font, ink, room);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_starts_where_the_string_is_and_follows_it() {
        let mut mark = Mark::default();
        let mut state = StringState {
            known: true,
            live: true,
            cents: -20.0,
            ..StringState::default()
        };
        mark.follow(&state, 1.0 / 60.0);
        assert_eq!(mark.cents, -20.0, "the first sight does not sweep");
        state.cents = 5.0;
        for _ in 0..60 {
            mark.follow(&state, 1.0 / 60.0);
        }
        assert!((mark.cents - 5.0).abs() < 0.1);
    }

    #[test]
    fn the_scale_fits_between_the_nut_and_the_words() {
        for (window, wide) in [
            (1536.0, 1536.0),
            (1536.0, 1096.0),
            (1920.0, 1920.0),
            (1180.0, 1180.0),
            (1180.0, 780.0),
            (1140.0, 740.0),
        ] {
            let rect = Rect::from_min_size(pos2(0.0, 540.0), vec2(wide, 288.0));
            let s = Scale::new(rect, theme::measures_at(window));
            assert!(s.x(-FULL) - 2.0 * LIVE > s.nut, "{wide}: {s:?}");
            assert!(s.x(FULL) + 2.0 * LIVE < s.end, "{wide}: {s:?}");
            assert!(s.end + CLEAR + s.room < rect.right(), "{wide}: {s:?}");
            assert!(s.half >= 150.0, "{wide}: {s:?}");
            assert!((s.x(0.0) - rect.center().x).abs() < 0.01);
            assert!(s.band().width() >= 12.0, "{wide}: {:?}", s.band());
        }
    }
}
