//! "Ana wants to join", above every view and beside every sheet, for as long as she waits. It makes no sound and
//! covers nothing.

use crate::{
    studio::jam::{Jam, Knock},
    theme::{self, size},
    ui::{
        frame::aloud,
        widgets::{
            line, line_width,
            paint::{floating, initial},
            Button,
        },
    },
};
use eframe::egui::{
    accesskit::Role,
    emath::GuiRounding as _,
    pos2,
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2, Align2, Galley, Order, Rect, Sense, Ui, WidgetInfo,
};
use std::sync::Arc;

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

/// What is said about the one in front: who it is, and what they want or why they cannot come in.
type Words = [String; 2];

/// Of the name. A smaller one is better than half of it.
const SIZES: [f32; 3] = [size::LABEL, size::BODY, size::SMALL];
/// Between the words and the answers.
const APART: f32 = 12.0;

fn is_full(jam: &Jam) -> bool {
    jam.players().len() + 1 >= rh_jam::MAX_PLAYERS
}

/// All that can be said, from the whole of it to the least somebody has to know before they answer.
fn ways_to_say(jam: &Jam, knock: &Knock) -> Vec<Words> {
    let name = || knock.name.clone();
    let ask = if knock.controller {
        "wants to connect as a controller"
    } else {
        "wants to join"
    };
    // The button is for the first one only, so the others are never named in one breath with them.
    let whole = |below: String| [format!("{} {ask}", knock.name), below];
    if is_full(jam) {
        // A button that does nothing always says why.
        let why = "All places are taken";
        let least = [name(), "No place left".into()];
        return vec![whole(why.into()), [name(), why.into()], least];
    }
    let mut ways = match jam.waiting().len() - 1 {
        0 => vec![],
        1 => vec![whole("1 more is waiting".into())],
        n => vec![whole(format!("{n} more are waiting"))],
    };
    ways.push([name(), ask.into()]);
    if knock.controller {
        ways.push([name(), "wants to control your rig".into()]);
    }
    ways
}

fn width(ui: &Ui, [above, below]: &Words, size: f32) -> f32 {
    let wide = |words: &str, font| line_width(ui.painter(), words, &font);
    wide(above, theme::medium(size)).max(wide(below, theme::text(size::SMALL)))
}

fn answers<'a>(says: &'a str, full: bool) -> [Button<'a>; 2] {
    let yes = Button::new("Let in").says(says).enabled(!full);
    let yes = if full { yes.second() } else { yes.answer() };
    [Button::new("Not now"), yes]
}

impl Door {
    /// The next one comes to the front where the last one was. For this long the buttons do nothing, so that a
    /// finger that taps twice, or that was on its way to something else, lets nobody in.
    pub const LATCH: f64 = 0.6;

    /// How wide the free part of a line has to be so that whoever is in front can be read, with the answers beside
    /// them: the least of it, or all that there is to say. Nothing when nobody waits.
    pub fn needs(ui: &Ui, jam: &Jam, all: bool) -> f32 {
        let Some(knock) = jam.waiting().first() else {
            return 0.0;
        };
        let ways = ways_to_say(jam, knock);
        let (words, size) = if all {
            (ways.first(), size::LABEL)
        } else {
            (ways.last(), size::SMALL)
        };
        let words = words.map_or(0.0, |words| width(ui, words, size));
        let buttons = answers("", is_full(jam)).map(|button| button.size(ui).x);
        words + APART + buttons[0] + buttons[1]
    }

    /// In the middle of `rect`, which is the free part of the second line. `brief` says only the least. Over a sheet
    /// it needs a body.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, jam: &Jam, brief: bool) -> Option<Answer> {
        let now = ui.input(|i| i.time);
        let Some(knock) = jam.waiting().first() else {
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
        let over = ui.layer_id().order != Order::Background;
        let edge = if over { 16.0 } else { 0.0 };
        let says = format!("Let {} in", knock.name);
        let [no, yes] = answers(&says, is_full(jam));
        let (a, b) = (yes.size(ui).x, no.size(ui).x);
        // The buttons and the air around the words come first.
        let room = rect.width() - APART - a - b - 2.0 * edge;
        let mut ways = ways_to_say(jam, knock);
        let least = ways.len() - 1;
        let whole = |words: &Words, size: f32| width(ui, words, size) <= room;
        let from = if brief { least } else { 0 };
        let found = (from..=least).find(|i| whole(&ways[*i], size::LABEL));
        let words = ways.swap_remove(found.unwrap_or(least));
        let size = SIZES.into_iter().find(|size| whole(&words, *size));
        let sentence = size.is_none().then(|| {
            let rows = if over { 3 } else { 2 };
            sentence(ui, &words, room, rows)
        });
        let told = match &sentence {
            Some(text) => text.size().x,
            None => width(ui, &words, size.unwrap_or(size::SMALL)),
        };
        // A letter in a ring is only there if there is room.
        let ring = if room - told >= 2.0 * RING + APART {
            2.0 * RING + APART
        } else {
            0.0
        };
        let wide = ring + told + APART + a + b + 2.0 * edge;
        let place = Align2::CENTER_CENTER.anchor_size(rect.center(), vec2(wide, rect.height()));
        // Nothing under it takes a tap that was meant for it.
        let id = ui.unique_id().with("door");
        let says = format!("{}, {}", words[0], words[1]);
        let notice = ui.interact(place, id, Sense::click());
        notice.widget_info(|| WidgetInfo::labeled(Role::Status, true, &says));
        aloud(ui, &notice, false);
        let painter = ui.painter();
        if over {
            floating(painter, place.expand2(vec2(0.0, 6.0)));
        }
        let (mut x, y) = (place.left() + edge, place.center().y);
        if ring > 0.0 {
            initial(painter, pos2(x + RING, y), RING, &knock.name, theme::QUIET);
            x += ring;
        }
        if let Some(text) = sentence {
            let corner = pos2(x, y - text.size().y / 2.0);
            painter.galley(corner, text, theme::IVORY);
        } else {
            let name = theme::medium(size.unwrap_or(size::SMALL));
            for (dy, words, font, ink) in [
                (-10.0, &words[0], name, theme::IVORY),
                (11.5, &words[1], theme::text(size::SMALL), theme::QUIET),
            ] {
                let (at, from) = (pos2(x, y + dy), Align2::LEFT_CENTER);
                line(painter, at, from, words, &font, ink, told + 1.0);
            }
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

/// The longest there can be in the narrowest place: one sentence on as many lines as there is height for. The name
/// begins it, so it is whole even where the rest is not.
fn sentence(ui: &Ui, [above, below]: &Words, room: f32, rows: usize) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    for (words, font, ink) in [
        (above, theme::medium(size::SMALL), theme::IVORY),
        (&format!(" {below}"), theme::text(size::SMALL), theme::QUIET),
    ] {
        job.append(words, 0.0, TextFormat::simple(font, ink));
    }
    job.wrap = TextWrapping {
        max_width: room.max(0.0),
        max_rows: rows,
        ..TextWrapping::default()
    };
    ui.painter().layout_job(job)
}
