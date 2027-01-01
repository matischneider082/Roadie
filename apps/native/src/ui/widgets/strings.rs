//! The strings: the neck in Play, the strip at the foot of the other views, and whatever else shows what is played.
//!
//! They are laid out like tablature, the high e on top. They run from the nut off the right edge of the window. A string
//! that sounds opens into the drawn outline of its swing, from the finger to the bridge.

use super::{line, paint::Lines};
use crate::theme::{self, size};
use eframe::egui::{
    lerp, pos2, vec2, Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Ui,
};
use rh_model::{StringLive, STRINGS};

/// How thick a string is drawn, the high e first.
pub const GAUGES: [f32; STRINGS] = [1.2, 1.5, 1.9, 2.4, 2.9, 3.4];

pub fn gauge(string: u8) -> f32 {
    GAUGES[(string as usize).clamp(1, STRINGS) - 1]
}

/// Where frets and strings are. Real spacing: every fret is a twelfth root of two closer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fretboard {
    /// What can be touched: the open strings left of the nut, and the board to the edge of the window. It is six
    /// strings high, each in the middle of its row.
    pub rect: Rect,
    /// Where the strings begin.
    pub nut: f32,
    /// The last fret that a finger can hit.
    pub frets: u8,
    /// Length of the whole string in pixels.
    pub scale: f32,
}

/// Something that sounds on a string.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sounding {
    pub fret: u8,
    /// In semitones. Whole steps along the neck are slides, the rest is a push to the side.
    pub bend: f32,
    /// From 0 to 1. It is how far the string swings.
    pub loudness: f32,
}

impl Sounding {
    /// What a string of the guitar does right now.
    pub fn of(live: &StringLive) -> Self {
        Self {
            fret: live.fret,
            bend: live.bend,
            loudness: live.level.clamp(0.0, 1.0) * f32::from(live.vel) / 127.0,
        }
    }
}

/// How the strings swing from one picture to the next. What a string is told to play says how hard it was hit; how long
/// it goes on swinging is up to what is heard. So a string opens at once, gets calmer as its sound dies away, and closes
/// when it is let go.
#[derive(Clone, Debug, Default)]
pub struct Swings {
    strings: [Swing; STRINGS],
    /// How loud the track is, without the gaps between two waves.
    heard: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Swing {
    note: Sounding,
    /// It sounds now, rather than closing after it did.
    on: bool,
    /// The loudest it has been told to be since it was hit.
    hit: f32,
    /// How far it has opened, 0 to 1.
    open: f32,
    /// The loudest the track has been since, and the share of that which is left.
    loudest: f32,
    left: f32,
}

/// A string as it is drawn: what it plays, and how brightly, 1 as long as it sounds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lit {
    pub note: Sounding,
    pub light: f32,
}

impl Swings {
    /// How far this string is open, 0 to 1, for tests.
    #[cfg(test)]
    pub fn open(&self, string: u8) -> f32 {
        let swing = &self.strings[usize::from(string) - 1];
        swing.open * swing.left
    }

    /// Seconds in which a string opens, and those in which it closes.
    const OPENS: f32 = 0.04;
    const CLOSES: f32 = 0.14;

    /// One picture later. `peak` is how loud the track is on which the strings play, 0 where nobody knows.
    pub fn follow(
        &mut self,
        ui: &Ui,
        sounding: &[Option<Sounding>; STRINGS],
        peak: f32,
    ) -> [Option<Lit>; STRINGS] {
        let secs = ui.input(|i| i.stable_dt).min(0.1);
        let lit = self.step(sounding, peak, secs, theme::motion());
        if lit.iter().flatten().any(|s| s.light < 1.0) {
            theme::keep_moving(ui.ctx());
        }
        lit
    }

    fn step(
        &mut self,
        sounding: &[Option<Sounding>; STRINGS],
        peak: f32,
        secs: f32,
        moves: bool,
    ) -> [Option<Lit>; STRINGS] {
        self.heard = peak.max(self.heard * (-secs / 0.08).exp());
        let heard = self.heard;
        std::array::from_fn(|i| {
            let swing = &mut self.strings[i];
            if let Some(note) = sounding[i] {
                // The same string again, or harder.
                let new = !swing.on
                    || note.fret != swing.note.fret
                    || note.loudness > swing.note.loudness + 0.12;
                if new {
                    let open = if swing.on { swing.open } else { 0.0 };
                    (swing.open, swing.loudest, swing.left) = (open, 0.0, 1.0);
                    swing.hit = 0.0;
                }
                swing.hit = swing.hit.max(note.loudness);
                (swing.on, swing.note) = (true, note);
                swing.open = (swing.open + secs / Self::OPENS).min(1.0);
                swing.loudest = swing.loudest.max(heard);
                if swing.loudest > 1e-4 {
                    // Another string may make the track louder, but not this one.
                    swing.left = swing.left.min(heard / swing.loudest);
                }
            } else {
                swing.on = false;
                swing.open -= secs / Self::CLOSES;
                if swing.open <= 0.0 || !moves {
                    swing.open = 0.0;
                    return None;
                }
            }
            let open = if moves { swing.open } else { 1.0 };
            let light = if swing.on { 1.0 } else { open };
            // The width goes with the root of the loudness.
            // A guitar may tell how its string dies away, and the sound may die away sooner.
            let loudness = swing.note.loudness.min(swing.hit * swing.left) * open * open;
            let note = Sounding {
                loudness,
                ..swing.note
            };
            Some(Lit { note, light })
        })
    }
}

impl Fretboard {
    /// Narrowest fret a finger can hit.
    pub const NARROWEST: f32 = 45.0;
    /// Radius of the smallest disc with a letter on it.
    const LETTER: f32 = 11.0;
    /// The board goes on so far behind the last fret, as a share of the next one.
    const BEYOND: f32 = 0.6;

    pub fn new(rect: Rect, nut: f32) -> Self {
        let width = rect.right() - nut;
        let far = |frets: f32| 1.0 - 2f32.powf(-frets / 12.0);
        let scale = |frets: u8| width / far(f32::from(frets) + Self::BEYOND);
        let last = |frets: u8| scale(frets) * (far(f32::from(frets)) - far(f32::from(frets) - 1.0));
        let frets = (12..=17).rev().find(|f| last(*f) >= Self::NARROWEST);
        let frets = frets.unwrap_or(12);
        Self {
            rect,
            nut,
            frets,
            scale: scale(frets),
        }
    }

    /// The wire of a fret; 0 is the nut.
    pub fn wire(&self, fret: u8) -> f32 {
        self.nut + self.scale * (1.0 - 2f32.powf(-(fret as f32) / 12.0))
    }

    /// The middle of the disc for this fret: on the nut for an open string, otherwise in the middle of the fret. Beyond
    /// the last one, at the edge of the window.
    pub fn spot(&self, fret: u8) -> f32 {
        match fret {
            0 => self.nut,
            f if f <= self.frets => lerp(self.wire(f - 1)..=self.wire(f), 0.5),
            _ => self.rect.right() - self.radius() - 4.0,
        }
    }

    /// Which fret a finger means here. Left of the nut the string is open.
    pub fn fret_at(&self, x: f32) -> u8 {
        (0..self.frets)
            .find(|f| x < self.wire(*f))
            .unwrap_or(self.frets)
    }

    /// From one string to the next.
    pub fn row(&self) -> f32 {
        self.rect.height() / STRINGS as f32
    }

    /// Height of string 1 (high e, on top) to 6.
    pub fn string_y(&self, string: u8) -> f32 {
        self.rect.top() + (string as f32 - 0.5) * self.row()
    }

    pub fn string_at(&self, y: f32) -> u8 {
        let row = ((y - self.rect.top()) / self.row()).floor();
        (row.clamp(0.0, STRINGS as f32 - 1.0)) as u8 + 1
    }

    /// Of the disc under a finger. On a low neck two of them may touch, so that there is room for a letter that can be
    /// read; a mere strip has none.
    pub fn radius(&self) -> f32 {
        let (usual, most) = (self.row() * 0.38, self.row() / 2.0);
        if most < Self::LETTER {
            usual
        } else {
            usual.max(most.min(14.0))
        }
    }

    /// What lies behind the strings: a darker tone from the nut on, fret wires thinner than every string, and the
    /// position marks. Marks under one of `played` are left out, as the disc would touch them.
    pub fn paint_board(&self, painter: &Painter, played: &[(u8, u8)]) {
        let row = self.row();
        let (top, bottom) = (
            self.rect.top() + row * 0.08,
            self.rect.bottom() - row * 0.08,
        );
        let board = Rect::from_min_max(pos2(self.nut, top), pos2(self.rect.right(), bottom));
        painter.rect_filled(board, 0, theme::NECK);
        let mut lines = Lines::new(painter);
        for fret in 1..=self.frets {
            lines.down(self.wire(fret), top..=bottom, 1.0, theme::HAIR);
        }
        lines.down(self.nut, top..=bottom, 3.0, theme::QUIET);
        lines.paint(painter);
        let radius = (row * 0.09).clamp(1.8, 3.5);
        let dots = theme::mix(theme::ENGRAVED, theme::NECK, 0.3);
        for fret in Self::MARKS.into_iter().filter(|f| *f <= self.frets) {
            let between: &[u8] = if fret == 12 { &[2, 4] } else { &[3] };
            for above in between {
                let near = |(f, s): &(u8, u8)| *f == fret && (*s == *above || *s == above + 1);
                if !played.iter().any(near) {
                    let y = self.rect.top() + f32::from(*above) * row;
                    painter.circle_filled(pos2(self.spot(fret), y), radius, dots);
                }
            }
        }
    }

    const MARKS: [u8; 7] = [3, 5, 7, 9, 12, 15, 17];

    /// The numbers of the marked frets, in the middle of this height.
    pub fn paint_numbers(&self, painter: &Painter, y: f32) {
        let font = theme::label(size::SMALL);
        for fret in Self::MARKS.into_iter().filter(|f| *f <= self.frets) {
            let (at, middle) = (pos2(self.spot(fret), y), Align2::CENTER_CENTER);
            let number = fret.to_string();
            line(painter, at, middle, &number, &font, theme::QUIET, 40.0);
        }
    }

    /// The names of the open strings in their colours, beginning at `x`.
    pub fn paint_letters(&self, painter: &Painter, x: f32, names: [&str; STRINGS]) {
        let font = theme::label(size::DENSE);
        for (string, name) in (1..).zip(names) {
            let at = pos2(x, self.string_y(string));
            let ink = theme::string_color(string);
            line(painter, at, Align2::LEFT_CENTER, name, &font, ink, 40.0);
        }
    }

    /// A string: quiet where nobody holds it, otherwise bright from the finger to the bridge. `name` is written on the
    /// disc under the finger if there is room. [`Swings`] says how it is lit: it fades when it is let go.
    pub fn paint_lit(&self, ui: &Ui, string: u8, lit: Option<Lit>, name: &str) {
        let painter = ui.painter();
        let color = theme::string_color(string);
        let (y, thick) = (self.string_y(string), gauge(string));
        let (nut, right) = (self.nut, self.rect.right());
        let rest = theme::at_rest(color);
        let Some(Lit { note, light }) = lit else {
            return super::paint::across(painter, nut..=right, y, thick, rest);
        };
        let color = theme::mix(rest, color, light);
        let (fret, push) = self.finger(string, note);
        let spot = pos2(self.spot(fret), y + push);
        if fret > 0 {
            if push == 0.0 {
                super::paint::across(painter, nut..=spot.x, y, thick, rest);
            } else {
                painter.line_segment([pos2(nut, y), spot], Stroke::new(thick, rest));
            }
        }
        // The bridge is far beyond the edge of the window.
        let bridge = pos2(right + (right - spot.x) * 0.25 + 40.0, y);
        let wide = swing(ui, string, note.loudness) * self.row();
        let window = painter.with_clip_rect(painter.clip_rect().intersect(self.rect.expand(8.0)));
        paint_swing(&window, spot, bridge, wide, color);
        if push == 0.0 {
            super::paint::across(painter, spot.x..=right, y, thick + 0.6, color);
        } else {
            window.line_segment([spot, bridge], Stroke::new(thick + 0.6, color));
        }
        // Let go, the disc shrinks into the string.
        let radius = self.radius() * light.sqrt();
        painter.circle_filled(spot, radius, color);
        if radius >= Self::LETTER && light == 1.0 {
            let letter = (radius * 1.04).clamp(size::SMALL, size::DENSE);
            let font = theme::sounding(letter.round());
            let room = self.radius() * 2.0;
            line(
                painter,
                spot,
                Align2::CENTER_CENTER,
                name,
                &font,
                theme::LOW,
                room,
            );
        }
    }

    /// The fret a note is at once it has slid there, and how far its string is pushed to the side.
    pub fn finger(&self, string: u8, note: Sounding) -> (u8, f32) {
        let bend = note.bend;
        let slid = if bend.abs() > 2.6 || bend.fract() == 0.0 {
            bend.round()
        } else {
            0.0
        };
        let fret = (f32::from(note.fret) + slid).clamp(0.0, 24.0) as u8;
        let push = (bend - slid).clamp(-3.0, 3.0) * self.row() * 0.42;
        // Players push the thin strings up toward the thick ones, and pull the thick ones down.
        (fret, if string <= 3 { push } else { -push })
    }
}

/// How far a string swings to each side, as a share of the space between two strings.
fn swing(ui: &Ui, string: u8, loudness: f32) -> f32 {
    /// As loud as it gets.
    const WIDEST: f32 = 0.35;
    let loudness = loudness.clamp(0.0, 1.0);
    if !theme::motion() {
        // It stands still, and is there as long as the string sounds.
        return WIDEST * 0.6 * f32::from(loudness > 0.0);
    }
    if loudness > 0.01 {
        theme::keep_moving(ui.ctx());
    }
    let time = ui.input(|i| i.time);
    let breath = 0.06 * (time * 3.0 + f64::from(string)).sin() as f32;
    WIDEST * loudness.sqrt() * (1.0 - 0.06 + breath)
}

/// The outline of a string that swings between two points, `wide` pixels to each side in the middle.
pub fn paint_swing(painter: &Painter, from: Pos2, to: Pos2, wide: f32, color: Color32) {
    const STEPS: usize = 40;
    if wide < 0.6 {
        return;
    }
    let fill = color.gamma_multiply(0.13);
    let mut mesh = Mesh::default();
    let mut sides = [Vec::with_capacity(STEPS + 1), Vec::with_capacity(STEPS + 1)];
    for i in 0..=STEPS {
        let t = i as f32 / STEPS as f32;
        // The same curve as a quadratic one whose handle is twice as far away.
        let out = 4.0 * t * (1.0 - t) * wide;
        let middle = from + (to - from) * t;
        for (side, way) in sides.iter_mut().zip([-1.0, 1.0]) {
            let at = middle + vec2(0.0, way * out);
            mesh.colored_vertex(at, fill);
            side.push(at);
        }
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    painter.add(mesh);
    let edge = Stroke::new(1.0, color.gamma_multiply(0.5));
    for side in sides {
        painter.add(Shape::line(side, edge));
    }
}

#[cfg(test)]
mod tests {
    use super::{super::by_keyboard::Room, *};

    fn board(width: f32) -> Fretboard {
        let look = theme::measures_at(width);
        let rect = Rect::from_min_size(pos2(0.0, 560.0), vec2(width, 6.0 * look.pitch));
        Fretboard::new(rect, if look.wide { 100.0 } else { 84.0 })
    }

    #[test]
    fn frets_get_closer_and_every_spot_is_inside_its_fret() {
        for width in [1140.0, 1180.0, 1366.0, 1536.0, 1920.0] {
            let b = board(width);
            assert!((14..=17).contains(&b.frets), "{width}: {}", b.frets);
            for fret in 1..=b.frets {
                assert_eq!(b.fret_at(b.spot(fret)), fret);
            }
            assert_eq!(b.fret_at(b.nut - 20.0), 0);
            for fret in 2..=b.frets {
                let width = |f: u8| b.wire(f) - b.wire(f - 1);
                assert!(width(fret) < width(fret - 1));
                assert!(width(fret) >= Fretboard::NARROWEST - 0.1);
            }
            let half = b.wire(12) - b.nut - b.scale / 2.0;
            assert!(half.abs() < 0.1, "half the string");
            assert!(b.wire(b.frets) < width, "the last one is in sight");
            for string in 1..=6 {
                assert_eq!(b.string_at(b.string_y(string)), string);
            }
            assert!(b.string_y(1) < b.string_y(6), "like tablature");
        }
        assert_eq!(board(1536.0).frets, 17);
        assert_eq!(board(1180.0).frets, 15);
    }

    #[test]
    fn a_letter_on_a_string_can_be_read_from_the_distance_of_a_guitar() {
        // As low as it gets, with a song pinned in the smallest window, without one, and as the design was drawn.
        for high in [150.0, 166.0, 216.0, 6.0 * theme::WIDE.pitch] {
            let room = Room::new(high, |ui, high| {
                let rect = Rect::from_min_size(pos2(0.0, 200.0), vec2(1140.0, *high));
                let note = Sounding {
                    fret: 5,
                    bend: 0.0,
                    loudness: 0.8,
                };
                let lit = Some(Lit { note, light: 1.0 });
                Fretboard::new(rect, 84.0).paint_lit(ui, 3, lit, "C");
            });
            let size = room.size("C");
            assert!(size.is_some_and(|size| size >= 15.0), "{size:?} at {high}");
        }
    }

    #[test]
    fn two_discs_beside_each_other_do_not_cover_their_letters() {
        for high in [72.0, 150.0, 166.0, 216.0, 300.0] {
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(1140.0, high));
            let b = Fretboard::new(rect, 84.0);
            assert!(2.0 * b.radius() < b.row() + 1.0, "{high}");
        }
    }

    #[test]
    fn a_string_swings_as_long_as_it_is_heard() {
        const FRAME: f32 = 1.0 / 60.0;
        let hit = Sounding {
            fret: 5,
            bend: 0.0,
            loudness: 0.8,
        };
        let mut playing = [None; STRINGS];
        playing[2] = Some(hit);
        let mut swings = Swings::default();
        let mut run = |playing: &_, peak: f32, frames: usize| {
            let mut last = None;
            for _ in 0..frames {
                last = swings.step(playing, peak, FRAME, true)[2];
            }
            last
        };
        let first = run(&playing, 0.0, 1).unwrap();
        assert!(first.note.loudness < 0.3, "it opens, it does not jump");
        let open = run(&playing, 0.5, 4).unwrap();
        assert!((open.note.loudness - 0.8).abs() < 0.01, "{open:?}");
        // The sound dies away under a finger that stays.
        let calm = run(&playing, 0.05, 40).unwrap();
        assert!(calm.note.loudness < 0.1 && calm.light == 1.0, "{calm:?}");
        let louder = run(&playing, 0.6, 5).unwrap();
        assert!(louder.note.loudness < 0.1, "that is another string");
        let closing = run(&[None; STRINGS], 0.0, 4).unwrap();
        assert!(closing.light < 1.0 && closing.note.fret == 5);
        assert_eq!(run(&[None; STRINGS], 0.0, 10), None);
        // Without any meter it swings as long as it is held.
        let mut deaf = Swings::default();
        let there = (0..200).map(|_| deaf.step(&playing, 0.0, FRAME, true)[2]);
        assert_eq!(there.last().unwrap().unwrap().note.loudness, 0.8);
        let still = Swings::default().step(&playing, 0.0, FRAME, false)[2];
        assert_eq!(still.unwrap().note.loudness, 0.8, "open at once");
    }

    #[test]
    fn a_bend_pushes_and_whole_steps_slide() {
        let b = board(1536.0);
        let at = |bend| {
            let note = Sounding {
                fret: 5,
                bend,
                loudness: 1.0,
            };
            b.finger(3, note)
        };
        assert_eq!(at(0.0), (5, 0.0));
        assert_eq!(at(3.0), (8, 0.0));
        let (fret, push) = at(0.5);
        assert!(fret == 5 && push > 5.0, "{push}");
    }
}
