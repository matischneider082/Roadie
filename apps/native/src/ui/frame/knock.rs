//! "Claude wants to connect": an AI app has tried to reach the studio while that is switched off.

use crate::{
    theme::{self, size},
    ui::widgets::{line, line_width, Button},
};
use eframe::egui::{accesskit::Role, pos2, vec2, Align2, Rect, Sense, Ui, WidgetInfo};

/// Remembers who has knocked, for long enough to put the guitar aside and look.
#[derive(Default)]
pub struct Knock {
    name: Option<String>,
    /// When it is taken away.
    until: f64,
    /// The player has answered. AI apps go on trying, and that should not disturb again and again.
    quiet_until: f64,
}

impl Knock {
    const PATIENCE: f64 = 25.0;
    const QUIET: f64 = 600.0;

    /// `knocking` is the app at the door in this frame, if any.
    pub fn listen(&mut self, knocking: Option<&str>, allowed: bool, now: f64) {
        if let Some(name) = knocking.filter(|_| now >= self.quiet_until) {
            (self.name, self.until) = (Some(name.into()), now + Self::PATIENCE);
        }
        if allowed || now > self.until {
            self.name = None;
        }
    }

    pub fn is_there(&self) -> bool {
        self.name.is_some()
    }

    /// The player has looked at the page, or does not want to.
    pub fn answered(&mut self, now: f64) {
        if self.name.take().is_some() {
            self.quiet_until = now + Self::QUIET;
        }
    }

    /// In the free part of the second line. True when the player wants to see the page.
    pub fn show(&mut self, ui: &Ui, rect: Rect, now: f64) -> bool {
        let Some(name) = &self.name else {
            return false;
        };
        let left = (self.until - now).max(0.0) as f32;
        ui.ctx().request_repaint_after_secs(left + 0.05);
        let painter = ui.painter();
        let font = theme::medium(size::LABEL);
        let look = Button::new("Look").answer();
        let later = Button::new("Not now");
        let (a, b) = (look.size(ui).x, later.size(ui).x);
        const APART: f32 = 18.0;
        let room = rect.width() - APART - a - b;
        // Rather a short sentence than half of a long one.
        let long = format!("{name} wants to connect.");
        let words = if line_width(painter, &long, &font) <= room {
            long
        } else {
            format!("{name} wants in.")
        };
        let text = line_width(painter, &words, &font).min(room);
        let left = rect.center().x - (text + APART + b + a) / 2.0;
        let at = pos2(left, rect.center().y);
        line(
            painter,
            at,
            Align2::LEFT_CENTER,
            &words,
            &font,
            theme::IVORY,
            text + 1.0,
        );
        // Said aloud for those who listen to the screen.
        let said = Rect::from_min_max(pos2(left, rect.top()), pos2(left + text, rect.bottom()));
        let id = ui.unique_id().with("knock");
        let notice = ui.interact(said, id, Sense::hover());
        notice.widget_info(|| WidgetInfo::labeled(Role::Status, true, &words));
        let corner = pos2(left + text + APART, rect.top());
        let at = Rect::from_min_size(corner, vec2(b, size::TOUCH));
        let not_now = later.at(ui, at).clicked();
        let at = Rect::from_min_size(at.right_top(), vec2(a, size::TOUCH));
        let wants = look.at(ui, at).clicked();
        if wants || not_now {
            self.answered(now);
        }
        wants
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_knock_stays_for_a_while_and_does_not_nag() {
        let mut knock = Knock::default();
        knock.listen(Some("Claude"), false, 0.0);
        knock.listen(None, false, 10.0);
        assert!(knock.is_there(), "the app has given up, the player has not");
        knock.listen(None, false, 40.0);
        assert!(!knock.is_there());

        knock.listen(Some("Claude"), false, 50.0);
        assert!(knock.is_there());
        knock.answered(51.0);
        knock.listen(Some("Claude"), false, 90.0);
        assert!(!knock.is_there(), "the player has just said not now");
        knock.listen(Some("Claude"), false, 700.0);
        assert!(knock.is_there(), "much later it is news again");
        knock.listen(Some("Claude"), true, 701.0);
        assert!(!knock.is_there(), "it may come in now");
    }
}
