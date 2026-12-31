//! Drawing regions, notes and the lines behind them.
//!
//! Notes are small and many, so they go into one mesh per region, with edges on whole pixels.

use super::{
    editor::roll::Rows,
    heard,
    time::{Axis, Line, LEAD},
};
use crate::{
    theme::{self, size},
    ui::widgets::{
        line, line_width,
        paint::{floating, ground, handle, Lines},
        Icon,
    },
};
use eframe::egui::{
    epaint::Mesh, pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind,
};
use rh_model::{Note, Region, Tick, TimeSig};
use std::ops::Range;

/// The body of a region, and of what a loop repeats.
pub const REGION: Color32 = theme::BODY;
pub const REPEAT: Color32 = Color32::from_rgb(0x23, 0x29, 0x28);
/// The strip with the name is this high. A region that is only one line has none.
pub const TITLE: f32 = 26.0;
const LINE: f32 = 60.0;
const RADIUS: u8 = size::REGION;
/// Between the frame of a region and the first and last thing in it.
const INSIDE: f32 = 2.0;

/// Rounds to the nearest edge between physical pixels.
#[derive(Clone, Copy)]
pub struct Pixels(f32);

impl Pixels {
    pub fn of(painter: &Painter) -> Self {
        Self(painter.pixels_per_point())
    }
    pub fn at(self, v: f32) -> f32 {
        (v * self.0).round() / self.0
    }
    pub fn rect(self, r: Rect) -> Rect {
        Rect::from_min_max(
            pos2(self.at(r.left()), self.at(r.top())),
            pos2(self.at(r.right()), self.at(r.bottom())),
        )
    }
    pub fn one(self) -> f32 {
        1.0 / self.0
    }
}

/// The colour of a recorded note. Softly played ones step back a little.
pub fn note_color(note: &Note, strength: f32) -> Color32 {
    let soft = 1.0 - note.vel as f32 / 127.0;
    let color = theme::recorded(theme::string_color(note.string));
    theme::mix(color, theme::GROUND, 0.34 * soft).gamma_multiply(strength)
}

/// A hit on a drum has no colour, so its loudness may show more.
fn hit_color(note: &Note, strength: f32) -> Color32 {
    let loud = note.vel as f32 / 127.0;
    theme::mix(theme::ENGRAVED, theme::IVORY, loud * loud).gamma_multiply(strength)
}

/// Bar lines behind `rect`. What divides a bar only shows from close by: no two lines are nearer than `apart`.
pub fn grid(painter: &Painter, rect: Rect, axis: &Axis, lines: &[(Tick, Line)], apart: f32) {
    let near = |wanted: fn(&Line) -> bool| {
        let mut all = lines.iter().filter(|(_, l)| wanted(l)).map(|(t, _)| *t);
        let gap = all.next().zip(all.next()).map(|(a, b)| axis.width(b - a));
        gap.is_some_and(|gap| gap >= apart)
    };
    let beats = near(|l| *l != Line::Part);
    let parts = beats && near(|_| true);
    let mut drawn = Lines::new(painter);
    for (tick, line) in lines {
        let share = match line {
            Line::Bar(_) => 1.0,
            Line::Beat if beats => 0.5,
            Line::Part if parts => 0.24,
            _ => continue,
        };
        let x = rect.left() + axis.x(*tick as f64);
        drawn.down(x, rect.y_range(), 1.0, theme::HAIR.gamma_multiply(share));
    }
    drawn.paint(painter);
}

/// How a region is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Showing {
    pub selected: bool,
    /// The only one that is selected: its ends can be pulled.
    pub alone: bool,
    /// Being dragged somewhere else; only its place is left.
    pub lifted: bool,
    /// On its way under the finger.
    pub floating: bool,
    /// Open in the editor.
    pub open: bool,
    /// A finger is on it that has not moved yet.
    pub touched: bool,
    /// Hits on drums: short upright ticks, one line for every drum.
    pub drums: bool,
    /// What sounds at this moment is drawn in its pure colour.
    pub now: Option<Tick>,
}

/// Draw a region into `rect`, as much of it as is inside the painter's clip rectangle. `axis` and
/// `origin` (where the axis begins) place the notes; for a floating region they are shifted.
pub fn region(
    painter: &Painter,
    rect: Rect,
    region: &Region,
    axis: &Axis,
    origin: f32,
    how: Showing,
) {
    let clip = painter.clip_rect();
    let px = Pixels::of(painter);
    let rect = px.rect(rect);
    if !rect.intersects(clip) {
        return;
    }
    if how.lifted {
        let ghost = Stroke::new(1.0, theme::HAIR);
        painter.rect_stroke(rect, RADIUS, ghost, StrokeKind::Inside);
        return;
    }
    let strength = if region.muted { 0.36 } else { 1.0 };
    let shade = |c: Color32| {
        if region.muted {
            c.lerp_to_gamma(theme::GROUND, 0.55)
        } else {
            c
        }
    };
    let lit = how.selected || how.floating;
    let body = lit || how.touched;
    surface(painter, rect, region, axis, origin, body, shade);
    if let Some(staff) = Staff::of(region, how.drums) {
        let ink = Ink {
            strength,
            now: how.now.filter(|_| !region.muted),
        };
        painter.add(note_mesh(region, &staff, rect, clip, axis, origin, &ink));
    }
    title(painter, rect, region, lit, None);
    let edge = if how.selected || how.floating {
        Stroke::new(1.5, theme::IVORY)
    } else if how.open {
        Stroke::new(1.5, theme::QUIET)
    } else {
        Stroke::NONE
    };
    painter.rect_stroke(rect, RADIUS, edge, StrokeKind::Inside);
    if how.alone && !how.floating {
        handles(painter, rect);
    }
}

/// The box that is drawn around what is to be selected.
pub fn frame(painter: &Painter, area: Rect) {
    painter.rect_filled(area, size::REGION, theme::IVORY.gamma_multiply(0.08));
    let edge = Stroke::new(1.5, theme::IVORY);
    painter.rect_stroke(area, size::REGION, edge, StrokeKind::Inside);
}

fn surface(
    painter: &Painter,
    rect: Rect,
    region: &Region,
    axis: &Axis,
    origin: f32,
    lit: bool,
    shade: impl Fn(Color32) -> Color32,
) {
    let clip = painter.clip_rect();
    let px = Pixels::of(painter);
    let body = if lit { theme::TOUCH } else { REGION };
    let looped = region.len > region.content_len;
    if !looped {
        painter.rect_filled(rect, RADIUS, shade(body));
        return;
    }
    let seam = |n: Tick| px.at(origin + axis.x((region.start + n * region.content_len) as f64));
    painter.rect_filled(rect, RADIUS, shade(REPEAT));
    let first = Rect::from_min_max(rect.min, pos2(seam(1).min(rect.right()), rect.bottom()));
    painter
        .with_clip_rect(clip.intersect(first))
        .rect_filled(rect, RADIUS, shade(body));
    // Every repeat begins with a cut through the region and a notch at its top.
    let wide = axis.width(region.content_len);
    if wide < 5.0 {
        return;
    }
    let from =
        ((axis.tick(clip.left() - origin) as Tick - region.start) / region.content_len).max(1);
    for n in from..=region.len / region.content_len {
        let x = seam(n);
        if x > clip.right() || x > rect.right() - 2.0 {
            break;
        }
        painter.vline(x, rect.y_range(), Stroke::new(2.0, theme::GROUND));
        let notch = 5.0_f32.min(wide * 0.3);
        for (y, down) in [(rect.top(), 1.0), (rect.bottom(), -1.0)] {
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(x - notch, y),
                    pos2(x + notch, y),
                    pos2(x, y + notch * down),
                ],
                theme::GROUND,
                Stroke::NONE,
            ));
        }
    }
    // The first repeat says what this is.
    let icon = Rect::from_center_size(
        pos2(seam(1) + 16.0, rect.top() + TITLE / 2.0),
        vec2(18.0, 18.0),
    );
    if wide.min(rect.right() - seam(1)) > 34.0 {
        Icon::Loop.paint(painter, icon, shade(theme::QUIET));
    }
}

/// The name of a region. With `crossed` it is only drawn, on a clear patch, if something at this place runs through it.
pub fn title(painter: &Painter, rect: Rect, region: &Region, lit: bool, crossed: Option<f32>) {
    if rect.height() < LINE {
        return;
    }
    let clip = painter.clip_rect();
    // The name stays readable while the beginning of a long region is out of sight.
    let end = if region.len > region.content_len {
        let share = region.content_len as f32 / region.len as f32;
        rect.left() + rect.width() * share
    } else {
        rect.right()
    };
    // Not where what is scrolled out fades away.
    let left = rect
        .left()
        .max(clip.left() + LEAD)
        .min(end - 40.0)
        .max(rect.left())
        + 9.0;
    let room = end - left - 6.0;
    if room < 16.0 {
        return;
    }
    let font = theme::text(size::SMALL);
    let ink = if lit { theme::IVORY } else { theme::QUIET };
    let y = rect.top() + TITLE / 2.0 + 1.0;
    let mut x = left;
    if let Some(at) = crossed {
        let icon = if region.muted { 20.0 } else { 0.0 };
        let wide = (line_width(painter, &region.name, &font) + icon).min(room);
        if region.name.is_empty() || !(left - 6.0..left + wide + 6.0).contains(&at) {
            return;
        }
        let body = if lit { theme::TOUCH } else { REGION };
        let patch = Rect::from_min_max(
            pos2(left - 5.0, rect.top() + 2.0),
            pos2(left + wide + 5.0, rect.top() + TITLE + 1.0),
        );
        painter.rect_filled(patch, 0, body);
    }
    if region.muted && room > 40.0 {
        let icon = Rect::from_center_size(pos2(x + 7.0, y), vec2(14.0, 14.0));
        Icon::Mute.paint(painter, icon, theme::QUIET);
        x += 20.0;
    }
    let at = pos2(x, y);
    line(
        painter,
        at,
        Align2::LEFT_CENTER,
        &region.name,
        &font,
        ink,
        end - x - 6.0,
    );
}

/// On the frame itself, so that no note is under them.
fn handles(painter: &Painter, rect: Rect) {
    let tall = (rect.height() - 24.0).clamp(14.0, 28.0);
    for x in [rect.left() + 0.75, rect.right() - 0.75] {
        let at = pos2(x, rect.center().y);
        handle(painter, at, vec2(5.0, tall), theme::IVORY);
    }
}

/// Which keys a region of this height shows, so that small parts do not look like large leaps.
pub fn shown_keys(low: u8, high: u8) -> (i32, i32) {
    let (low, high) = (low as i32, high as i32);
    let missing = (11 - (high - low)).max(0);
    (low - missing / 2, high + missing - missing / 2)
}

/// The heights at which the notes of a region stand: a melody by its keys, drums on one line each.
enum Staff {
    Keys(i32, i32),
    Drums(Vec<u8>),
}

impl Staff {
    fn of(region: &Region, drums: bool) -> Option<Self> {
        let (low, high) = heard::key_range(region)?;
        if !drums {
            let (low, high) = shown_keys(low, high);
            return Some(Self::Keys(low, high));
        }
        let kit = Rows::drums(region);
        let mut used: Vec<i32> = region
            .notes
            .iter()
            .map(|n| kit.row((n.key as i32 + region.transpose as i32).clamp(0, 127) as u8))
            .collect();
        used.sort_unstable();
        used.dedup();
        Some(Self::Drums(
            used.iter().filter_map(|r| kit.key(*r)).collect(),
        ))
    }

    fn lines(&self) -> f32 {
        match self {
            Self::Keys(low, high) => (high - low + 1) as f32,
            // Two drums need not stand at the ends of the region.
            Self::Drums(keys) => keys.len().max(3) as f32,
        }
    }

    /// From below, in lines.
    fn line(&self, key: u8) -> f32 {
        match self {
            Self::Keys(low, _) => (key as i32 - low) as f32,
            Self::Drums(keys) => {
                let at = keys.iter().position(|k| *k == key).unwrap_or(0) as f32;
                at + (self.lines() - keys.len() as f32) / 2.0
            }
        }
    }
}

struct Ink {
    strength: f32,
    now: Option<Tick>,
}

/// Where in a region its notes are: below its name, and not on its frame.
fn inside(rect: Rect) -> Rect {
    let above = if rect.height() < LINE {
        5.0
    } else {
        TITLE + 3.0
    };
    Rect::from_min_max(
        pos2(rect.left() + INSIDE, rect.top() + above),
        pos2(
            rect.right() - INSIDE,
            rect.bottom() - 5.0 - rect.height() * 0.03,
        ),
    )
}

/// A note with round ends, as far as one can see at this size: a rectangle without its corners.
fn pill(mesh: &mut Mesh, r: Rect, color: Color32) {
    let c = (r.height() * 0.3).min(r.width() * 0.3).min(1.2);
    let first = mesh.vertices.len() as u32;
    for at in [
        pos2(r.left() + c, r.top()),
        pos2(r.right() - c, r.top()),
        pos2(r.right(), r.top() + c),
        pos2(r.right(), r.bottom() - c),
        pos2(r.right() - c, r.bottom()),
        pos2(r.left() + c, r.bottom()),
        pos2(r.left(), r.bottom() - c),
        pos2(r.left(), r.top() + c),
    ] {
        mesh.colored_vertex(at, color);
    }
    for i in 1..7 {
        mesh.add_triangle(first, first + i, first + i + 1);
    }
}

fn note_mesh(
    region: &Region,
    staff: &Staff,
    frame: Rect,
    clip: Rect,
    axis: &Axis,
    origin: f32,
    ink: &Ink,
) -> Mesh {
    let mut mesh = Mesh::default();
    let rect = inside(frame);
    let see = rect.intersect(clip);
    let from = axis.tick(see.left() - origin) as Tick - 1;
    let to = axis.tick(see.right() - origin) as Tick + 1;
    let visible = region.notes.len().min(4096);
    mesh.reserve_triangles(visible * 6);
    mesh.reserve_vertices(visible * 8);
    heard::between(region, from, to, |h| {
        let place = [h.start, h.end].map(|t| origin + axis.x(t as f64));
        let Some(r) = note_rect(staff, rect, see, h.key, place) else {
            return;
        };
        let sounds = ink.now.is_some_and(|now| (h.start..h.end).contains(&now));
        let color = if sounds {
            sounding_color(h.note)
        } else {
            let strength = ink.strength * if h.repeat > 0 { 0.5 } else { 1.0 };
            match staff {
                Staff::Keys(..) => note_color(h.note, strength),
                Staff::Drums(_) => hit_color(h.note, strength),
            }
        };
        pill(&mut mesh, r, color);
    });
    mesh
}

/// A note in its region: a line as long as it sounds, or an upright tick for a drum.
fn note_rect(staff: &Staff, rect: Rect, see: Rect, key: u8, [x0, x1]: [f32; 2]) -> Option<Rect> {
    let step = rect.height() / staff.lines();
    let y = rect.bottom() - (staff.line(key) + 0.5) * step;
    let (tall, x0, x1) = match staff {
        Staff::Keys(..) => {
            // A gap before the next note, so that repeated notes stay apart.
            let end = (x1 - 1.5).max(x0 + 2.0);
            ((step * 1.1).clamp(2.5, 5.0), x0, end)
        }
        Staff::Drums(_) => {
            let x = x0.max(rect.left());
            ((step * 0.6).clamp(3.0, 7.0), x, x + 2.0)
        }
    };
    let r = Rect::from_min_max(
        pos2(x0.max(see.left()), y - tall / 2.0),
        pos2(x1.min(see.right()), y + tall / 2.0),
    );
    (r.width() > 0.0).then_some(r)
}

/// The colour of a note while it sounds or is selected.
pub fn sounding_color(note: &Note) -> Color32 {
    if (1..=6).contains(&note.string) {
        theme::string_color(note.string)
    } else {
        theme::IVORY
    }
}

/// The take in progress. Only its line is red, so that what is played keeps its colours.
pub fn take(
    painter: &Painter,
    lane: Rect,
    notes: &[Note],
    from: Tick,
    to: f64,
    axis: &Axis,
    origin: f32,
) {
    let clip = painter.clip_rect();
    let px = Pixels::of(painter);
    let (left, right) = (origin + axis.x(from as f64), origin + axis.x(to));
    let rect = px.rect(Rect::from_min_max(
        pos2(left + 1.0, lane.top()),
        pos2(right.max(left + 4.0), lane.bottom()),
    ));
    painter.rect_filled(rect, RADIUS, REGION);
    let edge = Stroke::new(1.5, theme::RECORD);
    painter.rect_stroke(rect, RADIUS, edge, StrokeKind::Inside);
    if rect.width() > 90.0 && rect.height() >= LINE {
        let x = rect.left().max(clip.left()) + 9.0;
        line(
            painter,
            pos2(x, rect.top() + TITLE / 2.0 + 1.0),
            Align2::LEFT_CENTER,
            "Recording",
            &theme::text(size::SMALL),
            theme::IVORY,
            rect.right() - x - 4.0,
        );
    }
    let keys = || notes.iter().map(|n| n.key);
    let (Some(low), Some(high)) = (keys().min(), keys().max()) else {
        return;
    };
    let (low, high) = shown_keys(low, high);
    let staff = Staff::Keys(low, high);
    let area = inside(rect);
    let see = area.intersect(clip);
    let mut mesh = Mesh::default();
    for note in notes {
        let ends = [note.start, note.start + note.len].map(|t| origin + axis.x(t as f64));
        if let Some(r) = note_rect(&staff, area, see, note.key, ends) {
            pill(&mut mesh, r, note_color(note, 1.0));
        }
    }
    painter.add(mesh);
}

/// The playhead, with a flag to hold on to at its top.
pub fn playhead(painter: &Painter, x: f32, top: f32, bottom: f32, color: Color32) {
    let px = Pixels::of(painter);
    let x = px.at(x);
    let mut shaft = Lines::new(painter);
    shaft.down(x, top + 2.0..=bottom, 1.5, color);
    shaft.paint(painter);
    let (w, h) = (6.0, 10.0);
    painter.add(Shape::convex_polygon(
        vec![pos2(x - w, top), pos2(x + w, top), pos2(x, top + h)],
        color,
        Stroke::NONE,
    ));
}

/// A short text next to a finger, saying where something will be.
pub fn tag(painter: &Painter, at: Pos2, text: &str, within: Rect) {
    let font = theme::label(size::LABEL);
    let wide = line_width(painter, text, &font) + 20.0;
    let mut rect = Rect::from_center_size(at, vec2(wide, 32.0));
    let push = vec2(
        (within.left() + 4.0 - rect.left()).max(0.0)
            - (rect.right() - within.right() + 4.0).max(0.0),
        (within.top() + 4.0 - rect.top()).max(0.0),
    );
    rect = rect.translate(push);
    floating(painter, rect);
    let at = rect.center();
    line(
        painter,
        at,
        Align2::CENTER_CENTER,
        text,
        &font,
        theme::IVORY,
        wide,
    );
}

/// Above the end of a ruler: the flag of the playhead begins here, just over the numbers.
pub const FLAG: f32 = 47.0;

/// The strip above the timeline with bar numbers. Those in the part that `matters`, the cycle or a region, are ivory.
pub fn ruler(
    painter: &Painter,
    rect: Rect,
    axis: &Axis,
    lines: &[(Tick, Line)],
    sig: TimeSig,
    matters: Range<Tick>,
) {
    // Tracks scroll under it.
    ground(painter, rect);
    let (font, small) = (theme::label(16.0), theme::label(size::SMALL));
    let beat = axis.width(sig.beat_ticks());
    let y = rect.bottom() - 25.0;
    let mut marks = Lines::new(painter);
    for (tick, kind) in lines {
        let x = rect.left() + axis.x(*tick as f64);
        let matters = matters.contains(tick);
        let (n, font, ink, gap) = match kind {
            Line::Bar(n) => {
                let top = (rect.bottom() - 36.0).max(rect.top());
                marks.down(x, top..=rect.bottom(), 1.0, theme::HAIR);
                let ink = if matters { theme::IVORY } else { theme::QUIET };
                (*n, &font, ink, 7.0)
            }
            Line::Beat | Line::Part => {
                let tall = if *kind == Line::Beat { 7.0 } else { 4.0 };
                let end = rect.bottom() - 7.0;
                marks.down(x, end - tall..=end, 1.0, theme::HAIR);
                let n = tick.rem_euclid(sig.bar_ticks()) / sig.beat_ticks() + 1;
                let there = *kind == Line::Beat && beat > 72.0;
                (there.then_some(n), &small, theme::QUIET, 6.0)
            }
        };
        if let Some(n) = n {
            let at = pos2(x + gap, y);
            let words = n.to_string();
            line(painter, at, Align2::LEFT_CENTER, &words, font, ink, 60.0);
        }
    }
    marks.paint(painter);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_parts_keep_small_steps() {
        assert_eq!(shown_keys(60, 60), (55, 66));
        assert_eq!(shown_keys(40, 70), (40, 70));
        let (low, high) = shown_keys(60, 64);
        assert_eq!(high - low, 11);
    }
}
