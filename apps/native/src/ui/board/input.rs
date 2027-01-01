//! The audio input behind a sound that is made of the player's real guitar: whether the app listens to it, which
//! one it is, and what to do when nothing comes through. It opens at the first unit of the board.

use crate::{
    studio::{
        guitar::{GuitarInput, InputState},
        Studio,
    },
    theme::size,
    ui::{
        ai::parts::{entry, hint, title, trouble, End},
        frame::loudness,
        widgets::{popover, switch, Button, POPOVER_MARGIN},
    },
};
use eframe::egui::{vec2, Context, Rect, ScrollArea, Ui, UiBuilder};

const WIDTH: f32 = 440.0;
/// The first guess at the height of what is in the panel. After one frame it is known.
const GUESS: f32 = 320.0;

/// The panel while it is open.
#[derive(Clone, Copy, Debug)]
pub struct Panel {
    high: f32,
}

impl Panel {
    /// Open it, and look which inputs there are. That opens none of them.
    pub fn open(studio: &mut Studio) -> Self {
        studio.look_for_guitar_inputs();
        Self { high: GUESS }
    }

    /// Show it below the head of the unit. True when it should close.
    pub fn show(&mut self, ctx: &Context, head: Rect, studio: &mut Studio) -> bool {
        let room = ctx.content_rect().bottom() - head.bottom() - 16.0;
        let high = (self.high + 2.0 * POPOVER_MARGIN.y).min(room);
        let (used, close) = popover(ctx, "audio input", head, vec2(WIDTH, high), |ui| {
            // The scroll bar stands beside the words, in the margin.
            let words = ui.max_rect();
            let part = words.with_max_x(words.right() + POPOVER_MARGIN.x / 2.0);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(part));
            let area = ScrollArea::vertical().auto_shrink(false);
            area.show(&mut ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_max_width(words.width());
                content(ui, studio);
                ui.min_rect().height()
            })
            .inner
        });
        if self.high != used {
            self.high = used;
            ctx.request_repaint();
        }
        close
    }
}

fn content(ui: &mut Ui, studio: &mut Studio) {
    let input = studio.guitar_input().clone();
    let words = input.sentence().unwrap_or_default();
    if let Some(on) = switch(ui, "Listen to your guitar", &words, input.on) {
        studio.switch_guitar_input(on);
    }
    if let InputState::Failed {
        needs_permission, ..
    } = input.state
    {
        ui.add_space(6.0);
        if needs_permission {
            if Button::new("Open the settings").answer().show(ui).clicked() {
                studio.open_microphone_settings();
            }
        } else if Button::new("Try again").answer().show(ui).clicked() {
            studio.retry_guitar_input();
        }
    }
    if let Some(warning) = input.warning {
        ui.add_space(12.0);
        trouble(ui, warning);
    }
    if studio.jam().is_live() {
        ui.add_space(12.0);
        hint(
            ui,
            "Guests do not hear your real guitar. Only notes are sent.",
        );
    }
    if let Some(advice) = input.advice {
        ui.add_space(14.0);
        hint(ui, advice);
        ui.add_space(6.0);
        if Button::new("Turn on Fast response").under(ui).clicked() {
            studio.set_fast_response(true);
        }
    }
    ui.add_space(18.0);
    title(ui, "Audio input");
    inputs(ui, studio, &input);
}

fn inputs(ui: &mut Ui, studio: &mut Studio, input: &GuitarInput) {
    let usual = input.devices.iter().find(|d| d.is_default);
    let usual = usual.map_or("None is there at the moment", |d| d.name.as_str());
    let end = |on: bool| if on { End::Chosen } else { End::Nothing };
    let automatic = entry(ui, "usual", "Automatic", usual, end(input.chosen.is_none()));
    if automatic.clicked() {
        studio.choose_guitar_input(None);
    }
    for device in &input.devices {
        let on = input.chosen.as_ref() == Some(&device.id);
        if entry(ui, &device.id, &device.name, "", end(on)).clicked() {
            studio.choose_guitar_input(Some(device.id.clone()));
        }
    }
    let there = |id: &String| input.devices.iter().any(|d| d.id == *id);
    if input.chosen.as_ref().is_some_and(|id| !there(id)) {
        ui.add_space(size::GAP);
        hint(ui, "The one you chose is not connected.");
    }
}

/// What the footswitch of the unit has room for: how things are, and what to do about it or what a tap is good for.
pub fn in_short(input: &GuitarInput) -> (String, &'static str) {
    match &input.state {
        InputState::Listening {
            silent: Some(_), ..
        } => ("Nothing arrives".into(), "Check the cable"),
        InputState::Listening { .. } if input.too_loud => ("Too loud".into(), "Turn the gain down"),
        InputState::Listening { name, .. } => (name.clone(), ""),
        InputState::Opening => ("Opening the input".into(), ""),
        InputState::Failed { .. } => ("No input".into(), "Tap to see why"),
        InputState::Off | InputState::NotNeeded => ("Input is off".into(), "Tap to set it up"),
    }
}

/// What is wrong with it and what to do about that, in one line for somebody who stands away from the screen.
pub fn trouble_in(input: &GuitarInput, on_the_board: bool) -> Option<String> {
    match &input.state {
        InputState::Listening {
            silent: Some(_), ..
        } => Some("Nothing arrives. Check the cable and the volume of your guitar.".into()),
        InputState::Listening { .. } if input.too_loud => {
            Some("Too loud. Turn the gain on your audio interface down.".into())
        }
        InputState::Failed { .. } => why_silent(input, on_the_board),
        _ => None,
    }
}

/// For the line under the name of the sound, while it makes none. The switch is on the board.
pub fn why_silent(input: &GuitarInput, on_the_board: bool) -> Option<String> {
    match &input.state {
        InputState::Off if on_the_board => {
            Some("This is your own guitar. Switch its input on below.".into())
        }
        InputState::Off => {
            Some("This is your own guitar. Switch its input on in the Pedalboard.".into())
        }
        // The whole reason is too long for one line. It is in the panel.
        InputState::Failed { .. } if on_the_board => {
            Some("Its audio input does not work. Tap it below to see why.".into())
        }
        InputState::Failed { .. } => {
            Some("Its audio input does not work. The Pedalboard says why.".into())
        }
        _ => None,
    }
}

/// How far the meter goes, 0 to 1. It counts in decibels like every other one.
pub fn share(input: &GuitarInput) -> f32 {
    loudness(input.level)
}

/// A name of at most so many letters. Two inputs of one box often differ at the end alone, so that stays as well.
pub fn shortened(name: &str, most: usize) -> String {
    let letters: Vec<char> = name.trim().chars().collect();
    if letters.len() <= most {
        return letters.into_iter().collect();
    }
    let end = most / 3;
    let (start, end) = (most.saturating_sub(end + 1), letters.len() - end);
    let part = |letters: &[char]| letters.iter().collect::<String>();
    let (start, end) = (part(&letters[..start]), part(&letters[end..]));
    format!("{}…{}", start.trim_end(), end.trim_start())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::guitar::STATES;

    #[test]
    fn a_long_name_keeps_both_of_its_ends() {
        assert_eq!(
            shortened(" Line (audio interface) ", 36),
            "Line (audio interface)"
        );
        let long = "Input 2 of the audio interface on the desk (left and right)";
        let short = shortened(long, 24);
        assert!((22..=24).contains(&short.chars().count()), "{short}");
        assert!(
            short.starts_with("Input 2 of") && short.ends_with("right)"),
            "{short}"
        );
        assert_eq!(
            shortened("Größenwahn", 7).chars().count(),
            7,
            "counted in letters"
        );
    }

    #[test]
    fn every_state_has_words_and_a_meter() {
        for state in STATES {
            let input = GuitarInput::pretend(state).unwrap();
            let (first, second) = in_short(&input);
            assert!(!first.is_empty(), "{state}");
            let listening = matches!(input.state, InputState::Listening { .. });
            // Whoever hears nothing is told where to look, in one line.
            let silent = why_silent(&input, false).is_some();
            assert_eq!(silent, !listening && state != "opening", "{state}");
            assert_eq!(silent, second.starts_with("Tap"), "{state}");
            let trouble = trouble_in(&input, false);
            assert_eq!(
                trouble.is_some(),
                ["silent", "too-loud", "blocked", "gone"].contains(&state),
                "{state}"
            );
            if let Some(whole) = trouble.filter(|_| listening) {
                assert!(whole.starts_with(&first) && !second.is_empty(), "{state}");
            }
            if state == "listening" {
                let share = share(&input);
                assert!((0.4..0.9).contains(&share), "ordinary playing: {share}");
            }
        }
    }
}
