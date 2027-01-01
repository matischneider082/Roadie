//! Piano keys. Lower on a key is louder, and a finger that slides plays every key it passes. The letters of the computer's
//! keyboard play them as well, once that is switched on.

use super::typed::{self, Stroke};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        frame::note_name,
        touch::{Finger, Fingers},
        widgets::{icon_button, line, line_width, paint, square, Icon},
    },
};
use eframe::egui::{
    epaint::CornerRadius, lerp, pos2, vec2, Align2, Color32, Context, Painter, Pos2, Rect,
    StrokeKind, Ui,
};

#[derive(Default)]
pub struct Keyboard {
    fingers: Fingers,
    held: Vec<(u32, u8)>,
    /// The letters that are down, in half steps above the lowest C.
    letters: Vec<u8>,
    /// The octave number of the lowest C, once it was chosen.
    octave: Option<i32>,
    /// As wide as they were drawn last.
    width: f32,
}

const WHITE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const LOWEST: i32 = 1;
const HIGHEST: i32 = 5;
/// From this width on there are three octaves.
const WIDE: f32 = 1300.0;
/// So much of the height a black key takes.
const BLACK: f32 = 0.6;

/// Where the keys are.
#[derive(Clone, Copy)]
struct Layout {
    rect: Rect,
    /// White keys in view: two or three octaves and the C above.
    whites: usize,
    /// MIDI key of the first one, a C.
    first: u8,
}

impl Layout {
    fn new(rect: Rect, octave: i32) -> Self {
        let whites = if rect.width() >= WIDE { 22 } else { 15 };
        Self {
            rect,
            whites,
            first: ((octave + 1) * 12) as u8,
        }
    }

    /// With room for three octaves, begin where the guitar does.
    fn natural(width: f32) -> i32 {
        if width >= WIDE {
            2
        } else {
            3
        }
    }

    fn step(&self) -> f32 {
        self.rect.width() / self.whites as f32
    }

    fn white_key(&self, i: usize) -> u8 {
        self.first + (i / 7) as u8 * 12 + WHITE[i % 7]
    }

    fn white(&self, i: usize) -> Rect {
        let corner = pos2(self.rect.left() + self.step() * i as f32, self.rect.top());
        Rect::from_min_size(corner, vec2(self.step(), self.rect.height()))
    }

    /// The black key to the right of a white one, if there is one.
    fn black(&self, i: usize) -> Option<(u8, Rect)> {
        let has = matches!(i % 7, 0 | 1 | 3 | 4 | 5) && i + 1 < self.whites;
        let width = self.step() * 0.62;
        let corner = pos2(self.white(i).right() - width / 2.0, self.rect.top());
        let size = vec2(width, self.rect.height() * BLACK);
        has.then(|| (self.white_key(i) + 1, Rect::from_min_size(corner, size)))
    }

    /// Key and loudness under a finger. Outside the keys, the nearest one.
    fn at(&self, pos: Pos2) -> (u8, u8) {
        let inside = self.rect.shrink(0.5);
        let pos = pos2(
            pos.x.clamp(inside.left(), inside.right()),
            pos.y.clamp(inside.top(), inside.bottom()),
        );
        let blacks = (0..self.whites).filter_map(|i| self.black(i));
        let (key, rect) = blacks
            .into_iter()
            .find(|(_, r)| r.contains(pos))
            .unwrap_or_else(|| {
                let i = ((pos.x - self.rect.left()) / self.step()) as usize;
                let i = i.min(self.whites - 1);
                (self.white_key(i), self.white(i))
            });
        let down = ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        (key, lerp(38.0..=120.0, down) as u8)
    }
}

impl Keyboard {
    /// The lowest and the highest key that are in sight in this width.
    pub fn range(&self, width: f32) -> (u8, u8) {
        let layout = self.layout(Rect::from_min_size(Pos2::ZERO, vec2(width, 1.0)));
        (layout.first, layout.white_key(layout.whites - 1))
    }

    /// The keys in this rectangle from the lowest to the highest, a white one without the part between the black ones.
    pub fn in_sight(&self, rect: Rect) -> Vec<(u8, Rect)> {
        let layout = self.layout(rect);
        let keys = (0..layout.whites).flat_map(|i| {
            let whole = layout.white(i);
            let low = whole.with_min_y(whole.top() + whole.height() * BLACK);
            std::iter::once((layout.white_key(i), low)).chain(layout.black(i))
        });
        keys.collect()
    }

    fn layout(&self, rect: Rect) -> Layout {
        let octave = self.octave.unwrap_or(Layout::natural(rect.width()));
        Layout::new(rect, octave)
    }

    /// `free` is whether the letters may play: nobody writes with them. What sounds is shown so many half steps lower, for
    /// an example that is transposed.
    pub fn show(&mut self, ui: &Ui, rect: Rect, studio: &mut Studio, free: bool, shift: i8) {
        self.width = rect.width();
        if free && typed::is_on(ui.ctx()) {
            self.play_letters(ui.ctx(), studio);
        } else {
            self.lift_letters(studio);
        }
        let layout = self.layout(rect);
        for finger in self.fingers.track(ui, rect) {
            match finger {
                Finger::Down { id, pos } => {
                    let (key, vel) = layout.at(pos);
                    studio.touch_on(id, key, vel, 0);
                    self.held.push((id, key));
                }
                Finger::Move { id, pos } => {
                    let (key, vel) = layout.at(pos);
                    let held = self.held.iter_mut().find(|(f, k)| *f == id && *k != key);
                    if let Some(held) = held {
                        held.1 = key;
                        studio.touch_off(id);
                        studio.touch_on(id, key, vel, 0);
                    }
                }
                Finger::Up { id, .. } => {
                    self.held.retain(|(f, _)| *f != id);
                    studio.touch_off(id);
                }
            }
        }
        if ui.is_rect_visible(rect) {
            draw(ui, &layout, studio, shift);
        }
    }

    /// The lowest C in sight is under the A.
    fn play_letters(&mut self, ctx: &Context, studio: &mut Studio) {
        for stroke in typed::strokes(ctx) {
            let octave = self.octave.unwrap_or(Layout::natural(self.width));
            match stroke {
                Stroke::Down(step) if !self.letters.contains(&step) => {
                    self.letters.push(step);
                    let key = ((octave + 1) * 12) as u8 + step;
                    let id = typed::FIRST_ID + u32::from(step);
                    studio.touch_on(id, key, typed::LOUDNESS, 0);
                }
                Stroke::Up(step) if self.letters.contains(&step) => {
                    self.letters.retain(|s| *s != step);
                    studio.touch_off(typed::FIRST_ID + u32::from(step));
                }
                Stroke::Octave(by) => self.octave = Some((octave + by).clamp(LOWEST, HIGHEST)),
                Stroke::Down(_) | Stroke::Up(_) => {}
            }
        }
        // Another window gets to know when they come up.
        if !ctx.input(|i| i.focused) {
            self.lift_letters(studio);
        }
    }

    fn lift_letters(&mut self, studio: &mut Studio) {
        for step in self.letters.drain(..) {
            studio.touch_off(typed::FIRST_ID + u32::from(step));
        }
    }

    /// Out of sight for a moment. The letters go on if they have played until now, and no finger does.
    pub fn cover(&mut self, ctx: &Context, studio: &mut Studio) {
        if typed::plays(ctx) {
            self.play_letters(ctx, studio);
        } else {
            self.lift_letters(studio);
        }
        self.lift_fingers(studio);
    }

    pub fn release(&mut self, studio: &mut Studio) {
        self.lift_letters(studio);
        self.lift_fingers(studio);
    }

    fn lift_fingers(&mut self, studio: &mut Studio) {
        self.fingers.release_all();
        for (id, _) in self.held.drain(..) {
            studio.touch_off(id);
        }
    }

    /// Buttons at the right end of `row` that move the keys. Returns where they begin.
    pub fn octave(&mut self, ui: &Ui, row: Rect) -> f32 {
        let y = row.center().y;
        // The glyphs end at the margin of the window.
        let right = pos2(row.right() - 10.0, y);
        let font = theme::label(size::LABEL);
        let words = line_width(ui.painter(), "Octave", &font);
        let middle = pos2(right.x - size::TOUCH / 2.0 - 8.0 - words / 2.0, y);
        let left = pos2(middle.x - words / 2.0 - 8.0 - size::TOUCH / 2.0, y);
        let octave = self
            .octave
            .unwrap_or(Layout::natural(ui.max_rect().width()));
        for (at, icon, name, step) in [
            (left, Icon::ChevronLeft, "Lower octave", -1),
            (right, Icon::ChevronRight, "Higher octave", 1),
        ] {
            let next = octave + step;
            let button = icon_button(icon, name).enabled((LOWEST..=HIGHEST).contains(&next));
            if button.at(ui, square(at, size::TOUCH)).clicked() {
                self.octave = Some(next);
            }
        }
        let center = Align2::CENTER_CENTER;
        line(
            ui.painter(),
            middle,
            center,
            "Octave",
            &font,
            theme::QUIET,
            words + 1.0,
        );
        left.x - size::TOUCH / 2.0
    }
}

/// How much ivory there is in a white key. They are cut into the enamel like everything else, a shade lighter than it, and
/// the black ones a shade darker, so that what is played is the brightest thing here too.
const WHITE_KEY: f32 = 0.13;

fn draw(ui: &Ui, layout: &Layout, studio: &Studio, shift: i8) {
    let painter = ui.painter();
    let status = studio.status();
    let lit = |key: u8| {
        let key = key.checked_add_signed(shift).filter(|key| *key < 128)?;
        let on = status.keys[key as usize / 32] >> (key % 32) & 1 == 1;
        let string = status.strings.iter().position(|s| s.on && s.key == key);
        // A note without a string is quiet, and ivory while it sounds.
        on.then(|| string.map_or(theme::IVORY, |i| theme::string_color(i as u8 + 1)))
    };
    let round = CornerRadius {
        sw: 3,
        se: 3,
        ..CornerRadius::ZERO
    };
    let rest = theme::mix(theme::GROUND, theme::IVORY, WHITE_KEY);
    painter.rect_filled(layout.rect, 0, theme::NECK);
    for i in 0..layout.whites {
        let key = layout.white_key(i);
        let rect = layout.white(i).shrink2(vec2(1.0, 0.0));
        let light = lit(key);
        painter.rect_filled(rect, round, light.unwrap_or(rest));
        if i % 7 == 0 {
            let at = pos2(rect.center().x, rect.bottom() - 20.0);
            let (font, center) = (theme::label(size::DENSE), Align2::CENTER_CENTER);
            let ink = light.map_or(theme::QUIET, |_| theme::LOW);
            line(painter, at, center, &note_name(key), &font, ink, 60.0);
        }
    }
    let edge = paint::stroke(painter, 1.0, theme::HAIR);
    for (key, rect) in (0..layout.whites).filter_map(|i| layout.black(i)) {
        match lit(key) {
            Some(light) => painter.rect_filled(rect, round, light),
            None => {
                // The outline begins above the keys, where they come out of the window.
                let whole = rect.with_min_y(rect.top() - 2.0);
                let clipped = painter.with_clip_rect(layout.rect.intersect(painter.clip_rect()));
                clipped.rect(whole, round, theme::LOW, edge, StrokeKind::Inside)
            }
        };
    }
    let last = layout.white_key(layout.whites - 1);
    let below = (0..layout.first).rev().find_map(lit);
    let above = (last + 1..128).find_map(lit);
    beyond(painter, layout.rect, below, above);
}

/// A mark at the edge for notes that sound outside of what is shown.
fn beyond(painter: &Painter, rect: Rect, below: Option<Color32>, above: Option<Color32>) {
    let width = vec2(10.0, rect.height());
    for (corner, color) in [
        (rect.left_top(), below),
        (rect.right_top() - vec2(10.0, 0.0), above),
    ] {
        if let Some(color) = color {
            painter.rect_filled(Rect::from_min_size(corner, width), 0, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_found_where_it_is_drawn() {
        let rect = Rect::from_min_size(pos2(24.0, 600.0), vec2(1488.0, 220.0));
        for (width, octaves) in [(1488.0, 3), (1156.0, 2)] {
            let rect = Rect::from_min_size(rect.min, vec2(width, 220.0));
            let l = Layout::new(rect, 3);
            assert_eq!(l.first, 48, "C3");
            assert_eq!(l.white_key(l.whites - 1), 48 + 12 * octaves);
            for i in 0..l.whites {
                let low = l.white(i).center_bottom() - vec2(0.0, 5.0);
                assert_eq!(l.at(low).0, l.white_key(i));
                assert!(l.white(i).width() >= size::TOUCH);
                if let Some((key, black)) = l.black(i) {
                    assert_eq!(l.at(black.center()).0, key);
                }
            }
            let (soft, loud) = (l.at(pos2(30.0, 610.0)).1, l.at(pos2(30.0, 815.0)).1);
            assert!(soft < 50 && loud > 112, "{soft} {loud}");
            assert!(
                l.at(pos2(-500.0, 0.0)).0 == 48,
                "a finger that slides off stays on the keys"
            );
        }
    }
}
