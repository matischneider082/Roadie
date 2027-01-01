//! The lists that sounds are chosen from: names in columns, with a lamp before the current one.

use super::sounds::is_loading;
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        frame::pick,
        widgets::{
            balanced, focus_ring, line, line_width, paint, paint_name, scrolling, square, touched,
            Icon, NAME_AIR,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, text::LayoutJob, vec2, Align, Align2, Color32, FontId, Galley, Painter,
    Rect, Response, Sense, Ui, WidgetInfo,
};
use rh_model::{Patch, Track};
use std::sync::Arc;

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
        let seen = ((room.height() + 0.5) / size::TOUCH).floor().max(1.0);
        let shown = seen.min(rows.max(1) as f32);
        let high = (room.height() / shown).clamp(size::TOUCH, 54.0);
        Self {
            across,
            step,
            high,
            rows,
        }
    }

    /// For several lists below each other, with so much between them in all.
    pub fn below_each_other(room: Rect, counts: &[usize], between: f32) -> Self {
        let across = Self::new(room, 0).across;
        let rows: usize = counts.iter().map(|count| count.div_ceil(across)).sum();
        Self::new(room.with_max_y(room.bottom() - between), rows * across)
    }

    /// So many more in the same columns and rows.
    pub fn of(&self, count: usize) -> Self {
        Self {
            rows: count.div_ceil(self.across),
            ..*self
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

/// What a list of sounds was used for in this frame.
#[derive(Default)]
pub struct Met {
    /// The sound that was tapped and is not on yet, by its id.
    pub picked: Option<String>,
    /// What the sound is good for that somebody looks at.
    pub looks: Option<String>,
}

impl Met {
    pub fn with(&mut self, patch: &Patch, response: &Response, on: bool) {
        if on {
            return;
        }
        if response.clicked() {
            self.picked = Some(patch.id.clone());
        }
        // With the pointer, with a finger that is still down, or with the Tab key.
        if response.hovered() || response.is_pointer_button_down_on() || response.has_focus() {
            self.looks = Some(patch.blurb.clone());
        }
    }
}

/// All of these sounds at once.
pub fn grid(
    ui: &mut Ui,
    rect: Rect,
    studio: &Studio,
    track: &Track,
    list: &[&Patch],
    reveal: bool,
) -> Met {
    let grid = Grid::new(rect, list.len());
    let category = list.first().map(|p| p.category as u8);
    let mut met = Met::default();
    scrolling(ui, rect, ("sounds", category), grid.height(), |ui, area| {
        for (i, patch) in list.iter().enumerate() {
            let tile = grid.tile(area, i);
            let on = patch.id == track.patch.id;
            if on && reveal {
                ui.scroll_to_rect(tile, None);
            }
            let loading = is_loading(studio, patch);
            met.with(patch, &sound_tile(ui, tile, patch, on, loading), on);
        }
    });
    met
}

/// A sound to tap. What it is good for is read out with its name. A name that is too long for its line gets two.
pub fn sound_tile(ui: &Ui, rect: Rect, patch: &Patch, on: bool, loading: bool) -> Response {
    let id = ui.unique_id().with(("sound", &patch.id));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, &patch.name));
    about(ui, &response, &patch.blurb);
    if ui.is_rect_visible(rect) {
        let size = theme::measures(ui.ctx()).list;
        let font = |size| match on {
            true => theme::medium(size),
            false => theme::text(size),
        };
        let painter = ui.painter();
        let room = rect.width() - NAME_AIR - 6.0;
        // The smallest size `paint_name` takes before it cuts.
        let one = line_width(painter, &patch.name, &font(size - 5.0)) <= room;
        let name = if one {
            paint_name(ui, rect, &response, &patch.name, size, on)
        } else {
            paint_name(ui, rect, &response, "", size, on);
            let ink = if on { theme::IVORY } else { theme::CHOICE };
            let lines = |size| over_two_lines(painter, &patch.name, font(size), ink, room);
            let larger = [17.0, size::BODY].into_iter().map(lines);
            let text = larger.into_iter().find(|text| !text.elided);
            let text = text.unwrap_or_else(|| lines(size::SMALL));
            let middle = pos2(rect.left() + NAME_AIR, rect.center().y);
            let place = Align2::LEFT_CENTER.anchor_size(middle, text.size());
            painter.galley(place.min, text, ink);
            place
        };
        if loading {
            paint::progress(ui, name.x_range(), rect.bottom() - 6.0);
        }
    }
    response
}

/// A name over two lines, cut where even those are not enough.
fn over_two_lines(
    painter: &Painter,
    name: &str,
    font: FontId,
    ink: Color32,
    room: f32,
) -> Arc<Galley> {
    let text = balanced(painter, name, &font, ink, room, Align::LEFT);
    if text.rows.len() <= 2 {
        return text;
    }
    let mut job = LayoutJob::simple(name.into(), font, ink, room);
    job.wrap.max_rows = 2;
    painter.layout_job(job)
}

/// Read out after the name of a control.
pub fn about(ui: &Ui, response: &Response, words: &str) {
    if !words.is_empty() {
        let id = response.id;
        ui.ctx()
            .accesskit_node_builder(id, |node| node.set_description(words));
    }
}

/// How wide [`action_tile`] has to be for all of its words.
pub fn action_width(ui: &Ui, label: &str, detail: &str) -> f32 {
    let label = line_width(ui.painter(), label, &theme::label(size::LABEL));
    let detail = line_width(ui.painter(), detail, &theme::text(size::SMALL));
    (NAME_AIR + GLYPH + label.max(detail) + 8.0).ceil()
}

/// A glyph before a deed, and the space after it.
const GLYPH: f32 = 30.0;

/// What stands there.
#[derive(Clone, Copy)]
pub enum Sign {
    Of(Icon),
    /// Its pick, where Roadie is the one who does it.
    Roadie,
}

impl From<Icon> for Sign {
    fn from(icon: Icon) -> Self {
        Self::Of(icon)
    }
}

/// Something to do in the place of a sound: a deed with its glyph, and a few words about it under it, which are cut where
/// they are too long and read out whole.
pub fn action_tile(
    ui: &Ui,
    rect: Rect,
    sign: impl Into<Sign>,
    label: &str,
    detail: &str,
    enabled: bool,
) -> Response {
    let id = ui.unique_id().with(("action", label));
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    about(ui, &response, detail);
    touched(ui, rect, &response);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    let ink = if enabled {
        theme::IVORY
    } else {
        theme::ENGRAVED
    };
    words_with_sign(ui, rect, sign.into(), label, detail, ink);
    response
}

/// Something that has been done, in the place of the deed. There is nothing to tap.
pub fn told(ui: &Ui, rect: Rect, icon: Icon, label: &str, detail: &str) {
    words_with_sign(ui, rect, icon.into(), label, detail, theme::QUIET);
    let id = ui.unique_id().with(("told", label));
    let response = ui.interact(rect, id, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, label));
    // The words of a label are its value, and only what has a name is found by it.
    ui.ctx()
        .accesskit_node_builder(id, |node| node.set_label(label));
    about(ui, &response, detail);
}

fn words_with_sign(ui: &Ui, rect: Rect, sign: Sign, label: &str, detail: &str, ink: Color32) {
    let painter = ui.painter();
    let left = rect.left() + NAME_AIR;
    let y = rect.center().y;
    let (first, second) = if detail.is_empty() {
        (y, None)
    } else {
        (y - 9.5, Some(y + 12.0))
    };
    let at = pos2(left + 11.0, first);
    match sign {
        Sign::Of(icon) => icon.paint(painter, square(at, 22.0), ink),
        Sign::Roadie => pick(painter, at, 22.0),
    }
    let x = left + GLYPH;
    let room = rect.right() - x - 6.0;
    let (from, font) = (Align2::LEFT_CENTER, theme::label(size::LABEL));
    line(painter, pos2(x, first), from, label, &font, ink, room);
    if let Some(second) = second {
        let font = theme::text(size::SMALL);
        // An explanation can always be read.
        let at = pos2(x, second);
        line(painter, at, from, detail, &font, theme::QUIET, room);
    }
}

/// Two lines: a name, and something quieter close under it. The letters begin [`NAME_AIR`] after the left edge. `here`
/// is how far before them a line stands that says where you are in the list: names beside each other have it under them,
/// and these one beside them.
pub fn two_lines(ui: &Ui, rect: Rect, first: &str, second: &str, ink: Color32, here: Option<f32>) {
    let painter = ui.painter();
    let left = rect.left() + NAME_AIR;
    let room = rect.right() - left - 6.0;
    let y = rect.center().y;
    let from = Align2::LEFT_CENTER;
    // Rather a little smaller than cut off.
    let fits = |size: &f32| line_width(painter, first, &theme::text(*size)) <= room;
    let size = [size::VIEW, 18.0, 17.0].into_iter().find(fits);
    let font = theme::text(size.unwrap_or(size::BODY));
    let small = theme::text(size::SMALL);
    line(painter, pos2(left, y - 10.0), from, first, &font, ink, room);
    let below = pos2(left, y + 12.5);
    line(painter, below, from, second, &small, theme::QUIET, room);
    if let Some(before) = here {
        // From the top of the first letters to the foot of the last ones.
        paint::down(painter, left - before, y - 17.0..=y + 18.0, 2.0, ink);
    }
}
