//! "Ana wants to join", above every view and beside every sheet, for as long as she waits. It makes no sound and
//! covers nothing.

use crate::{
    studio::jam::Jam,
    theme::{self, size},
    ui::widgets::{
        line, line_width,
        paint::{floating, initial},
        Button,
    },
};
use eframe::egui::{
    accesskit::Role, emath::GuiRounding as _, pos2, vec2, Align2, Order, Rect, Sense, Ui,
    WidgetInfo,
};

/// What the host said to the person who has waited longest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    LetIn(u64),
    NotNow(u64),
}

/// Remembers who stands in front.
#[derive(Default)]
pub struct Door {
    first: Option<u64>,
    since: f64,
}

impl Door {
    /// The next one comes to the front where the last one was. For this long the buttons do nothing, so that a
    /// finger that taps twice, or that was on its way to something else, lets nobody in.
    const LATCH: f64 = 0.6;

    /// In the middle of `rect`, which is the free part of the second line. Over a sheet it needs a body.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, jam: &Jam) -> Option<Answer> {
        let waiting = jam.waiting();
        let now = ui.input(|i| i.time);
        let Some(knock) = waiting.first() else {
            self.first = None;
            return None;
        };
        if self.first.replace(knock.id) != Some(knock.id) {
            self.since = now;
        }
        let left = self.since + Self::LATCH - now;
        if left > 0.0 {
            ui.ctx().request_repaint_after_secs(left as f32 + 0.01);
        }

        const RING: f32 = 17.0;
        const APART: f32 = 12.0;
        let over = ui.layer_id().order != Order::Background;
        let painter = ui.painter();
        let (first, second) = (theme::medium(size::LABEL), theme::text(size::SMALL));
        let full = jam.players().len() + 1 >= rh_jam::MAX_PLAYERS;
        let says = format!("Let {} in", knock.name);
        let yes = Button::new("Let in").says(&says).enabled(!full);
        let yes = if full { yes.second() } else { yes.answer() };
        let no = Button::new("Not now");
        let (a, b) = (yes.size(ui).x, no.size(ui).x);
        // The buttons and the air around the words come first. A letter in a ring is only there if there is room.
        let edge = if over { 16.0 } else { 0.0 };
        let taken = APART + a + b + 2.0 * edge;
        let ring = if rect.width() - taken >= 190.0 {
            2.0 * RING + APART
        } else {
            0.0
        };
        let taken = taken + ring;
        let room = rect.width() - taken;
        let width = |[above, below]: &[String; 2]| {
            line_width(painter, above, &first).max(line_width(painter, below, &second))
        };
        // The button is for the first one only, so the others are never named in one breath with them. A button
        // that does nothing always says why.
        let ask = if knock.controller {
            "wants to connect as a controller"
        } else {
            "wants to join"
        };
        let wants = format!("{} {ask}", knock.name);
        let below = match waiting.len() - 1 {
            _ if full => "All places are taken".into(),
            0 => ask.into(),
            1 => "1 more is waiting".into(),
            n => format!("{n} more are waiting"),
        };
        let short = [
            knock.name.clone(),
            if full { below.clone() } else { ask.into() },
        ];
        let long = match waiting.len() {
            1 if !full => short.clone(),
            _ => [wants, below],
        };
        let mut words = if width(&long) <= room { long } else { short };
        if full && line_width(painter, &words[1], &second) > room {
            words[1] = "No place left".into();
        }
        let told = width(&words).min(room);
        let size = vec2(taken + told, rect.height());
        let place = Align2::CENTER_CENTER.anchor_size(rect.center(), size);
        // Nothing under it takes a tap that was meant for it.
        let id = ui.unique_id().with("door");
        let says = format!("{}, {}", words[0], words[1]);
        let notice = ui.interact(place, id, Sense::click());
        notice.widget_info(|| WidgetInfo::labeled(Role::Status, true, &says));
        if over {
            floating(painter, place.expand2(vec2(0.0, 6.0)));
        }
        let (mut x, y) = (place.left() + edge, place.center().y);
        if ring > 0.0 {
            initial(painter, pos2(x + RING, y), RING, &knock.name, theme::QUIET);
            x += ring;
        }
        let from = Align2::LEFT_CENTER;
        for (dy, words, font, ink) in [
            (-10.0, &words[0], &first, theme::IVORY),
            (11.5, &words[1], &second, theme::QUIET),
        ] {
            line(painter, pos2(x, y + dy), from, words, font, ink, told + 1.0);
        }
        // Whoever has learned one place for "yes" must not hit "no" somewhere else: it is always on the right.
        let button = |left: f32, wide: f32| {
            let corner = pos2(left, y - size::TOUCH / 2.0);
            Rect::from_min_size(corner, vec2(wide, size::TOUCH))
        };
        let at = button(x + told + APART, b);
        let no = no.at(ui, at).clicked();
        let yes = yes.at(ui, button(at.right(), a)).clicked();
        // So that a layer of its own is as large as this.
        ui.expand_to_include_rect(place.round_ui());
        match (yes, no) {
            _ if left > 0.0 => None,
            (true, _) => Some(Answer::LetIn(knock.id)),
            (_, true) => Some(Answer::NotNow(knock.id)),
            _ => None,
        }
    }
}
