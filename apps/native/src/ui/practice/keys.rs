//! The keys of a keyboard to play a song on, drawn like those of Play. What is due stands on them by name, and the letters
//! of the computer where they play.

use crate::{
    theme::{self, size},
    ui::{
        frame::note_name,
        widgets::{line, paint},
    },
};
use eframe::egui::{epaint::CornerRadius, pos2, vec2, Align2, Pos2, Rect, StrokeKind, Ui};

const WHITE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
/// How much ivory there is in a white key, as in Play.
const WHITE_KEY: f32 = 0.13;

pub(super) struct Keys<'a> {
    pub rect: Rect,
    /// A C.
    pub first: u8,
    pub octaves: u8,
    /// The names of the letters, and the key that the first of them plays.
    pub letters: Option<(u8, &'a [&'a str])>,
}

impl Keys<'_> {
    /// So many keys there are for so many octaves, with the C above.
    pub fn count(octaves: u8) -> u8 {
        octaves * 12 + 1
    }

    fn whites(&self) -> usize {
        usize::from(self.octaves) * 7 + 1
    }

    fn step(&self) -> f32 {
        self.rect.width() / self.whites() as f32
    }

    fn white(&self, i: usize) -> (u8, Rect) {
        let corner = pos2(self.rect.left() + self.step() * i as f32, self.rect.top());
        (
            self.first + (i / 7) as u8 * 12 + WHITE[i % 7],
            Rect::from_min_size(corner, vec2(self.step(), self.rect.height())),
        )
    }

    /// The black key to the right of a white one, if there is one.
    fn black(&self, i: usize) -> Option<(u8, Rect)> {
        let has = matches!(i % 7, 0 | 1 | 3 | 4 | 5) && i + 1 < self.whites();
        let (key, white) = self.white(i);
        let size = vec2((self.step() * 0.62).min(64.0), self.rect.height() * 0.6);
        let corner = pos2(white.right() - size.x / 2.0, white.top());
        has.then(|| (key + 1, Rect::from_min_size(corner, size)))
    }

    fn whites_and_blacks(&self) -> impl Iterator<Item = (u8, Rect, bool)> + '_ {
        let whites = (0..self.whites()).map(|i| self.white(i));
        let blacks = (0..self.whites()).filter_map(|i| self.black(i));
        let of = |is_black: bool| move |(key, rect)| (key, rect, is_black);
        whites.map(of(false)).chain(blacks.map(of(true)))
    }

    pub fn at(&self, pos: Pos2) -> u8 {
        let black = (0..self.whites())
            .filter_map(|i| self.black(i))
            .find(|(_, rect)| rect.contains(pos));
        let (key, _) = black.unwrap_or_else(|| {
            let i = ((pos.x - self.rect.left()) / self.step()).max(0.0) as usize;
            self.white(i.min(self.whites() - 1))
        });
        key
    }

    /// With the keys that sound now in ivory.
    pub fn draw(&self, ui: &Ui, sounds: impl Fn(u8) -> bool) {
        let painter = &ui
            .painter()
            .with_clip_rect(self.rect.intersect(ui.clip_rect()));
        let round = CornerRadius {
            sw: 3,
            se: 3,
            ..CornerRadius::ZERO
        };
        let rest = theme::mix(theme::GROUND, theme::IVORY, WHITE_KEY);
        let edge = paint::stroke(painter, 1.0, theme::HAIR);
        painter.rect_filled(self.rect, 0, theme::NECK);
        for (key, rect, is_black) in self.whites_and_blacks() {
            let is_lit = sounds(key);
            let rect = if is_black {
                rect
            } else {
                rect.shrink2(vec2(1.0, 0.0))
            };
            if is_lit {
                painter.rect_filled(rect, round, theme::IVORY);
            } else if is_black {
                // The outline begins above the keys, where they come out of the window.
                let whole = rect.with_min_y(rect.top() - 2.0);
                painter.rect(whole, round, theme::LOW, edge, StrokeKind::Inside);
            } else {
                painter.rect_filled(rect, round, rest);
            }
            let letter = self.letter(key);
            let write = |y: f32, words: &str, quiet| {
                let ink = if is_lit { theme::LOW } else { quiet };
                let at = pos2(rect.center().x, rect.bottom() - y);
                let font = theme::label(size::DENSE);
                line(painter, at, Align2::CENTER_CENTER, words, &font, ink, 60.0);
            };
            if let Some(letter) = letter {
                write(17.0, letter, theme::CHOICE);
            }
            if key % 12 == 0 && !is_black {
                let y = if self.letters.is_some() { 41.0 } else { 20.0 };
                write(y, &note_name(key), theme::QUIET);
            }
        }
    }

    fn letter(&self, key: u8) -> Option<&str> {
        let (first, letters) = self.letters?;
        let i = key.checked_sub(first)?;
        letters.get(usize::from(i)).copied()
    }

    /// The notes that are to be played next, by name.
    pub fn draw_due(&self, ui: &Ui, due: &[u8]) {
        let painter = ui.painter();
        for (key, rect, _) in self.whites_and_blacks() {
            if !due.contains(&key) {
                continue;
            }
            let y = if self.letters.is_some() { 43.0 } else { 24.0 };
            let at = pos2(rect.center().x, rect.bottom() - y);
            let pill = Rect::from_center_size(at, vec2(42.0_f32.min(rect.width()), 28.0));
            painter.rect_filled(pill, 14, theme::IVORY);
            let font = theme::sounding(size::DENSE);
            let middle = Align2::CENTER_CENTER;
            line(
                painter,
                at,
                middle,
                &note_name(key),
                &font,
                theme::LOW,
                60.0,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_found_where_it_is_drawn() {
        for (width, octaves) in [(1140.0, 1), (1140.0, 2), (1536.0, 3)] {
            let keys = Keys {
                rect: Rect::from_min_size(pos2(0.0, 462.0), vec2(width, 162.0)),
                first: 48,
                octaves,
                letters: None,
            };
            let drawn: Vec<_> = keys.whites_and_blacks().collect();
            assert_eq!(drawn.len(), usize::from(Keys::count(octaves)));
            for (key, rect, is_black) in drawn {
                let at = if is_black {
                    rect.center()
                } else {
                    rect.center_bottom() - vec2(0.0, 10.0)
                };
                assert_eq!(keys.at(at), key);
                assert!(is_black || rect.width() >= size::TOUCH);
            }
            assert_eq!(keys.at(pos2(-50.0, 600.0)), 48);
            assert_eq!(keys.at(pos2(5000.0, 600.0)), 48 + octaves * 12);
        }
    }
}
