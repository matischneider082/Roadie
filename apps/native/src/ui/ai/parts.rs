//! What the pages of the panel are made of.

use crate::{
    theme::{self, size},
    ui::widgets::{
        among, focus_ring, line, line_width,
        paint::{across, down, fade_scrolled, side_margin, touched},
        square, Button, Entry, Icon,
    },
};
use eframe::egui::{
    accesskit::{Live, Role},
    pos2,
    text::LayoutJob,
    vec2, Align, Align2, Color32, FontId, Frame, Galley, Id, Margin, Pos2, Rect, Response,
    ScrollArea, Sense, Ui, UiBuilder, Vec2, WidgetInfo,
};
use std::sync::Arc;

/// The text of an answer or a problem, for reading at arm's length.
pub const TALK: f32 = 19.0;

/// Running text with air between its lines.
pub fn paragraph(ui: &Ui, text: &str, font: FontId, ink: Color32, width: f32) -> Arc<Galley> {
    lines(ui, text, font, ink, width, usize::MAX)
}

/// The same with no more lines than these. What does not fit is left out, with three dots.
fn lines(ui: &Ui, text: &str, font: FontId, ink: Color32, width: f32, most: usize) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.into(), font, ink, width);
    job.wrap.max_rows = most;
    for section in &mut job.sections {
        section.format.line_height = Some((section.format.font_id.size * 1.36).round());
    }
    ui.painter().layout_job(job)
}

/// Words that are painted here, for whoever reads the page with a screen reader. A [`Role::Status`] or [`Role::Alert`]
/// is read out whenever it changes.
pub fn aloud(ui: &Ui, rect: Rect, tag: &str, role: Role, words: &str) {
    spoken(ui, ui.unique_id().with(("said", tag)), rect, role, words);
}

fn spoken(ui: &Ui, id: Id, rect: Rect, role: Role, words: &str) {
    if words.is_empty() {
        return;
    }
    let response = ui.interact(rect, id, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(role, true, words));
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_label(words);
        match role {
            Role::Status => node.set_live(Live::Polite),
            Role::Alert => node.set_live(Live::Assertive),
            _ => {}
        }
    });
}

/// Running text under what came before it, over as many lines as it takes.
pub fn say(ui: &mut Ui, text: &str, font: FontId, ink: Color32) -> Rect {
    say_as(ui, Role::Label, text, font, ink)
}

/// The same for a heading, or for something new.
pub fn say_as(ui: &mut Ui, role: Role, text: &str, font: FontId, ink: Color32) -> Rect {
    let galley = paragraph(ui, text, font, ink, ui.available_width());
    put(ui, galley, ink, role, text)
}

/// What the player had asked for. They know it, so its first lines are enough; all of it is read out.
pub fn asked(ui: &mut Ui, wish: &str) -> Rect {
    let (font, ink) = (theme::text(size::BODY), theme::QUIET);
    let galley = lines(ui, wish, font, ink, ui.available_width(), 2);
    put(ui, galley, ink, Role::Label, wish)
}

fn put(ui: &mut Ui, text: Arc<Galley>, ink: Color32, role: Role, words: &str) -> Rect {
    let (id, rect) = ui.allocate_space(vec2(ui.available_width(), text.size().y));
    ui.painter().galley(rect.min, text, ink);
    spoken(ui, id.with("said"), rect, role, words);
    rect
}

pub fn hint(ui: &mut Ui, text: &str) -> Rect {
    say(ui, text, theme::text(size::BODY), theme::QUIET)
}

/// The title of a part of a page.
pub fn title(ui: &mut Ui, text: &str) {
    say_as(ui, Role::Heading, text, theme::medium(18.0), theme::IVORY);
}

/// A sentence that needs attention, marked at its side.
pub fn trouble(ui: &mut Ui, text: &str) {
    let width = ui.available_width() - 17.0;
    let galley = paragraph(ui, text, theme::text(TALK), theme::IVORY, width);
    let height = galley.size().y;
    let (id, rect) = ui.allocate_space(vec2(ui.available_width(), height));
    spoken(ui, id.with("said"), rect, Role::Alert, text);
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

/// From the number of a step to its words.
pub const INDENT: f32 = 26.0;

/// A line of a list. Its number, or its point, hangs before it.
pub fn step(ui: &mut Ui, mark: &str, words: &str, font: FontId) {
    let width = ui.available_width();
    let galley = paragraph(ui, words, font, theme::IVORY, width - INDENT);
    let (id, rect) = ui.allocate_space(vec2(width, galley.size().y));
    let first = galley.rows.first().map_or(23.0, |r| r.height());
    line(
        ui.painter(),
        pos2(rect.left(), rect.top() + first / 2.0),
        Align2::LEFT_CENTER,
        mark,
        &theme::label(size::LABEL),
        theme::QUIET,
        INDENT,
    );
    ui.painter()
        .galley(rect.min + vec2(INDENT, 0.0), galley, theme::IVORY);
    let words = format!("{mark} {words}");
    spoken(ui, id.with("said"), rect, Role::Label, &words);
}

/// What stands at the end of an [`entry`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End<'a> {
    Nothing,
    /// Leads to another page, with a word about its state.
    Leads(&'a str),
    /// The one of several that is in use.
    Chosen,
}

/// One of a list that fills the width: a name, a line or two about it, and where it leads.
pub fn entry(
    ui: &mut Ui,
    tag: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    detail: &str,
    end: End,
) -> Response {
    let entry = match end {
        End::Leads(state) => Entry::leads(name).word(state).word_ink(theme::IVORY),
        End::Chosen => Entry::deed(name).word(IN_USE).word_ink(theme::IVORY),
        End::Nothing => Entry::choice(name, false),
    };
    let response = entry.about(detail).tag(tag).show(ui);
    if end == End::Chosen {
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, true, name));
    }
    let more = match end {
        End::Leads(state) if !state.is_empty() => format!("{state}. {detail}"),
        _ => detail.to_owned(),
    };
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_description(more));
    response
}

/// At the end of the one that is asked now.
pub const IN_USE: &str = "In use";

/// A link to a page on the web.
pub fn link(ui: &mut Ui, text: &str) -> bool {
    link_that_says(ui, text, text)
}

/// The same for words that only make sense next to something else. Screen readers say `says`.
pub fn link_that_says(ui: &mut Ui, text: &str, says: &str) -> bool {
    let wide = line_width(ui.painter(), text, &theme::label(size::LABEL));
    let wide = wide.min(ui.available_width());
    let (_, rect) = ui.allocate_space(vec2(wide, size::TOUCH));
    link_at(ui, rect.left_center(), text, says).1
}

/// The same with its first letter exactly here. Returns where it is as well.
pub fn link_at(ui: &Ui, left: Pos2, text: &str, says: &str) -> (Rect, bool) {
    let font = theme::label(size::LABEL);
    let room = ui.max_rect().right() - left.x;
    let wide = line_width(ui.painter(), text, &font).min(room);
    let corner = left - vec2(0.0, size::TOUCH / 2.0);
    let rect = Rect::from_min_size(corner, vec2(wide, size::TOUCH));
    let response = ui.interact(rect, ui.unique_id().with(("link", text)), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, says));
    let around = rect.expand2(vec2(12.0, 0.0));
    touched(ui, around, &response);
    let painter = ui.painter();
    let (middle, ink) = (Align2::LEFT_CENTER, theme::IVORY);
    let at = line(painter, left, middle, text, &font, ink, wide + 1.0);
    across(painter, at.x_range(), at.bottom(), 1.0, theme::QUIET);
    if response.has_focus() {
        focus_ring(ui, around);
    }
    (rect, response.clicked())
}

/// After the word of a [`way`]: its arrow, and the space before it.
const ARROW: f32 = 18.0;

/// A word that leads to another page of the panel, with an arrow after it.
pub fn way(ui: &Ui, rect: Rect, words: &str) -> Response {
    with_arrow(ui, rect, words, Icon::ChevronRight)
}

/// The same under what came before it.
pub fn way_on(ui: &mut Ui, words: &str) -> bool {
    let rect = place_under(ui, words);
    way(ui, rect, words).clicked()
}

/// A word with more behind it. The arrow after it says whether that is shown below.
pub fn fold(ui: &mut Ui, words: &str, open: bool) -> bool {
    let rect = place_under(ui, words);
    let icon = match open {
        true => Icon::ChevronUp,
        false => Icon::ChevronDown,
    };
    let response = with_arrow(ui, rect, words, icon);
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_expanded(open));
    response.clicked()
}

fn place_under(ui: &mut Ui, words: &str) -> Rect {
    let wide = way_width(ui, words) - Button::AIR;
    let (_, rect) = ui.allocate_space(vec2(wide, size::TOUCH));
    rect.with_min_x(rect.left() - Button::AIR)
}

fn with_arrow(ui: &Ui, rect: Rect, words: &str, arrow: Icon) -> Response {
    let response = Button::new(words).left().at(ui, rect);
    let at = pos2(rect.right() - Button::AIR - 4.0, rect.center().y);
    arrow.paint(ui.painter(), square(at, 16.0), theme::QUIET);
    response
}

/// How wide that gets.
pub fn way_width(ui: &Ui, words: &str) -> f32 {
    Button::new(words).size(ui).x + ARROW
}

/// Show all that is in a part that scrolls. What the keys lead to comes into sight, even if it is still outside and
/// draws nothing. Returns whether something there has the focus.
pub fn following(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> bool {
    let ((), has) = among(ui, add);
    if let Some((id, rect)) = has {
        if note_focus(ui, id) != id {
            ui.scroll_to_rect(rect.expand(16.0), None);
        }
    }
    has.is_some()
}

/// A button that stands where another one was in the last frame takes the keys from it.
pub fn takes_over(ui: &Ui, place: &str, button: &Response) {
    let place = Id::unique(("keys of", place));
    let last = ui.data_mut(|d| {
        let last = d.get_temp_mut_or_insert_with(place, || button.id);
        std::mem::replace(last, button.id)
    });
    if last != button.id && ui.memory(|m| m.has_focus(last)) {
        button.request_focus();
        ui.ctx().request_repaint();
    }
}

/// What has the focus in a part that scrolls. Returns what had it before.
fn note_focus(ui: &Ui, now: Id) -> Id {
    let last = Id::unique("last focus in a column");
    ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or_insert_with(last, || Id::NULL), now))
}

/// A column that is as wide as the panel and scrolls, with this much air above and below what is in it. Returns whether
/// something there has the focus.
pub fn scrolls(
    ui: &mut Ui,
    area: Rect,
    tag: impl std::hash::Hash + std::fmt::Debug,
    air: [i8; 2],
    add: impl FnOnce(&mut Ui),
) -> bool {
    let tag = Id::NULL.with(tag);
    // The hairline at the edge of the panel stays.
    let area = area.shrink2(vec2(1.0, 0.0));
    let margin = side_margin(ui) - 1.0;
    let mut part = ui.new_child(UiBuilder::new().max_rect(area).id_salt(tag));
    part.set_clip_rect(area.intersect(ui.clip_rect()));
    let mut has_keys = false;
    let out = ScrollArea::vertical()
        .id_salt(tag)
        .auto_shrink(false)
        .show(&mut part, |ui| {
            let margin = Margin {
                left: margin as i8,
                right: margin as i8,
                top: air[0],
                bottom: air[1],
            };
            Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.set_width(area.width() - margin.sum().x);
                ui.spacing_mut().item_spacing.y = 0.0;
                has_keys = following(ui, add);
            });
        });
    fade_scrolled(ui.painter(), &out);
    has_keys
}

/// The first line of what is new comes to the top of its column, for so many frames as `reveal` says. `keys`: it takes
/// them from a button that is gone, and the Tab key goes on from there.
pub fn arrive(ui: &Ui, first: Rect, words: &str, reveal: &mut u8, keys: bool) {
    let id = ui.unique_id().with("newest");
    if keys {
        ui.memory_mut(|m| m.request_focus(id));
    }
    // Nothing that can be tapped, so it is no stop for the keys later on.
    if ui.memory(|m| m.has_focus(id)) {
        let response = ui.interact(first, id, Sense::focusable_noninteractive());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, words));
        ui.ctx()
            .accesskit_node_builder(id, |node| node.set_label(words));
        focus_ring(ui, first.expand2(vec2(8.0, 2.0)));
    }
    if *reveal > 0 {
        // More than once, as egui may throw a frame away and draw it again.
        *reveal -= 1;
        let top = Rect::from_min_size(first.min - vec2(0.0, size::GAP), Vec2::ZERO);
        ui.scroll_to_rect(top, Some(Align::Min));
        ui.ctx().request_repaint();
    }
}

/// Words that a tap sends as they stand here, over as many rows as they need. Returns which ones were tapped.
pub fn wishes(ui: &mut Ui, all: &[&str], font: FontId, enabled: bool) -> Option<usize> {
    let (corner, width) = (ui.cursor().min, ui.available_width());
    let chips = Chips::lettered(ui, all, &font, corner, width);
    let (id, _) = ui.allocate_space(vec2(width, chips.height));
    let ink = if enabled {
        theme::CHOICE
    } else {
        theme::ENGRAVED
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let mut tapped = None;
    for (i, (words, place)) in all.iter().zip(&chips.places).enumerate() {
        let response = ui.interact(*place, id.with(i), sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, *words));
        if response.clicked() {
            tapped = Some(i);
        }
        if !ui.is_rect_visible(*place) {
            continue;
        }
        touched(ui, *place, &response);
        if response.has_focus() {
            focus_ring(ui, *place);
        }
        let text = paragraph(ui, words, font.clone(), ink, chips.room);
        let y = place.center().y - text.size().y / 2.0;
        let at = pos2(place.left() + Button::AIR, y);
        ui.painter().galley(at, text, ink);
    }
    tapped
}

/// Small choices one after the other, over as many rows as they need.
pub struct Chips {
    /// For the words of each.
    room: f32,
    pub places: Vec<Rect>,
    pub height: f32,
}

impl Chips {
    /// Where chips with these words go. The first word of a line begins at the left of `corner`, and what can be touched
    /// a little before it.
    pub fn new(ui: &Ui, words: &[&str], corner: Pos2, width: f32) -> Self {
        Self::lettered(ui, words, &theme::label(size::LABEL), corner, width)
    }

    /// The same for words in these letters.
    pub fn lettered(ui: &Ui, words: &[&str], font: &FontId, corner: Pos2, width: f32) -> Self {
        const AIR: f32 = Button::AIR;
        let room = width;
        let (corner, width) = (pos2(corner.x - AIR, corner.y), width + 2.0 * AIR);
        let (mut at, mut high) = (corner, size::TOUCH);
        let mut places = Vec::with_capacity(words.len());
        for word in words {
            let wide = line_width(ui.painter(), word, font);
            let place = if wide <= room {
                vec2((wide + 2.0 * AIR).max(size::TOUCH), size::TOUCH)
            } else {
                // On a row of its own, over as many lines as it takes.
                let text = paragraph(ui, word, font.clone(), theme::IVORY, room);
                vec2(width, (text.size().y + 18.0).max(size::TOUCH))
            };
            if at.x > corner.x && at.x + place.x > corner.x + width + 0.5 {
                at = pos2(corner.x, at.y + high + size::GAP);
                high = size::TOUCH;
            }
            places.push(Rect::from_min_size(at, place));
            at.x += place.x + size::GAP;
            high = high.max(place.y);
        }
        Self {
            room,
            height: at.y + high - corner.y,
            places,
        }
    }
}

/// Bring a field that has just been tapped to the top, so that the touch keyboard does not cover it.
pub fn keep_in_sight(ui: &Ui, field: &Response) {
    if field.gained_focus() {
        note_focus(ui, field.id);
        let around = field.rect.expand2(vec2(0.0, 40.0));
        ui.scroll_to_rect(around, Some(Align::Min));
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
