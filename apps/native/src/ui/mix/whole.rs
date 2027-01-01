//! The name of a track as a whole, over the head of its strip, where that has no room for it.

use crate::{
    theme::{self, size},
    ui::widgets::{line, line_width, paint::floating},
};
use eframe::egui::{pos2, vec2, Align2, FontId, Id, LayerId, Order, Rect, Ui};

/// The two lines of a head, as they would be with enough room.
pub struct Whole<'a> {
    pub name: &'a str,
    pub about: &'a str,
    pub font: FontId,
    /// Where they begin, and the middle of each of them.
    pub left: f32,
    pub lines: [f32; 2],
}

impl Whole<'_> {
    /// Above everything else, and beside `taken` if that is in the way.
    pub fn show(&self, ui: &Ui, id: Id, taken: Option<Rect>) {
        /// Less than there is between a name and the lamp before it.
        const AIR: f32 = 9.0;
        const APART: f32 = 6.0;
        let painter = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, id));
        let window = ui.ctx().content_rect().shrink(4.0);
        let small = theme::text(size::SMALL);
        let wide = line_width(&painter, self.name, &self.font)
            .max(line_width(&painter, self.about, &small))
            .min(window.width() - 2.0 * AIR);
        let mut rect = Rect::from_min_max(
            pos2(self.left - AIR, self.lines[0] - 18.0),
            pos2(self.left + wide + AIR, self.lines[1] + 14.0),
        );
        if let Some(taken) = taken.filter(|taken| taken.intersects(rect)) {
            let mut left = taken.right() + APART;
            if left + rect.width() > window.right() {
                left = taken.left() - APART - rect.width();
            }
            rect = rect.translate(vec2(left - rect.left(), 0.0));
        }
        let into = (window.right() - rect.right()).min(0.0);
        let rect = rect.translate(vec2(into.max(window.left() - rect.left()), 0.0));
        floating(&painter, rect);
        let left = rect.left() + AIR;
        let from = Align2::LEFT_CENTER;
        for (words, y, font, ink) in [
            (self.name, self.lines[0], &self.font, theme::IVORY),
            (self.about, self.lines[1], &small, theme::QUIET),
        ] {
            line(&painter, pos2(left, y), from, words, font, ink, wide + 1.0);
        }
    }
}
