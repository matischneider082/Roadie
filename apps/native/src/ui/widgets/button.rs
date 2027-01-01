//! Everything that is tapped: deeds, answers, switches.

use super::{
    focus::bring_into_sight,
    icons::square,
    line, line_width,
    paint::{answer, lamp, stroke, touched},
    Icon,
};
use crate::{
    theme::{self, size},
    ui::typing::shortcut,
};
use eframe::egui::{
    self,
    accesskit::{Node, Role},
    pos2, vec2, Align2, Color32, FontId, Id, Rect, RectAlign, Response, Sense, StrokeKind, Tooltip,
    Ui, Vec2, WidgetInfo,
};

/// What a button is, which decides how it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    /// Something to do: an ivory word with a small glyph before it. The usual one.
    Deed,
    /// The answer the app is waiting for, filled with ivory. At most one on a screen.
    Answer,
    /// Another answer beside it, outlined.
    Second,
    /// Something that is on or off: a word with a lamp before it, or a glyph that is lit itself.
    Switch(bool),
}

/// A button with a label, an icon, or both. It has no surface; whatever is touched shows one while the finger is there.
///
/// ```ignore
/// if Button::new("Duplicate").icon(Icon::Duplicate).show(ui).clicked() { .. }
/// Button::new("Click").lamp(on).at(ui, rect);
/// Button::new("Let in").answer().at(ui, rect);
/// icon_button(Icon::Undo, "Undo").enabled(can_undo).at(ui, rect);
/// ```
///
/// The rectangle is what can be touched, at least 48 x 48. The content stands in its middle, or with [`Button::left`]
/// [`Button::AIR`] inside its left edge: `rect.left()` is then the text edge minus `AIR`.
///
/// Give buttons that repeat, for example one per track, a [`Button::tag`].
#[must_use = "call show or at"]
pub struct Button<'a> {
    label: &'a str,
    about: Option<&'a str>,
    known_as: Option<&'a str>,
    says: Option<&'a str>,
    key: Option<&'a str>,
    icon: Option<Icon>,
    icon_only: bool,
    over: bool,
    opens: bool,
    open: Option<bool>,
    look: Look,
    enabled: bool,
    font: FontId,
    icon_size: f32,
    ink: Option<Color32>,
    min: Vec2,
    left: bool,
    tag: Id,
}

impl<'a> Button<'a> {
    /// Between the content and the ends of what can be touched, on each side.
    pub const AIR: f32 = 14.0;
    /// The same inside an answer.
    const ANSWER_AIR: f32 = 22.0;
    /// The same beside a word under its glyph.
    pub const OVER_AIR: f32 = 6.0;
    /// How far the line under the word may reach out on each side.
    pub const OVERHANG: f32 = 8.0;
    /// Between a glyph and the word after it.
    const GAP: f32 = 8.0;
    /// A lamp and the space after it.
    const LAMP: f32 = 13.0;
    /// The chevron after a word that opens a menu, and the space before it.
    const OPENS: f32 = 18.0;

    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            about: None,
            known_as: None,
            says: None,
            key: None,
            icon: None,
            icon_only: false,
            over: false,
            opens: false,
            open: None,
            look: Look::Deed,
            enabled: true,
            font: theme::label(size::LABEL),
            icon_size: 22.0,
            ink: None,
            min: vec2(size::TOUCH, size::TOUCH),
            left: false,
            tag: Id::NULL,
        }
    }
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }
    /// The one answer the app is waiting for: Let in, Copy the link, Ask.
    pub fn answer(self) -> Self {
        self.look(Look::Answer)
    }
    /// The other answer.
    pub fn second(self) -> Self {
        self.look(Look::Second)
    }
    /// A switch: the lamp is lit while it is on.
    pub fn lamp(self, on: bool) -> Self {
        self.look(Look::Switch(on))
    }
    /// A tap opens a menu: a chevron after the word says so.
    pub fn opens(mut self) -> Self {
        self.opens = true;
        self
    }
    /// The glyph stands over the word, or the lamp of a switch, where a row has no room for them side by side.
    pub fn over(mut self) -> Self {
        self.over = true;
        self.font = theme::label(size::SMALL);
        self
    }
    /// It leads to a place, which may be where you are: then there is a line under the word.
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn font(mut self, font: FontId) -> Self {
        self.font = font;
        self
    }
    pub fn icon_size(mut self, side: f32) -> Self {
        self.icon_size = side;
        self
    }
    /// What will happen, in a quiet line under the word. It may reach a little into the air beside the button.
    pub fn about(mut self, words: &'a str) -> Self {
        self.about = Some(words);
        self
    }
    /// For a word that changes while a finger may be on it, such as a number: it stays the same button.
    pub fn known_as(mut self, name: &'a str) -> Self {
        self.known_as = Some(name);
        self
    }
    /// Another colour than ivory for a deed.
    pub fn ink(mut self, color: Color32) -> Self {
        self.ink = Some(color);
        self
    }
    /// Smallest size for [`Button::show`].
    pub fn min_size(mut self, min: impl Into<Vec2>) -> Self {
        self.min = min.into();
        self
    }
    /// Begin at the left instead of standing in the middle, for lists and rows along the text edge.
    pub fn left(mut self) -> Self {
        self.left = true;
        self
    }
    /// What screen readers say, for buttons whose label only makes sense next to something else.
    pub fn says(mut self, words: &'a str) -> Self {
        self.says = Some(words);
        self
    }
    /// The key that does the same, as in the list of keys. Like the name of a sign it is shown by [`in_words`].
    pub fn key(mut self, keys: Option<&'a str>) -> Self {
        self.key = keys;
        self
    }
    /// Tells apart buttons with the same label in the same place.
    pub fn tag(mut self, tag: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.tag = Id::NULL.with(tag);
        self
    }

    fn air(&self) -> f32 {
        match self.look {
            _ if self.over => Self::OVER_AIR,
            Look::Answer | Look::Second => Self::ANSWER_AIR,
            _ => Self::AIR,
        }
    }

    /// What stands before the word.
    fn before(&self) -> f32 {
        let lamp = matches!(self.look, Look::Switch(_)) && !self.icon_only;
        let icon = self.icon.map_or(0.0, |_| self.icon_size + Self::GAP);
        icon + if lamp { Self::LAMP } else { 0.0 }
    }

    /// The size [`Button::show`] takes.
    pub fn size(&self, ui: &Ui) -> Vec2 {
        let content = if self.icon_only {
            self.icon_size
        } else if self.over {
            line_width(ui.painter(), self.label, &self.font).max(self.icon_size)
        } else {
            let after = if self.opens { Self::OPENS } else { 0.0 };
            self.before() + line_width(ui.painter(), self.label, &self.font) + after
        };
        vec2(
            (content + 2.0 * self.air()).ceil().max(self.min.x),
            self.min.y,
        )
    }

    /// Place it where the layout of `ui` wants it.
    pub fn show(self, ui: &mut Ui) -> Response {
        let (_, rect) = ui.allocate_space(self.size(ui));
        self.at(ui, rect)
    }

    /// The same in a column of text: the word begins where the lines above it do.
    pub fn under(self, ui: &mut Ui) -> Response {
        let air = vec2(
            if self.look == Look::Deed {
                Self::AIR
            } else {
                0.0
            },
            0.0,
        );
        let (_, rect) = ui.allocate_space(self.size(ui) - air);
        self.at(ui, Rect::from_min_max(rect.min - air, rect.max))
    }

    /// Place it exactly here.
    pub fn at(self, ui: &Ui, rect: Rect) -> Response {
        let name = self.known_as.unwrap_or(self.label);
        let id = ui.unique_id().with(("button", name, self.tag));
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(rect, id, sense);
        response.widget_info(|| {
            let words = self.says.unwrap_or(self.label);
            match (self.look, self.open) {
                (_, Some(on)) | (Look::Switch(on), None) => {
                    WidgetInfo::selected(Role::Button, self.enabled, on, words)
                }
                _ => WidgetInfo::labeled(Role::Button, self.enabled, words),
            }
        });
        if ui.is_rect_visible(rect) {
            self.paint(ui, rect, &response);
        }
        let name = self.says.unwrap_or(self.label);
        let key = self.key.filter(|_| self.enabled).map(shortcut);
        if let Some(key) = &key {
            let tell = |node: &mut Node| node.set_keyboard_shortcut(key.as_ref());
            ui.ctx().accesskit_node_builder(response.id, tell);
        }
        // `Delete` needs no more words about the key of the same name.
        match key.filter(|key| key != self.label) {
            Some(key) if self.icon_only => in_words(&response, &format!("{name} ({key})")),
            Some(key) => in_words(&response, &key),
            None if self.icon_only => in_words(&response, name),
            None => {}
        }
        response
    }

    fn paint(&self, ui: &Ui, rect: Rect, response: &Response) {
        let painter = ui.painter();
        let pill = matches!(self.look, Look::Answer | Look::Second);
        // An answer is as high as a finger needs, however high its row is.
        let body = Rect::from_center_size(
            rect.center(),
            vec2(rect.width(), rect.height().min(size::TOUCH + 4.0)),
        );
        let round = body.height() / 2.0;
        let mut ink = match self.look {
            Look::Answer => theme::LOW,
            Look::Switch(false) => self.ink.unwrap_or(theme::CHOICE),
            Look::Switch(true) if self.icon_only => theme::LAMP,
            _ => self.ink.unwrap_or(theme::IVORY),
        };
        if !self.enabled {
            ink = theme::ENGRAVED;
        }
        if pill {
            let share = answer(ui, response.id, response.is_pointer_button_down_on());
            if self.look == Look::Answer && self.enabled {
                let fill = theme::mix(theme::IVORY, theme::GROUND, 0.28 * share);
                painter.rect_filled(body, round, fill);
            } else {
                painter.rect_filled(body, round, theme::TOUCH.gamma_multiply(share));
                let line = stroke(painter, 1.5, ink);
                painter.rect_stroke(body, round, line, StrokeKind::Inside);
            }
        } else {
            touched(ui, rect, response);
        }
        if response.has_focus() {
            let (around, round) = match pill {
                true => (body.expand(4.0), round + 4.0),
                false => (rect, size::RADIUS as f32),
            };
            super::paint::focus_ring_with(ui, around, round);
        }
        self.content(ui, rect, ink);
    }

    fn content(&self, ui: &Ui, rect: Rect, ink: Color32) {
        let painter = ui.painter();
        let mut y = rect.center().y;
        if let Some(icon) = self.icon.filter(|_| self.icon_only) {
            return icon.paint(painter, square(rect.center(), self.icon_size), ink);
        }
        if self.over {
            let glyph = pos2(rect.center().x, y - 10.0);
            match (self.look, self.icon) {
                (Look::Switch(on), _) => lamp(painter, glyph, on && self.enabled, 1.0),
                (_, Some(icon)) => icon.paint(painter, square(glyph, self.icon_size), ink),
                _ => {}
            }
            let word = pos2(rect.center().x, y + 14.0);
            let room = rect.width() - 4.0;
            let middle = Align2::CENTER_CENTER;
            line(painter, word, middle, self.label, &self.font, ink, room);
            return;
        }
        if let Some(about) = self.about {
            let at = pos2(rect.center().x, y + 12.0);
            let font = theme::label(size::SMALL);
            let room = rect.width() + 2.0 * Self::OVERHANG;
            let middle = Align2::CENTER_CENTER;
            line(painter, at, middle, about, &font, theme::QUIET, room);
            y -= 10.0;
        }
        let before = self.before();
        let after = if self.opens { Self::OPENS } else { 0.0 };
        let air = if self.left { Self::AIR } else { 4.0 };
        let room = rect.width() - 2.0 * air - before - after;
        let words = line_width(painter, self.label, &self.font).min(room);
        let mut x = if self.left {
            rect.left() + self.air()
        } else {
            rect.center().x - (before + words + after) / 2.0
        };
        if let Look::Switch(on) = self.look {
            // It hangs before the word, wherever that begins.
            lamp(painter, pos2(x, y), on && self.enabled, 1.0);
            x += Self::LAMP;
        }
        if let Some(icon) = self.icon {
            let middle = pos2(x + self.icon_size / 2.0, y);
            icon.paint(painter, square(middle, self.icon_size), ink);
            x += self.icon_size + Self::GAP;
        }
        let at = pos2(x, y);
        let (left, room) = (Align2::LEFT_CENTER, words + 1.0);
        let said = line(painter, at, left, self.label, &self.font, ink, room);
        if self.open == Some(true) {
            let under = y + (self.font.size * 0.86).round();
            super::paint::across(painter, said.x_range(), under, 2.0, ink);
        }
        if self.opens {
            chevron(ui, pos2(said.right() + 11.0, y), self.enabled);
        }
    }
}

/// The small arrow after a word that opens something.
pub fn chevron(ui: &Ui, center: egui::Pos2, enabled: bool) {
    let ink = if enabled {
        theme::QUIET
    } else {
        theme::ENGRAVED
    };
    let at = pos2(center.x, center.y + 1.0);
    Icon::ChevronDown.paint(ui.painter(), square(at, 21.0), ink);
}

/// A button that shows only an icon. `name` is what screen readers say, and what [`in_words`] shows.
pub fn icon_button(icon: Icon, name: &str) -> Button<'_> {
    let mut button = Button::new(name).icon(icon);
    button.icon_only = true;
    button.icon_size = 24.0;
    button
}

/// What a sign means, while a mouse rests on it or the keys have led to it. Nothing may depend on it: a finger sees it
/// only by staying where it is.
pub fn in_words(sign: &Response, words: &str) {
    let open = sign.has_focus() || Tooltip::should_show_tooltip(sign, false);
    let mut tip = Tooltip::for_widget(sign);
    tip.popup = tip.popup.align(RectAlign::BOTTOM).open(open);
    tip.show(|ui| ui.label(words));
}

/// True once when a button has been held for a moment. Works with finger and mouse. While the finger
/// is still down egui may report a click on release, so ignore clicks once this has fired.
pub fn long_pressed(ui: &Ui, response: &Response) -> bool {
    const HOLD: f64 = 0.45;
    let id = response.id.with("long press");
    if !response.is_pointer_button_down_on() {
        ui.ctx().data_mut(|d| d.remove::<bool>(id));
        return false;
    }
    if ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        return false;
    }
    let (now, since) = ui.input(|i| (i.time, i.pointer.press_start_time()));
    let held = now - since.unwrap_or(now);
    if held >= HOLD {
        ui.ctx().data_mut(|d| d.insert_temp(id, true));
        return true;
    }
    ui.ctx()
        .request_repaint_after_secs((HOLD - held) as f32 + 0.005);
    false
}

/// A labelled on/off switch as wide as the layout allows. Returns the new value when tapped.
pub fn switch(ui: &mut Ui, label: &str, detail: &str, on: bool) -> Option<bool> {
    switch_if(ui, true, label, detail, on)
}

/// A [`switch`] that may be out of use; let `detail` say why.
pub fn switch_if(ui: &mut Ui, enabled: bool, label: &str, detail: &str, on: bool) -> Option<bool> {
    let place = Statement::new(ui, label, detail, ui.available_width());
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(place.size(), sense);
    response.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, on, label));
    place.paint(ui, rect, &response, enabled, on);
    response.clicked().then_some(!on)
}

/// A line with a lamp in the margin before it and an explanation below: a switch, or one of a few ways to do
/// something. The lamp hangs left of `rect`, so there has to be a margin of 24 pixels.
pub struct Statement<'a> {
    label: &'a str,
    about: Option<std::sync::Arc<egui::Galley>>,
    width: f32,
}

impl<'a> Statement<'a> {
    /// From the edges of what can be touched to the words, up and down.
    const AIR: f32 = 10.0;
    /// Of the first line.
    const FIRST: f32 = 26.0;

    pub fn new(ui: &Ui, label: &'a str, about: &str, width: f32) -> Self {
        let font = theme::text(size::SMALL + 1.0);
        let lay = || ui.painter().layout(about.into(), font, theme::QUIET, width);
        let about = (!about.is_empty()).then(lay);
        Self {
            label,
            about,
            width,
        }
    }

    fn words(&self) -> f32 {
        Self::FIRST + self.about.as_ref().map_or(0.0, |g| g.size().y)
    }

    pub fn size(&self) -> Vec2 {
        vec2(
            self.width,
            (self.words() + 2.0 * Self::AIR).max(size::TOUCH),
        )
    }

    pub fn paint(self, ui: &Ui, rect: Rect, response: &Response, enabled: bool, on: bool) {
        let painter = ui.painter();
        let around = rect.expand2(vec2(24.0, 0.0));
        touched(ui, around, response);
        if response.has_focus() {
            super::focus_ring(ui, around);
        }
        let ink = match (enabled, on) {
            (false, _) => theme::ENGRAVED,
            (true, true) => theme::IVORY,
            (true, false) => theme::CHOICE,
        };
        let top = rect.center().y - self.words() / 2.0;
        let first = pos2(rect.left(), top + Self::FIRST / 2.0);
        lamp(painter, first - vec2(13.0, 0.0), on && enabled, 1.0);
        let font = theme::label(size::LABEL);
        let room = rect.width();
        line(
            painter,
            first,
            Align2::LEFT_CENTER,
            self.label,
            &font,
            ink,
            room,
        );
        if let Some(about) = self.about {
            let ink = if enabled {
                theme::QUIET
            } else {
                theme::ENGRAVED
            };
            let at = pos2(rect.left(), top + Self::FIRST);
            painter.galley_with_override_text_color(at, about, ink);
        }
    }
}

/// A single line of text to type. Selects everything when it gets the focus.
pub fn text_field(ui: &mut Ui, rect: Rect, id: Id, text: &mut String, font: FontId) -> Response {
    field(ui, rect, ui.memory(|m| m.has_focus(id)));
    let edit = egui::TextEdit::singleline(text)
        .id(id)
        .font(font)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .align(egui::Align2::LEFT_CENTER)
        .text_color(theme::IVORY);
    let response = ui.place(rect.shrink2(vec2(14.0, 4.0)), edit);
    if response.gained_focus() {
        let end = text.chars().count();
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
            use egui::text::{CCursor, CCursorRange};
            let all = CCursorRange::two(CCursor::new(0), CCursor::new(end));
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), id);
        }
    }
    response
}

/// The body of a text field, for those that are laid out in another way.
pub fn field(ui: &Ui, rect: Rect, focused: bool) {
    if focused {
        bring_into_sight(ui, rect);
    }
    let painter = ui.painter();
    painter.rect_filled(rect, size::FIELD, theme::BODY);
    let line = if focused {
        stroke(painter, 2.0, theme::IVORY)
    } else {
        stroke(painter, 1.0, theme::ENGRAVED)
    };
    painter.rect_stroke(rect, size::FIELD, line, StrokeKind::Inside);
}
