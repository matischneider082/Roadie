//! Where you are: words beside each other, with a line under the one that is chosen.

use super::{
    line, line_width,
    paint::{across, focus_ring, touched},
};
use crate::theme::{self, size};
use eframe::egui::{accesskit::Role, pos2, vec2, Align2, Id, Pos2, Rect, Sense, Ui, WidgetInfo};

/// A row of places of which one is where you are: Play, Arrange, Mix. The chosen word is ivory with a line under it;
/// the others can be chosen.
///
/// ```ignore
/// let row = Places::new("view", &["Play", "Arrange", "Mix"], Some(0)).size(20.0).gap(38.0);
/// if let Some(i) = row.at(ui, pos2(48.0, 100.0)) { .. }
/// ```
///
/// A word can be touched over 48 pixels of height and half the way to its neighbours, at least 48 wide.
#[must_use = "call at"]
pub struct Places<'a> {
    labels: &'a [&'a str],
    chosen: Option<usize>,
    size: f32,
    gap: f32,
    enabled: bool,
    salt: Id,
}

impl<'a> Places<'a> {
    pub fn new(
        salt: impl std::hash::Hash + std::fmt::Debug,
        labels: &'a [&'a str],
        chosen: impl Into<Option<usize>>,
    ) -> Self {
        Self {
            labels,
            chosen: chosen.into(),
            size: size::LABEL,
            gap: 34.0,
            enabled: true,
            salt: Id::NULL.with(salt),
        }
    }
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
    /// Between two words.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// How wide each word is, and what can be touched around it. These cells stand side by side, each with its word
    /// in the middle.
    fn cells(&self, ui: &Ui) -> Vec<(f32, f32)> {
        let font = theme::label(self.size);
        let wide = |l: &&str| line_width(ui.painter(), l, &font);
        let cell = |w: f32| (w, (w + self.gap).max(size::TOUCH));
        self.labels.iter().map(wide).map(cell).collect()
    }

    /// From the beginning of the first word to the end of the last one.
    pub fn width(&self, ui: &Ui) -> f32 {
        let cells = self.cells(ui);
        let air = |cell: Option<&(f32, f32)>| cell.map_or(0.0, |(wide, cell)| (cell - wide) / 2.0);
        let all: f32 = cells.iter().map(|(_, cell)| cell).sum();
        all - air(cells.first()) - air(cells.last())
    }

    /// Less space between the words, and smaller ones if it must be, until they fit.
    pub fn fitted(mut self, ui: &Ui, room: f32) -> Self {
        /// Closer together than this, words run into each other.
        const LEAST: f32 = 14.0;
        let wanted = self.gap;
        for size in [self.size, size::DENSE, 16.0, size::SMALL] {
            self.size = size.min(self.size);
            self.gap = wanted;
            while self.width(ui) > room && self.gap > LEAST {
                self.gap -= 1.0;
            }
            if self.width(ui) <= room {
                break;
            }
        }
        self
    }

    /// The first word begins here, and this is the middle of its height. Returns the one that was tapped.
    pub fn at(self, ui: &Ui, start: Pos2) -> Option<usize> {
        let painter = ui.painter();
        let font = theme::label(self.size);
        let group = ui.unique_id().with(("places", self.salt));
        let mut picked = None;
        let cells = self.cells(ui);
        let mut left = start.x
            - cells
                .first()
                .map_or(0.0, |(wide, cell)| (cell - wide) / 2.0);
        for (i, (wide, cell)) in cells.into_iter().enumerate() {
            let corner = pos2(left, start.y - size::TOUCH / 2.0);
            let around = Rect::from_min_size(corner, vec2(cell, size::TOUCH));
            left += cell;
            let sense = if self.enabled {
                Sense::click()
            } else {
                Sense::hover()
            };
            let response = ui.interact(around, group.with(i), sense);
            let (on, label) = (self.chosen == Some(i), self.labels[i]);
            let role = Role::RadioButton;
            response.widget_info(|| WidgetInfo::selected(role, self.enabled, on, label));
            touched(ui, around.shrink2(vec2(2.0, 0.0)), &response);
            if response.has_focus() {
                focus_ring(ui, around);
            }
            let ink = match (self.enabled, on) {
                (false, _) => theme::ENGRAVED,
                (true, true) => theme::IVORY,
                (true, false) => theme::CHOICE,
            };
            let at = pos2(around.left() + (cell - wide) / 2.0, start.y);
            let from = Align2::LEFT_CENTER;
            let word = line(painter, at, from, label, &font, ink, wide + 1.0);
            if on {
                // At one height for all that stand beside each other, whatever their size.
                let under = start.y + (self.size * 0.86).round().min(15.0);
                across(painter, word.x_range(), under, 2.0, ink);
            }
            if response.clicked() && !on {
                picked = Some(i);
            }
        }
        picked
    }
}

/// [`Places`] along the middle of a rectangle, from its left edge, with no more space between them than there is.
pub fn places(
    ui: &Ui,
    rect: Rect,
    salt: impl std::hash::Hash + std::fmt::Debug,
    labels: &[&str],
    chosen: impl Into<Option<usize>>,
) -> Option<usize> {
    Places::new(salt, labels, chosen)
        .fitted(ui, rect.width())
        .at(ui, rect.left_center())
}
