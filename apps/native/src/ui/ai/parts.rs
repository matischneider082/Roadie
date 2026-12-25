//! What the pages of the panel are made of.

use crate::{
    theme::{self, size},
    ui::widgets::{
        focus_ring, line, line_width,
        paint::{across, down, touched},
        Button, Entry,
    },
};
use eframe::egui::{
    accesskit::Role, pos2, text::LayoutJob, vec2, Color32, FontId, Id, Rect, Response, Sense, Ui,
    WidgetInfo,
};
use std::sync::Arc;

/// The text of an answer or a problem, for reading at arm's length.
pub const TALK: f32 = 19.0;

/// Running text with air between its lines.
pub fn paragraph(
    ui: &Ui,
    text: &str,
    font: FontId,
    ink: Color32,
    width: f32,
) -> Arc<eframe::egui::Galley> {
    let mut job = LayoutJob::simple(text.into(), font, ink, width);
    for section in &mut job.sections {
        section.format.line_height = Some((section.format.font_id.size * 1.36).round());
    }
    ui.painter().layout_job(job)
}

/// Running text under what came before it, over as many lines as it takes.
pub fn say(ui: &mut Ui, text: &str, font: FontId, ink: Color32) -> Rect {
    let width = ui.available_width();
    let galley = paragraph(ui, text, font, ink, width);
    let (_, rect) = ui.allocate_space(vec2(width, galley.size().y));
    ui.painter().galley(rect.min, galley, ink);
    rect
}

pub fn hint(ui: &mut Ui, text: &str) -> Rect {
    say(ui, text, theme::text(size::BODY), theme::QUIET)
}

/// The title of a part of a page.
pub fn title(ui: &mut Ui, text: &str) {
    say(ui, text, theme::medium(18.0), theme::IVORY);
}

/// A sentence that needs attention, marked at its side.
pub fn trouble(ui: &mut Ui, text: &str) {
    let width = ui.available_width() - 17.0;
    let galley = paragraph(ui, text, theme::text(TALK), theme::IVORY, width);
    let height = galley.size().y;
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
    down(
        ui.painter(),
        rect.left() + 1.0,
        rect.y_range(),
        2.0,
        theme::IVORY,
    );
    ui.painter()
        .galley(rect.min + vec2(17.0, 0.0), galley, theme::IVORY);
}

/// What stands at the end of an [`entry`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End<'a> {
    Nothing,
    /// Leads to another page, with a word about its state.
    Leads(&'a str),
    /// The chosen one of several.
    Chosen,
}

/// One of a list that fills the width: a name, a line or two about it, and where it leads.
pub fn entry(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    detail: &str,
    end: End,
) -> Response {
    let entry = match end {
        End::Leads(state) => Entry::leads(name).word(state).word_ink(theme::IVORY),
        End::Chosen => Entry::choice(name, true),
        End::Nothing => Entry::choice(name, false),
    };
    entry.about(detail).salt(salt).show(ui)
}

/// A link to a page on the web.
pub fn link(ui: &mut Ui, text: &str) -> bool {
    let font = theme::label(size::LABEL);
    let wide = line_width(ui.painter(), text, &font).min(ui.available_width());
    let (_, rect) = ui.allocate_space(vec2(wide, size::TOUCH));
    let response = ui.interact(rect, ui.unique_id().with(("link", text)), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, text));
    let around = rect.expand2(vec2(12.0, 0.0));
    touched(ui, around, &response);
    let ink = theme::IVORY;
    let painter = ui.painter();
    let at = line(
        painter,
        rect.left_center(),
        eframe::egui::Align2::LEFT_CENTER,
        text,
        &font,
        ink,
        wide + 1.0,
    );
    across(painter, at.x_range(), at.bottom(), 1.0, theme::QUIET);
    if response.has_focus() {
        focus_ring(ui, around);
    }
    response.clicked()
}

/// Small choices one after the other, over as many rows as they need.
pub struct Chips {
    pub places: Vec<Rect>,
    pub height: f32,
}

impl Chips {
    /// Where chips with these words go. The first word of a line begins at the left of `corner`, and what can be touched
    /// a little before it.
    pub fn new(ui: &Ui, words: &[&str], corner: eframe::egui::Pos2, width: f32) -> Self {
        Self::lettered(ui, words, &theme::label(size::LABEL), corner, width)
    }

    /// The same for words in these letters.
    pub fn lettered(
        ui: &Ui,
        words: &[&str],
        font: &FontId,
        corner: eframe::egui::Pos2,
        width: f32,
    ) -> Self {
        const AIR: f32 = Button::AIR;
        let (corner, width) = (pos2(corner.x - AIR, corner.y), width + 2.0 * AIR);
        let mut at = corner;
        let mut places = Vec::with_capacity(words.len());
        for word in words {
            let wide = (line_width(ui.painter(), word, font) + 2.0 * AIR)
                .max(size::TOUCH)
                .min(width);
            if at.x > corner.x && at.x + wide > corner.x + width + 0.5 {
                at = pos2(corner.x, at.y + size::TOUCH + size::GAP);
            }
            places.push(Rect::from_min_size(at, vec2(wide, size::TOUCH)));
            at.x += wide + size::GAP;
        }
        Self {
            height: at.y + size::TOUCH - corner.y,
            places,
        }
    }
}

/// Bring a field that has just been tapped to the top, so that the touch keyboard does not cover it.
pub fn keep_in_sight(ui: &Ui, field: &Response) {
    if field.gained_focus() {
        let around = field.rect.expand2(vec2(0.0, 40.0));
        ui.scroll_to_rect(around, Some(eframe::egui::Align::Min));
    }
}

/// The name of a text field, above it, and the place for the field.
pub fn field_place(ui: &mut Ui, name: &str) -> Rect {
    title(ui, name);
    ui.add_space(6.0);
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 52.0));
    rect
}

/// Tell screen readers what a text field is for.
pub fn name_field(ui: &Ui, id: Id, name: &str) {
    ui.ctx()
        .accesskit_node_builder(id, |node| node.set_label(name));
}

/// Ids of text fields are fixed, so that they can be given the cursor and be forgotten.
pub fn field_id(name: &str) -> Id {
    Id::unique(("ask panel", name))
}
