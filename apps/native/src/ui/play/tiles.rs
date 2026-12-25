//! The lists that sounds are chosen from: names in columns, with a lamp before the current one.

use super::sounds::is_loading;
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::widgets::{
        focus_ring, line, line_width, paint, paint_name, scrolling, square, touched, Icon, NAME_AIR,
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Color32, Rect, Response, Sense, Ui, WidgetInfo,
};
use rh_model::{Patch, Track};

/// Lists reach so far left of the text edge, so that lamps have room.
pub const MARGIN: f32 = NAME_AIR + 4.0;

/// Where names go: three in a row, or two where that is too narrow.
pub struct Grid {
    across: usize,
    step: f32,
    high: f32,
    rows: usize,
}

impl Grid {
    /// `room` begins [`MARGIN`] left of the text edge.
    pub fn new(room: Rect, count: usize) -> Self {
        let across = if room.width() < 560.0 { 2 } else { 3 };
        // The last column has no neighbour to keep away from.
        let step = (room.width() - 4.0) / across as f32;
        let rows = count.div_ceil(across);
        // As many whole rows as fit, not further apart than reads well.
        let seen = (room.height() / size::TOUCH).floor().max(1.0);
        let shown = seen.min(rows.max(1) as f32);
        let high = (room.height() / shown).clamp(size::TOUCH, 54.0);
        Self {
            across,
            step,
            high,
            rows,
        }
    }

    pub fn height(&self) -> f32 {
        self.rows as f32 * self.high
    }

    pub fn tile(&self, area: Rect, i: usize) -> Rect {
        let corner = vec2(
            4.0 + (i % self.across) as f32 * self.step,
            (i / self.across) as f32 * self.high,
        );
        Rect::from_min_size(area.min + corner, vec2(self.step - 2.0, self.high))
    }
}

/// All of these sounds at once. Returns the one that was tapped.
pub fn grid(
    ui: &mut Ui,
    rect: Rect,
    studio: &Studio,
    track: &Track,
    list: &[&Patch],
    reveal: bool,
) -> Option<String> {
    let grid = Grid::new(rect, list.len());
    let category = list.first().map(|p| p.category as u8);
    let mut picked = None;
    scrolling(ui, rect, ("sounds", category), grid.height(), |ui, area| {
        for (i, patch) in list.iter().enumerate() {
            let tile = grid.tile(area, i);
            let on = patch.id == track.patch.id;
            if on && reveal {
                ui.scroll_to_rect(tile, None);
            }
            let loading = is_loading(studio, patch);
            if sound_tile(ui, tile, patch, on, loading, 0.0).clicked() && !on {
                picked = Some(patch.id.clone());
            }
        }
    });
    picked
}

/// A sound to tap. `keep` is the space on the right that something else needs.
pub fn sound_tile(
    ui: &Ui,
    rect: Rect,
    patch: &Patch,
    on: bool,
    loading: bool,
    keep: f32,
) -> Response {
    let id = ui.unique_id().with(("sound", &patch.id));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, &patch.name));
    if ui.is_rect_visible(rect) {
        let size = theme::measures(ui.ctx()).list;
        let room = rect.with_max_x(rect.right() - keep);
        let name = paint_name(ui, room, &response, &patch.name, size, on);
        if loading {
            paint::progress(ui, name.x_range(), rect.bottom() - 6.0);
        }
    }
    response
}

/// How wide [`action_tile`] has to be for all of its words.
pub fn action_width(ui: &Ui, label: &str, detail: &str) -> f32 {
    let label = line_width(ui.painter(), label, &theme::label(size::LABEL));
    let detail = line_width(ui.painter(), detail, &theme::text(size::SMALL));
    (NAME_AIR + GLYPH + label.max(detail) + 8.0).ceil()
}

/// A glyph before a deed, and the space after it.
const GLYPH: f32 = 30.0;

/// Something to do in the place of a sound: a deed with its glyph, and a few words about it where there is room.
pub fn action_tile(
    ui: &Ui,
    rect: Rect,
    icon: Icon,
    label: &str,
    detail: &str,
    enabled: bool,
) -> bool {
    let id = ui.unique_id().with(("action", label));
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    touched(ui, rect, &response);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    let painter = ui.painter();
    let ink = |usual| if enabled { usual } else { theme::ENGRAVED };
    let left = rect.left() + NAME_AIR;
    let y = rect.center().y;
    let (first, second) = if detail.is_empty() {
        (y, None)
    } else {
        (y - 9.5, Some(y + 12.0))
    };
    let icon_at = square(pos2(left + 11.0, first), 22.0);
    icon.paint(painter, icon_at, ink(theme::IVORY));
    let x = left + GLYPH;
    let room = rect.right() - x - 6.0;
    let (from, font) = (Align2::LEFT_CENTER, theme::label(size::LABEL));
    line(
        painter,
        pos2(x, first),
        from,
        label,
        &font,
        ink(theme::IVORY),
        room,
    );
    if let Some(second) = second {
        let font = theme::text(size::SMALL);
        // An explanation can always be read.
        line(
            painter,
            pos2(x, second),
            from,
            detail,
            &font,
            theme::QUIET,
            room,
        );
    }
    response.clicked()
}

/// Two lines: a name, and something quieter close under it. The letters begin [`NAME_AIR`] after the left edge. With
/// `here` it is where you are in the list: names beside each other have a line under them, and these one beside them.
pub fn two_lines(ui: &Ui, rect: Rect, first: &str, second: &str, ink: Color32, here: bool) {
    let painter = ui.painter();
    let left = rect.left() + NAME_AIR;
    let room = rect.right() - left - 6.0;
    let y = rect.center().y;
    let from = Align2::LEFT_CENTER;
    let (font, small) = (theme::text(size::VIEW), theme::text(size::SMALL));
    line(painter, pos2(left, y - 10.0), from, first, &font, ink, room);
    let below = pos2(left, y + 12.5);
    line(painter, below, from, second, &small, theme::QUIET, room);
    if here {
        // From the top of the first letters to the foot of the last ones.
        paint::down(painter, left - 11.0, y - 17.0..=y + 18.0, 2.0, ink);
    }
}
