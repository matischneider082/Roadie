//! Messages that appear, can be read, and go away by themselves.

use crate::{
    theme::{self, size},
    ui::widgets::paint::floating,
};
use eframe::egui::{
    accesskit::Role, emath::GuiRounding as _, vec2, Align2, Area, Context, Id, Order, Rect, Sense,
    Ui, WidgetInfo,
};
use std::collections::VecDeque;

#[derive(Default)]
pub struct Notices {
    /// What is still to be said, and since when.
    waiting: VecDeque<(String, f64)>,
    shown: Option<Shown>,
}

struct Shown {
    text: String,
    since: f64,
}

impl Shown {
    /// Long enough to read it twice.
    fn seconds(&self) -> f64 {
        3.0 + self.text.chars().count() as f64 * 0.055
    }
}

/// It comes and goes gently.
const COMES: f64 = 0.12;
const FADE: f64 = 0.25;
/// When more are waiting, each still gets this long.
const HURRIED: f64 = 1.8;
/// What could not be shown for so long is old news.
const STALE: f64 = 8.0;

impl Notices {
    pub fn push(&mut self, text: String, now: f64) {
        if self.shown.as_ref().is_some_and(|s| s.text == text) {
            // Said again: start over instead of repeating it.
            self.shown = None;
        }
        self.waiting.push_back((text, now));
    }

    /// Whether there is anything to say.
    pub fn is_empty(&self) -> bool {
        self.shown.is_none() && self.waiting.is_empty()
    }

    /// The text to show now and how visible it is.
    fn current(&mut self, ctx: &Context) -> Option<(String, f32)> {
        let now = ctx.input(|i| i.time);
        self.waiting.retain(|(_, since)| now - since < STALE);
        if let Some(shown) = &self.shown {
            let mut left = shown.since + shown.seconds() - now;
            if !self.waiting.is_empty() {
                left = left.min(shown.since + HURRIED - now);
            }
            if left <= 0.0 {
                self.shown = None;
            }
        }
        if self.shown.is_none() {
            let (text, _) = self.waiting.pop_front()?;
            self.shown = Some(Shown { text, since: now });
        }
        let shown = self.shown.as_ref()?;
        let left = shown.since + shown.seconds() - now;
        let next = if self.waiting.is_empty() {
            (left - FADE).max(0.0)
        } else {
            0.1
        };
        ctx.request_repaint_after_secs(next as f32);
        if !theme::motion() {
            return Some((shown.text.clone(), 1.0));
        }
        let share = ((now - shown.since) / COMES).min(left / FADE);
        if share < 1.0 {
            theme::keep_moving(ctx);
        }
        Some((shown.text.clone(), share.clamp(0.05, 1.0) as f32))
    }

    /// In the free part of the second line, where it covers nothing. A tap sends it away.
    pub fn in_line(&mut self, ui: &Ui, rect: Rect) {
        let Some((text, visible)) = self.current(ui.ctx()) else {
            return;
        };
        let place = paint(ui, rect, &text, visible, false);
        if read_and_tapped(ui, place, &text) {
            self.shown = None;
        }
    }

    /// In the middle of `area` and over everything that is there, for when the second line is not free: at the
    /// bottom of an open sheet, or above the neck while somebody is at the door. A tap sends it away.
    pub fn on_top(&mut self, ctx: &Context, area: Rect) {
        let Some((text, visible)) = self.current(ctx) else {
            return;
        };
        let screen = ctx.content_rect();
        Area::new(Id::unique("notice"))
            .order(Order::Tooltip)
            .fixed_pos(area.min)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen);
                let place = paint(ui, area, &text, visible, true);
                ui.expand_to_include_rect(place.round_ui());
                if read_and_tapped(ui, place, &text) {
                    self.shown = None;
                }
            });
    }
}

/// Say it aloud for those who listen to the screen. True when it was tapped.
fn read_and_tapped(ui: &Ui, place: Rect, text: &str) -> bool {
    let id = ui.unique_id().with("notice");
    let response = ui.interact(place, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Status, true, text));
    response.clicked()
}

/// In the middle of the line it is only words. `over` something else it needs a body, like a menu.
fn paint(ui: &Ui, rect: Rect, text: &str, visible: f32, over: bool) -> Rect {
    let air = if over { 22.0 } else { 8.0 };
    let mut painter = ui.painter().clone();
    painter.set_opacity(visible);
    let sizes = [18.0, 17.0, size::BODY];
    let lay = |size: f32| {
        let room = rect.width().min(760.0) - 2.0 * air;
        painter.layout(text.into(), theme::medium(size), theme::IVORY, room)
    };
    // Smaller letters are better than a second line.
    let one = sizes.into_iter().map(lay).find(|g| g.rows.len() == 1);
    let galley = one.unwrap_or_else(|| lay(size::BODY));
    let high = if over { 52.0 } else { rect.height() };
    let size = vec2(
        galley.size().x + 2.0 * air,
        high.max(galley.size().y + if over { 24.0 } else { 0.0 }),
    );
    let place = if over {
        // What is below may be the neck, so longer messages grow upwards.
        Align2::CENTER_BOTTOM.anchor_size(rect.center_bottom(), size)
    } else {
        Align2::CENTER_CENTER.anchor_size(rect.center(), size)
    };
    if over {
        floating(&painter, place);
    }
    let at = place.center() - galley.size() / 2.0;
    painter.galley(at, galley, theme::IVORY);
    place
}
