//! Names below each other, and what scrolls.

use super::{
    focus::following,
    icons::square,
    line, line_width,
    paint::{fade_ends, focus_ring, lamp, touched},
    Icon,
};
use crate::theme::{self, size};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Color32, FontId, Galley, Id, Rect, Response, ScrollArea,
    Sense, Ui, UiBuilder, WidgetInfo,
};
use std::sync::Arc;

/// From the left end of what can be touched to the first letter of a [`name_row`]. The lamp hangs in between.
pub const NAME_AIR: f32 = 22.0;

/// A name in a list. The current one is ivory and has the lamp before it, the others can be chosen. `rect` is what can
/// be touched; the letters begin [`NAME_AIR`] after its left edge. `size` is that of the letters.
pub fn name_row(ui: &Ui, rect: Rect, name: &str, size: f32, on: bool) -> Response {
    let id = ui.unique_id().with(("name", name));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
    if ui.is_rect_visible(rect) {
        paint_name(ui, rect, &response, name, size, on);
    }
    response
}

/// What a [`name_row`] looks like, for rows that have more to them. Returns where the name is.
pub fn paint_name(
    ui: &Ui,
    rect: Rect,
    response: &Response,
    name: &str,
    size: f32,
    on: bool,
) -> Rect {
    touched(ui, rect, response);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    let painter = ui.painter();
    let left = rect.left() + NAME_AIR;
    let y = rect.center().y;
    let room = rect.right() - left - 6.0;
    let ink = if on {
        lamp(painter, pos2(left - 15.0, y), true, 1.0);
        theme::IVORY
    } else {
        theme::CHOICE
    };
    let font = |size: f32| {
        if on {
            theme::medium(size)
        } else {
            theme::text(size)
        }
    };
    // Rather a little smaller than cut off.
    let fits = |s: &f32| line_width(painter, name, &font(*s)) <= room;
    let mut sizes = [size, size - 3.0, size - 5.0].into_iter();
    let font = font(sizes.find(fits).unwrap_or(size));
    line(
        painter,
        pos2(left, y),
        Align2::LEFT_CENTER,
        name,
        &font,
        ink,
        room,
    )
}

/// A part of the screen that scrolls when its content is higher. What leaves it fades into the ground, and a thin line
/// at the right says that there is more.
pub fn scrolling(
    ui: &mut Ui,
    rect: Rect,
    tag: impl std::hash::Hash + std::fmt::Debug,
    height: f32,
    add: impl FnOnce(&mut Ui, Rect),
) {
    let mut inner = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("scrolling"));
    inner.set_clip_rect(rect.intersect(ui.clip_rect()));
    let out = ScrollArea::vertical()
        .id_salt(tag)
        .auto_shrink(false)
        .show(&mut inner, |ui| {
            let (_, area) = ui.allocate_space(vec2(rect.width(), height));
            following(ui, |ui| add(ui, area));
        });
    let above = out.state.clamped_offset().y;
    let below = out.content_size.y - above - out.inner_rect.height();
    fade_ends(ui.painter(), rect, [above, below]);
}

/// A line of a list with something about it below: one of several choices, something that opens, or something to do.
/// The words begin at the left edge of the rectangle; what can be touched reaches a little further on both sides, and
/// the lamp of the chosen one hangs there. So a list needs a margin of 24 pixels.
///
/// ```ignore
/// if Entry::choice("Play", on).about("They hear and are heard").show(ui).clicked() { .. }
/// Entry::leads("Let an AI app do it").word("On").show(ui);
/// ```
#[must_use = "call show or at"]
pub struct Entry<'a> {
    name: &'a str,
    about: &'a str,
    icon: Option<Icon>,
    word: &'a str,
    word_ink: Color32,
    /// One of several, and whether it is the chosen one.
    choice: Option<bool>,
    leads: bool,
    enabled: bool,
    font: FontId,
    says: Option<&'a str>,
    tag: Id,
}

impl<'a> Entry<'a> {
    /// What can be touched reaches so far out of the rectangle on each side.
    const OUT: f32 = 14.0;
    /// With a lamp, on its left side.
    const LAMP: f32 = 26.0;
    /// Above and below the words.
    const AIR: f32 = 10.0;

    fn new(name: &'a str) -> Self {
        Self {
            name,
            about: "",
            icon: None,
            word: "",
            word_ink: theme::QUIET,
            choice: None,
            leads: false,
            enabled: true,
            font: theme::label(size::LABEL),
            says: None,
            tag: Id::NULL,
        }
    }
    /// Something to do.
    pub fn deed(name: &'a str) -> Self {
        Self::new(name)
    }
    /// One of several.
    pub fn choice(name: &'a str, on: bool) -> Self {
        Self {
            choice: Some(on),
            ..Self::new(name)
        }
    }
    /// It opens another page, which an arrow at its end says.
    pub fn leads(name: &'a str) -> Self {
        Self {
            leads: true,
            ..Self::new(name)
        }
    }
    pub fn about(mut self, about: &'a str) -> Self {
        self.about = about;
        self
    }
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// A word at its end.
    pub fn word(mut self, word: &'a str) -> Self {
        self.word = word;
        self
    }
    /// Of that word, when it matters more or less than usual.
    pub fn word_ink(mut self, ink: Color32) -> Self {
        self.word_ink = ink;
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// For names of sounds, songs and people, which are not in the font of controls.
    pub fn font(mut self, font: FontId) -> Self {
        self.font = font;
        self
    }
    /// What screen readers say instead of the name.
    pub fn says(mut self, words: &'a str) -> Self {
        self.says = Some(words);
        self
    }
    pub fn tag(mut self, tag: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.tag = Id::NULL.with(tag);
        self
    }

    fn lay(&self, ui: &Ui, width: f32) -> [Option<Arc<Galley>>; 2] {
        let word = match self.word {
            "" => 0.0,
            word => line_width(ui.painter(), word, &theme::label(size::DENSE)) + 14.0,
        };
        let icon = self.icon.map_or(0.0, |_| ICON);
        let room = width - word - icon - if self.leads { 26.0 } else { 0.0 };
        let lay = |text: &str, font: &FontId, ink| {
            let one = || ui.painter().layout(text.into(), font.clone(), ink, room);
            (!text.is_empty()).then(one)
        };
        let ink = match (self.enabled, self.choice) {
            (false, _) => theme::ENGRAVED,
            (true, Some(false)) => theme::CHOICE,
            _ => theme::IVORY,
        };
        let small = theme::text(size::SMALL);
        [
            lay(self.name, &self.font, ink),
            lay(self.about, &small, theme::QUIET),
        ]
    }

    /// Under what came before it, as wide as there is room and as high as its words.
    pub fn show(self, ui: &mut Ui) -> Response {
        let width = ui.available_width();
        let laid = self.lay(ui, width);
        let high: f32 = laid.iter().flatten().map(|g| g.size().y).sum();
        let high = (high + 2.0 * Self::AIR).max(size::TOUCH);
        let (_, rect) = ui.allocate_space(vec2(width, high));
        self.place(ui, rect, laid)
    }

    /// Exactly here. The words begin at the top, so that several side by side stand on one line.
    pub fn at(self, ui: &Ui, rect: Rect) -> Response {
        let laid = self.lay(ui, rect.width());
        let high: f32 = laid.iter().flatten().map(|g| g.size().y).sum();
        let high = (high + 2.0 * Self::AIR).clamp(size::TOUCH, rect.height().max(size::TOUCH));
        self.place(ui, rect.with_max_y(rect.top() + high), laid)
    }

    fn place(self, ui: &Ui, rect: Rect, laid: [Option<Arc<Galley>>; 2]) -> Response {
        let id = ui.unique_id().with(("entry", self.name, self.tag));
        let out = if self.choice.is_some() {
            Self::LAMP
        } else {
            Self::OUT
        };
        let around = rect
            .with_min_x(rect.left() - out)
            .with_max_x(rect.right() + Self::OUT);
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(around, id, sense);
        response.widget_info(|| {
            let says = self.says.unwrap_or(self.name);
            match self.choice {
                Some(on) => WidgetInfo::selected(Role::RadioButton, self.enabled, on, says),
                None => WidgetInfo::labeled(Role::Button, self.enabled, says),
            }
        });
        if !ui.is_rect_visible(around) {
            return response;
        }
        touched(ui, around, &response);
        if response.has_focus() {
            focus_ring(ui, around);
        }
        let painter = ui.painter();
        let high: f32 = laid.iter().flatten().map(|g| g.size().y).sum();
        let mut y = rect.center().y - high / 2.0;
        let first = laid[0].as_ref().map_or(0.0, |g| {
            let row = g.rows.first().map_or(20.0, |r| r.height());
            y + row / 2.0 - self.font.size * 0.05
        });
        if self.choice == Some(true) {
            lamp(painter, pos2(rect.left() - 13.0, first), true, 1.0);
        }
        let mut x = rect.left();
        if let Some(icon) = self.icon {
            let ink = if self.enabled {
                theme::QUIET
            } else {
                theme::ENGRAVED
            };
            icon.paint(painter, square(pos2(x + 11.0, rect.center().y), 22.0), ink);
            x += ICON;
        }
        for galley in laid.into_iter().flatten() {
            let high = galley.size().y;
            painter.galley(pos2(x, y), galley, theme::IVORY);
            y += high;
        }
        let mut end = pos2(rect.right(), rect.center().y);
        if self.leads {
            let at = pos2(end.x - 6.0, end.y);
            Icon::ChevronRight.paint(painter, square(at, 16.0), theme::QUIET);
            end.x -= 26.0;
        }
        let font = theme::label(size::DENSE);
        line(
            painter,
            end,
            Align2::RIGHT_CENTER,
            self.word,
            &font,
            self.word_ink,
            200.0,
        );
        response
    }
}

/// An icon before the name and the space after it.
const ICON: f32 = 36.0;
