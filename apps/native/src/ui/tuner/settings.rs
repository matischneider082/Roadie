//! What the tuner listens to and tunes to, in one small panel.

use super::{
    words::{self, OWN_TUNING, TUNINGS},
    Ears,
};
use crate::{
    host::ear,
    studio::Studio,
    theme::{self, size},
    ui::{
        ai::parts::{aloud, link_at},
        board::input::shortened,
        widgets::{
            chevron, choices, focus_ring, form, icon_button, line, line_width, paint::Lines,
            places, popover, switch, touched, Button, Icon, Item, POPOVER_MARGIN,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Context, Id, OpenUrl, Rect, Response, Sense, Ui,
    WidgetInfo,
};
use rh_model::{Action, STRINGS};
use rh_tuner::{Choice, Source, TunerConfig, REFERENCE_RANGE};

/// Of the name of the tuning, and what can be touched on both sides of the words.
const FIRST: f32 = 20.0;
const AIR: f32 = 14.0;
/// The page of the player's guide.
const GUIDE: &str = "https://getroadie.cloud/guide/tune/";

/// The button that opens the panel says what matters most: the tuning, and what is listened to. Its words begin at the
/// left end of `rect`.
pub fn button(
    ui: &Ui,
    rect: Rect,
    studio: &Studio,
    ears: &Ears,
    choice: Choice,
    level: f32,
) -> Response {
    let name = match choice {
        Choice::Chromatic => "Any note",
        _ => words::tuning(studio.view().input.tuning),
    };
    let from = match ears {
        Ears::Guitar | Ears::NoGuitar | Ears::Busy(_) => "Guitar".into(),
        Ears::Unsure(name) | Ears::Stringless(name) | Ears::Microphone(name) => shortened(name, 36),
        Ears::Opening | Ears::Trouble { .. } => match input(studio) {
            Input::Known(name) => shortened(&name, 36),
            _ => "Microphone or cable".into(),
        },
    };
    let sweet = if studio.tuner_is_sweetened() && choice != Choice::Chromatic {
        ", sweetened"
    } else {
        ""
    };
    let below = format!("{from}, A = {:.0} Hz{sweet}", studio.tuner_reference());
    let painter = ui.painter();
    let (first, second) = (theme::medium(FIRST), theme::text(size::SMALL));
    // The chevron stands right behind the name, and what can be touched is as wide as the words.
    let most = rect.width() - 160.0;
    let named = line_width(painter, name, &first).min(most - 24.0);
    let told = line_width(painter, &below, &second).min(most);
    let left = rect.left();
    let rect = rect
        .with_min_x(left - AIR)
        .with_max_x(left + (named + 24.0).max(told) + AIR);
    let response = ui.interact(rect, ui.unique_id().with("tuner settings"), Sense::click());
    response.widget_info(|| {
        let says = format!("Tuner settings: {name}, {below}");
        WidgetInfo::labeled(Role::Button, true, says)
    });
    touched(ui, rect, &response);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    if let Ears::Microphone(_) = ears {
        // Whether anything arrives. For a guitar that measures its own strings, their buttons show it.
        let mut meter = Lines::new(painter);
        let y = rect.bottom() + 1.0;
        meter.across(left..=left + told, y, 2.0, theme::HAIR);
        let heard = left + told * level.clamp(0.0, 1.0);
        meter.across(left..=heard, y, 2.0, theme::QUIET);
        meter.paint(painter);
    }
    let y = rect.center().y;
    chevron(ui, pos2(left + named + 14.0, y - 10.0), true);
    for (dy, words, font, ink) in [
        (-10.0, name, &first, theme::IVORY),
        (12.0, below.as_str(), &second, theme::QUIET),
    ] {
        let at = pos2(left, y + dy);
        line(painter, at, Align2::LEFT_CENTER, words, font, ink, most);
    }
    response
}

const WIDTH: f32 = 560.0;
/// Of a row, and of the words at its left.
const ROW: f32 = size::TOUCH;
const NAMES: f32 = 196.0;

/// The panel while it is open.
#[derive(Clone, Copy, Debug)]
pub struct Panel {
    /// Of what is in it. A guess in the first frame.
    high: f32,
    /// The list of the audio inputs is open.
    inputs: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            high: 360.0,
            inputs: false,
        }
    }
}

impl Panel {
    /// Returns true when it should close.
    pub fn show(&mut self, ctx: &Context, anchor: Rect, studio: &mut Studio) -> bool {
        let size = vec2(WIDTH, self.high + 2.0 * POPOVER_MARGIN.y);
        let (used, close) = popover(ctx, "tuner settings", anchor, size, |ui| {
            ui.spacing_mut().item_spacing.y = size::GAP;
            self.content(ui, studio);
            ui.min_rect().height()
        });
        if self.high != used {
            self.high = used;
            ctx.request_repaint();
        }
        close
    }

    fn content(&mut self, ui: &mut Ui, studio: &mut Studio) {
        let source = studio.tuner_source();
        let cell = labelled(ui, "Listen to", "");
        let on = usize::from(source == Source::Microphone);
        let ways = ["MIDI guitar", "Microphone or cable"];
        if let Some(i) = places(ui, cell, "source", &ways, on) {
            studio.set_tuner_source([Source::Guitar, Source::Microphone][i]);
        }
        if source == Source::Microphone && !studio.microphones().is_empty() {
            let cell = labelled(ui, "Input", "");
            self.inputs(ui, cell, studio);
        } else {
            self.inputs = false;
        }
        let cell = labelled(ui, "Tuning", "Also for the neck and lessons");
        tunings(ui, cell, studio);
        pitch(ui, studio);
        let sweetened = studio.tuner_is_sweetened();
        let detail = "Some strings a touch low, so that open chords sound smoother.";
        if let Some(on) = switch(ui, "Sweetened", detail, sweetened) {
            studio.set_tuner_sweetened(on);
        }
        let any = studio.tuner_choice() == Choice::Chromatic;
        let detail = "Shows the nearest note instead of a string, for other instruments.";
        if let Some(on) = switch(ui, "Any note", detail, any) {
            let choice = if on { Choice::Chromatic } else { Choice::Auto };
            studio.set_tuner_choice(choice);
        }
        let row = form::row(ui, ROW);
        let link = "Guide";
        let wide = line_width(ui.painter(), link, &theme::label(size::LABEL));
        let start = pos2(row.right() - wide, row.center().y);
        if link_at(ui, start, link, "How to tune, in the guide").1 {
            ui.ctx().open_url(OpenUrl::new_tab(GUIDE));
        }
        let words = "100 cents are one fret. Within 2 cents a string is in tune.";
        let (left, font) = (Align2::LEFT_CENTER, theme::text(size::SMALL));
        let room = row.width() - wide - 24.0;
        let at = row.left_center();
        let said = line(ui.painter(), at, left, words, &font, theme::QUIET, room);
        aloud(ui, said, "cents", Role::Label, words);
    }

    /// Every input at once, as on the pedalboard.
    fn inputs(&mut self, ui: &Ui, cell: Rect, studio: &mut Studio) {
        let now = match input(studio) {
            Input::Usual => "Automatic".into(),
            Input::Known(name) => shortened(&name, 34),
            Input::Gone => "Not connected".into(),
        };
        let says = format!("Input: {now}");
        let button = Button::new(&now)
            .known_as("Input")
            .says(&says)
            .left()
            .opens();
        // Its word begins where the others do.
        let wide = button.size(ui).x.min(cell.width() + 2.0 * Button::AIR);
        let corner = cell.min - vec2(Button::AIR, 0.0);
        let button = button.at(ui, Rect::from_min_size(corner, vec2(wide, cell.height())));
        if button.clicked() {
            self.inputs = true;
        }
        if !self.inputs {
            return;
        }
        let inputs = studio.microphones();
        let items = listed(inputs, studio.chosen_microphone());
        match choices(ui.ctx(), "tuner input", button.rect, &items) {
            crate::ui::widgets::Choice::Open => {}
            crate::ui::widgets::Choice::Closed => self.inputs = false,
            crate::ui::widgets::Choice::Picked(i) => {
                self.inputs = false;
                // The first row is whatever the system takes.
                let id = i.checked_sub(1).map(|i| inputs[i].id.clone());
                studio.choose_microphone(id);
            }
        }
    }
}

/// Whatever the system takes, then every input there is. The lamp stands before the chosen one.
fn listed<'a>(inputs: &'a [ear::Input], chosen: Option<&str>) -> Vec<Item<'a>> {
    let usual = inputs.iter().find(|i| i.is_default);
    let usual = usual.map_or("None is there at the moment", |i| i.name.as_str());
    let first = Item::new("Automatic").detail(usual);
    let others = inputs.iter().map(|input| {
        let on = chosen == Some(input.id.as_str());
        Item::new(&input.name).checked(on)
    });
    std::iter::once(first.checked(chosen.is_none()))
        .chain(others)
        .collect()
}

/// The audio input that is chosen for the tuner.
enum Input {
    /// What the system would take.
    Usual,
    Known(String),
    /// It is not among those that are there.
    Gone,
}

fn input(studio: &Studio) -> Input {
    let Some(id) = studio.chosen_microphone() else {
        return Input::Usual;
    };
    // The tuner knows them once it has listened, the pedalboard once it has looked.
    let known = studio.microphones().iter();
    let found = known
        .chain(&studio.guitar_input().devices)
        .find(|i| i.id == id);
    found.map_or(Input::Gone, |i| Input::Known(i.name.clone()))
}

/// A row with a word on the left, and if need be a quiet line under it. Returns the space for the control.
fn labelled(ui: &mut Ui, word: &str, about: &str) -> Rect {
    let row = form::row(ui, ROW);
    name(ui, row, word, about, theme::QUIET);
    row.with_min_x(row.left() + NAMES)
}

fn name(ui: &Ui, row: Rect, word: &str, about: &str, ink: eframe::egui::Color32) {
    let (painter, left) = (ui.painter(), Align2::LEFT_CENTER);
    let up = if about.is_empty() { 0.0 } else { 10.0 };
    let (at, font) = (row.left_center(), theme::medium(size::LABEL));
    let room = NAMES - 8.0;
    line(
        painter,
        at - vec2(0.0, up),
        left,
        word,
        &font,
        theme::IVORY,
        room,
    );
    let small = theme::text(size::SMALL);
    let below = at + vec2(0.0, 12.0);
    line(painter, below, left, about, &small, ink, room);
}

/// The one before, the current one, the next one. Returns the step: -1, 0 or 1.
fn walk(ui: &Ui, rect: Rect, name: &str, current: &str) -> i32 {
    let side = vec2(rect.height(), rect.height());
    let left = Rect::from_min_size(rect.min, side);
    let right = Rect::from_min_size(pos2(rect.right() - side.x, rect.top()), side);
    let mut step = 0;
    for (at, icon, says, by) in [
        (left, Icon::ChevronLeft, "previous", -1),
        (right, Icon::ChevronRight, "next", 1),
    ] {
        let says = format!("{name}, {says}");
        let button = icon_button(icon, &says).at(ui, at);
        let now = format!("Now {current}");
        ui.ctx()
            .accesskit_node_builder(button.id, |node| node.set_description(now));
        if button.clicked() {
            step = by;
        }
    }
    let said = line(
        ui.painter(),
        rect.center(),
        Align2::CENTER_CENTER,
        current,
        &theme::label(20.0),
        theme::IVORY,
        right.left() - left.right() - 16.0,
    );
    let words = format!("{name}: {current}");
    aloud(ui, said, name, Role::Status, &words);
    step
}

/// The tuning that the player has made string by string, as long as the app runs.
pub fn own_tuning(ctx: &Context, now: [u8; STRINGS]) -> Option<[u8; STRINGS]> {
    let id = Id::unique("own tuning");
    if words::tuning(now) != OWN_TUNING {
        return ctx.data(|d| d.get_temp(id));
    }
    ctx.data_mut(|d| d.insert_temp(id, now));
    Some(now)
}

fn tunings(ui: &Ui, rect: Rect, studio: &mut Studio) {
    let mut config = studio.view().input;
    let step = walk(ui, rect, "Tuning", words::tuning(config.tuning));
    if step == 0 {
        return;
    }
    let mut all: Vec<[u8; STRINGS]> = TUNINGS.iter().map(|(keys, _)| *keys).collect();
    all.extend(own_tuning(ui.ctx(), config.tuning));
    let now = all.iter().position(|keys| *keys == config.tuning);
    let next = now.map_or(0, |i| (i as i32 + step).rem_euclid(all.len() as i32));
    config.tuning = all[next as usize];
    studio.dispatch(Action::SetInput { config });
}

/// What the A is tuned to, with the way back to what most people use.
fn pitch(ui: &mut Ui, studio: &mut Studio) {
    let hz = studio.tuner_reference();
    let usual = TunerConfig::default().reference;
    let row = form::row(ui, ROW);
    if hz == usual {
        let most = format!("Most people use {usual:.0}");
        name(ui, row, "Pitch of A", &most, theme::QUIET);
    } else {
        let back = format!("Back to {usual:.0} Hz");
        let around = row
            .with_max_x(row.left() + NAMES - 2.0 * size::GAP)
            .with_min_x(row.left() - 12.0);
        let response = ui.interact(around, ui.unique_id().with("usual pitch"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &back));
        touched(ui, around, &response);
        if response.has_focus() {
            focus_ring(ui, around);
        }
        name(ui, row, "Pitch of A", &back, theme::IVORY);
        if response.clicked() {
            studio.set_tuner_reference(usual);
        }
    }
    let cell = row.with_min_x(row.left() + NAMES);
    let words = format!("{hz:.0} Hz");
    let (low, high) = REFERENCE_RANGE.into_inner();
    let step = form::stepper(ui, cell, "Pitch of A", &words, hz > low, hz < high);
    if step != 0 {
        studio.set_tuner_reference(hz.round() + step as f32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_input_is_listed_at_once() {
        let input = |id: &str, name: &str, is_default| ear::Input {
            id: id.into(),
            name: name.into(),
            is_default,
        };
        let inputs = [
            input("mic", "Microphone (built in)", true),
            input("box", "Line (audio interface)", false),
        ];
        let rows = |inputs: &[ear::Input], chosen: Option<&str>| -> Vec<(String, String, bool)> {
            let rows = listed(inputs, chosen).into_iter();
            rows.map(|i| (i.label.into(), i.detail.into(), i.checked))
                .collect()
        };
        let row = |label: &str, detail: &str, on| (label.to_owned(), detail.to_owned(), on);
        let usual = "Microphone (built in)";
        // The system's own choice says which one that is.
        assert_eq!(
            rows(&inputs, None),
            [
                row("Automatic", usual, true),
                row("Microphone (built in)", "", false),
                row("Line (audio interface)", "", false),
            ]
        );
        assert_eq!(
            rows(&inputs, Some("box")),
            [
                row("Automatic", usual, false),
                row("Microphone (built in)", "", false),
                row("Line (audio interface)", "", true),
            ]
        );
        // One that was pulled out has no lamp, and nothing pretends to be it.
        assert!(rows(&inputs, Some("gone")).iter().all(|(.., on)| !on));
        let none = "None is there at the moment";
        assert_eq!(rows(&inputs[1..], None)[0], row("Automatic", none, true));
    }
}
