//! Messages that appear, can be read, and go away by themselves. What went wrong does not: whoever plays looks at the
//! hands, so that stays within reach until it is tapped away.

use super::{aloud, laid, whole};
use crate::{
    theme::{self, size},
    ui::widgets::{
        chevron, focus_ring, line,
        paint::{floating, touched},
        square, Icon,
    },
};
use eframe::egui::{
    accesskit::Role, emath::GuiRounding as _, pos2, vec2, Align2, Area, Context, Id, Order,
    Painter, Rect, Response, Sense, Ui, WidgetInfo,
};
use std::collections::VecDeque;

#[derive(Default)]
pub struct Notices {
    /// What is still to be said, or comes back when nothing new is left.
    waiting: VecDeque<Said>,
    shown: Option<Shown>,
    /// The pointer or the focus is on it: somebody is reading.
    held: bool,
    /// While a sheet is open, the words stand beside it and never on it.
    pub(super) beside_a_sheet: bool,
    /// Above the neck there is something at the left, and nothing at the right while a message is there.
    pub(super) in_play: bool,
    /// The pass in which it was drawn last, because it has one place only.
    drawn: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    News,
    /// What Undo or Redo has done. Only the last one counts.
    Step,
    /// What went wrong, or where something was kept.
    Trouble,
}

/// Something to say.
struct Said {
    text: String,
    kind: Kind,
    since: f64,
    /// For so many seconds all of it has to be there.
    left: f64,
    /// Nobody can have read it yet.
    new: bool,
}

struct Shown {
    said: Said,
    from: f64,
    /// It was there for long enough, and only waits to be tapped away.
    read: bool,
}

/// It comes and goes gently.
const COMES: f64 = 0.12;
const FADE: f64 = 0.25;
/// It stays for so long after the pointer has left.
const LINGER: f64 = 1.0;
/// What could not be shown for so long is old news.
const STALE: f64 = 20.0;

/// Between the edge and the words, for bare words and for those with a body.
const AIR: f32 = 8.0;
const BODY_AIR: f32 = 22.0;
/// The room for the sign at the end of what does not go away by itself.
const SIGN: f32 = 26.0;

/// The studio hands over bare sentences, so the ones that matter later are known by their words.
fn is_trouble(text: &str) -> bool {
    const SIGNS: [&str; 9] = [
        "ould not ",
        "cannot ",
        "Not everything ",
        "Nothing was ",
        "hit a problem",
        "was interrupted",
        "is not a Roadie song",
        "newer version",
        " here: ",
    ];
    SIGNS.iter().any(|sign| text.contains(sign))
}

/// How long it takes to look up and to read it in peace, as in the browser.
fn in_peace(text: &str) -> f64 {
    3.5 + text.chars().count() as f64 * 0.06
}

/// How long it takes when something new is waiting.
fn in_a_hurry(text: &str) -> f64 {
    in_peace(text) - 1.5
}

impl Said {
    fn new(text: String, kind: Kind, now: f64) -> Self {
        Self {
            left: in_peace(&text),
            text,
            kind,
            since: now,
            new: true,
        }
    }

    fn at(self, now: f64) -> Shown {
        Shown {
            said: self,
            from: now,
            read: false,
        }
    }
}

impl Shown {
    fn until(&self) -> f64 {
        self.from + self.said.left
    }

    fn stays(&self) -> bool {
        self.said.kind == Kind::Trouble
    }
}

impl Notices {
    pub fn push(&mut self, text: String, now: f64) {
        // Said again: start over instead of repeating it.
        self.waiting.retain(|said| said.text != text);
        self.shown.take_if(|shown| shown.said.text == text);
        let kind = if is_trouble(&text) {
            Kind::Trouble
        } else {
            Kind::News
        };
        self.waiting.push_back(Said::new(text, kind, now));
    }

    /// What Undo or Redo has just done, in place of what it said the last time and before everything else.
    pub(super) fn step(&mut self, text: String, now: f64) {
        self.waiting.retain(|said| said.kind != Kind::Step);
        if let Some(shown) = self.shown.take() {
            let unread = now - shown.from < in_a_hurry(&shown.said.text);
            match shown.said.kind {
                Kind::Trouble => self.keep(shown, now),
                Kind::News if unread => self.waiting.push_front(shown.said),
                _ => {}
            }
        }
        self.shown = Some(Said::new(text, Kind::Step, now).at(now));
    }

    /// Whether there is nothing that somebody has to read now.
    pub fn is_empty(&self) -> bool {
        let shown = self.shown.as_ref();
        !self.has_news() && shown.is_none_or(|shown| shown.stays() && shown.read)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.waiting.len() + usize::from(self.shown.is_some())
    }

    fn has_news(&self) -> bool {
        self.waiting.iter().any(|said| said.new)
    }

    /// It makes room for something else and comes back after that.
    fn keep(&mut self, Shown { mut said, from, .. }: Shown, now: f64) {
        said.left = (said.left - (now - from)).max(0.0);
        said.new = false;
        self.waiting.push_back(said);
    }

    /// When what is there makes room for something new, or goes away. `None` for what stays.
    fn ends(&self, shown: &Shown) -> Option<f64> {
        let hurried = shown.from + in_a_hurry(&shown.said.text);
        match (self.has_news(), shown.stays()) {
            (true, _) => Some(shown.until().min(hurried)),
            (false, false) => Some(shown.until()),
            (false, true) => None,
        }
    }

    /// Whose turn it is. False when there is nothing to say.
    fn turn(&mut self, now: f64) -> bool {
        let trouble = |said: &Said| said.kind == Kind::Trouble;
        self.waiting
            .retain(|said| trouble(said) || now - said.since < STALE);
        let held = std::mem::take(&mut self.held) && !self.has_news();
        if let Some(shown) = &mut self.shown {
            if held {
                shown.said.left = shown.said.left.max(now + LINGER - shown.from);
            }
            shown.read = now >= shown.until();
        }
        let over = self.shown.as_ref().and_then(|shown| self.ends(shown));
        if over.is_some_and(|at| now >= at) {
            let shown = self.shown.take();
            if let Some(shown) = shown.filter(Shown::stays) {
                self.keep(shown, now);
            }
        }
        if self.shown.is_none() {
            let new = self.waiting.iter().position(|said| said.new);
            let next = self.waiting.remove(new.unwrap_or(0));
            self.shown = next.map(|said| Shown {
                read: said.left <= 0.0,
                ..said.at(now)
            });
        }
        self.shown.is_some()
    }

    /// How visible it is when it came and goes at these times.
    fn visible(ctx: &Context, now: f64, came: f64, goes: Option<f64>) -> f32 {
        let left = goes.map_or(f64::INFINITY, |at| at - now);
        if left.is_finite() {
            ctx.request_repaint_after_secs((left - FADE).max(0.0) as f32);
        }
        if !theme::motion() {
            return 1.0;
        }
        let share = ((now - came) / COMES).min(left / FADE);
        if share < 1.0 {
            theme::keep_moving(ctx);
        }
        share.clamp(0.05, 1.0) as f32
    }

    /// In the free part of the second line, where it covers nothing. A tap sends it away. False when it is too long to
    /// stand there and still has to be read; it needs another place then. Once it was read, its first words are enough,
    /// and a tap shows all of it again.
    pub(super) fn in_line(&mut self, ui: &Ui, rect: Rect) -> bool {
        let now = ui.input(|i| i.time);
        if !self.turn(now) {
            return true;
        }
        let Some(shown) = &self.shown else {
            return true;
        };
        let words = &shown.said.text;
        let sign = if shown.stays() { SIGN } else { 0.0 };
        let room = rect.width() - 2.0 * AIR - sign;
        // Smaller letters are better than a second line, and there is no room for a third.
        let ways = [(18.0, 1), (17.0, 1), (size::BODY, 1), (size::BODY, 2)];
        let ways = ways.map(|(size, rows)| (theme::medium(size), rows));
        let text = whole(ui, words, theme::IVORY, room, &ways);
        if text.is_none() && !(shown.stays() && shown.read) {
            return false;
        }
        let (came, goes) = match text {
            Some(_) => (shown.from, self.ends(shown)),
            None => (shown.until(), self.ends(shown)),
        };
        let mut painter = ui.painter().clone();
        painter.set_opacity(Self::visible(ui.ctx(), now, came, goes));
        let font = theme::medium(size::BODY);
        let wide = match &text {
            Some(text) => text.size().x,
            None => {
                laid(ui, words, font.clone(), theme::IVORY, room, 1)
                    .size()
                    .x
            }
        };
        let size = vec2(wide + sign + 2.0 * AIR, rect.height());
        let place = Align2::CENTER_CENTER.anchor_size(rect.center(), size);
        let response = sensed(ui, place, shown, text.is_none());
        let from = pos2(place.left() + AIR, place.center().y);
        let end = pos2(place.right() - AIR - 7.0, place.center().y);
        let folded = text.is_none();
        if let Some(text) = text {
            let corner = from - vec2(0.0, text.size().y / 2.0);
            painter.galley(corner, text, theme::IVORY);
            if shown.stays() {
                cross(&painter, end);
            }
        } else {
            let left = Align2::LEFT_CENTER;
            line(&painter, from, left, words, &font, theme::IVORY, wide + 1.0);
            chevron(ui, end, true);
        }
        self.after(ui.ctx(), &response, folded);
        true
    }

    /// In the middle of `area` and over what is there, for when the second line is not free or too short. A tap sends
    /// it away.
    pub fn on_top(&mut self, ctx: &Context, area: Rect) {
        /// In Play the words at the left of that row reach so far into `area`, and the row goes on beyond its right end.
        const LEFT: f32 = 100.0;
        const RIGHT: f32 = 220.0;
        if self.beside_a_sheet {
            return;
        }
        let middle = area.center().x;
        let area = if self.in_play {
            let free = area.left() + LEFT..=area.right() + RIGHT;
            Rect::from_x_y_ranges(free, area.y_range())
        } else {
            area
        };
        self.over(ctx, area, middle, true);
    }

    /// Over what is dimmed beside an open sheet, from the top of `area` down. A tap sends it away.
    pub(super) fn beside(&mut self, ctx: &Context, area: Rect) {
        self.over(ctx, area, area.center().x, false);
    }

    /// As near to `middle` as `area` allows. What is below the view may be the neck, so longer messages grow `up` there.
    fn over(&mut self, ctx: &Context, area: Rect, middle: f32, up: bool) {
        let now = ctx.input(|i| i.time);
        if self.drawn == Some(ctx.cumulative_pass_nr()) || !self.turn(now) {
            return;
        }
        let Some(shown) = &self.shown else { return };
        if up && shown.stays() && shown.read {
            // As soon as the second line is free, it is there.
            return;
        }
        let goes = self.ends(shown);
        let goes = goes.or(up.then(|| shown.until()));
        let visible = Self::visible(ctx, now, shown.from, goes);
        let screen = ctx.content_rect();
        let layer = Area::new(Id::unique("notice")).order(Order::Tooltip);
        let layer = layer.fixed_pos(area.min).constrain(false).fade_in(false);
        let layer = layer.show(ctx, |ui| {
            ui.set_clip_rect(screen);
            let sign = if shown.stays() { SIGN } else { 0.0 };
            let room = area.width().min(760.0) - 2.0 * BODY_AIR - sign;
            let words = &shown.said.text;
            let ways = [18.0, 17.0, size::BODY].map(|size| (theme::medium(size), 1));
            let text = whole(ui, words, theme::IVORY, room, &ways);
            let text = text.unwrap_or_else(|| {
                let font = theme::medium(size::BODY);
                laid(ui, words, font, theme::IVORY, room, usize::MAX)
            });
            // On the view two rows are no higher than one: right above them stand the names of the sliders.
            let air = if up { 14.0 } else { 24.0 };
            let size = vec2(
                text.size().x + sign + 2.0 * BODY_AIR,
                (text.size().y + air).max(52.0),
            );
            let left = (middle - size.x / 2.0).min(area.right() - size.x);
            let top = if up {
                area.bottom() - size.y
            } else {
                area.top()
            };
            let place = Rect::from_min_size(pos2(left.max(area.left()), top), size);
            ui.expand_to_include_rect(place.round_ui());
            let mut painter = ui.painter().clone();
            painter.set_opacity(visible);
            floating(&painter, place);
            let response = sensed(ui, place, shown, false);
            let at = pos2(
                place.left() + BODY_AIR,
                place.center().y - text.size().y / 2.0,
            );
            painter.galley(at, text, theme::IVORY);
            if shown.stays() {
                cross(
                    &painter,
                    pos2(place.right() - BODY_AIR - 7.0, place.center().y),
                );
            }
            response
        });
        self.after(ctx, &layer.inner, false);
    }

    /// What a finger, the pointer or the keys have done to it.
    fn after(&mut self, ctx: &Context, response: &Response, folded: bool) {
        let now = ctx.input(|i| i.time);
        self.drawn = Some(ctx.cumulative_pass_nr());
        self.held = response.hovered() || response.has_focus();
        if !response.clicked() {
            return;
        }
        match &mut self.shown {
            Some(shown) if folded => {
                (shown.from, shown.read) = (now, false);
                shown.said.left = in_peace(&shown.said.text);
            }
            shown => *shown = None,
        }
        ctx.request_repaint();
    }
}

/// Say it aloud for those who listen to the screen, and take the tap.
fn sensed(ui: &Ui, place: Rect, shown: &Shown, folded: bool) -> Response {
    let id = ui.unique_id().with("notice");
    let response = ui.interact(place, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Status, true, &shown.said.text));
    if shown.said.new && !shown.read {
        // Only once, however often it comes back.
        aloud(ui, &response, shown.stays());
    }
    if shown.stays() && !folded {
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_description("Press to close");
        });
    }
    touched(ui, place, &response);
    if response.has_focus() {
        focus_ring(ui, place);
    }
    response
}

/// It goes away when it is tapped, and only then.
fn cross(painter: &Painter, center: eframe::egui::Pos2) {
    Icon::Close.paint(painter, square(center, 16.0), theme::QUIET);
}
