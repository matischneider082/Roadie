//! What the tuner listens to and tunes to, in one small panel.

use super::{
    words::{self, TUNINGS},
    Ears,
};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::widgets::{
        chevron, focus_ring, form, icon_button, line, line_width, paint::Lines, places, popover,
        switch, touched, Icon, POPOVER_MARGIN,
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Context, Rect, Response, Sense, Ui, WidgetInfo,
};
use rh_model::Action;
use rh_tuner::{Choice, Source, REFERENCE_RANGE};

/// Of the name of the tuning, and what can be touched on both sides of the words.
const FIRST: f32 = 20.0;
const AIR: f32 = 14.0;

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
        Ears::Guitar | Ears::NoGuitar | Ears::Busy(_) => "Guitar",
        _ => "Microphone",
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

/// Returns true when the panel should close.
pub fn show(ctx: &Context, anchor: Rect, studio: &mut Studio) -> bool {
    let source = studio.tuner_source();
    let inputs = source == Source::Microphone && !studio.microphones().is_empty();
    let rows = if inputs { 4.0 } else { 3.0 };
    let size = vec2(
        480.0,
        2.0 * POPOVER_MARGIN.y + rows * (ROW + size::GAP) + 2.0 * SWITCH + 2.0 * size::GAP,
    );
    let (_, close) = popover(ctx, "tuner settings", anchor, size, |ui| {
        let cell = labelled(ui, "Listen to");
        let on = usize::from(source == Source::Microphone);
        if let Some(i) = places(ui, cell, "source", &["Guitar", "Microphone"], on) {
            studio.set_tuner_source([Source::Guitar, Source::Microphone][i]);
        }
        if inputs {
            let cell = labelled(ui, "Input");
            microphones(ui, cell, studio);
        }
        let cell = labelled(ui, "Tuning");
        tunings(ui, cell, studio);
        let cell = labelled(ui, "Pitch of A");
        let hz = studio.tuner_reference();
        let words = format!("{hz:.0} Hz");
        let (low, high) = REFERENCE_RANGE.into_inner();
        let step = form::stepper(ui, cell, "Pitch of A", &words, hz > low, hz < high);
        if step != 0 {
            studio.set_tuner_reference(hz.round() + step as f32);
        }
        ui.add_space(4.0);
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
    });
    close
}

const ROW: f32 = 50.0;
const SWITCH: f32 = 76.0;

/// A row with a word on the left. Returns the space for the control.
fn labelled(ui: &mut Ui, word: &str) -> Rect {
    let row = form::row(ui, ROW);
    line(
        ui.painter(),
        row.left_center(),
        Align2::LEFT_CENTER,
        word,
        &theme::medium(size::LABEL),
        theme::IVORY,
        110.0,
    );
    Rect::from_min_max(pos2(row.left() + 118.0, row.top()), row.max)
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
        if icon_button(icon, &says).at(ui, at).clicked() {
            step = by;
        }
    }
    line(
        ui.painter(),
        rect.center(),
        Align2::CENTER_CENTER,
        current,
        &theme::label(20.0),
        theme::IVORY,
        right.left() - left.right() - 16.0,
    );
    step
}

fn tunings(ui: &Ui, rect: Rect, studio: &mut Studio) {
    let mut config = studio.view().input;
    let step = walk(ui, rect, "Tuning", words::tuning(config.tuning));
    if step == 0 {
        return;
    }
    let count = TUNINGS.len() as i32;
    let now = TUNINGS.iter().position(|(keys, _)| *keys == config.tuning);
    // From a tuning of one's own, the first step leads to the standard one.
    let next = now.map_or(0, |i| (i as i32 + step).rem_euclid(count));
    config.tuning = TUNINGS[next as usize].0;
    studio.dispatch(Action::SetInput { config });
}

/// Every input after the other, with the one Windows would choose first.
fn microphones(ui: &Ui, rect: Rect, studio: &mut Studio) {
    let inputs = studio.microphones();
    let chosen = studio.chosen_microphone();
    let at = chosen.and_then(|id| inputs.iter().position(|i| i.id == id));
    let name = match at {
        Some(i) => inputs[i].name.clone(),
        None if cfg!(windows) => "As in Windows".into(),
        None => "The system's usual one".into(),
    };
    let step = walk(ui, rect, "Input", &name);
    if step == 0 {
        return;
    }
    let count = inputs.len() as i32 + 1;
    let next = (at.map_or(0, |i| i as i32 + 1) + step).rem_euclid(count);
    let id = (next > 0).then(|| inputs[next as usize - 1].id.clone());
    studio.choose_microphone(id);
}
