//! The guitar sheet: is it connected, how it is read, playing without touching the screen, and the
//! sound device.

mod drawings;
pub(super) mod learn;
mod playing;
mod setup;
mod sound;

use super::{
    frame::Pretend,
    widgets::{form, places, Sheet},
};
use crate::studio::Studio;
use eframe::egui::{Context, Ui};
use rh_model::{Action, InputConfig};

/// The parts of the sheet; one shows at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Guitar,
    Playing,
    HandsFree,
    Sound,
}

/// Of the sheet.
pub const WIDTH: f32 = 780.0;

const TABS: [(Tab, &str); 4] = [
    (Tab::Guitar, "Guitar"),
    (Tab::Playing, "Tuning and feel"),
    (Tab::HandsFree, "Hands-free"),
    (Tab::Sound, "Sound output"),
];

#[derive(Default)]
pub struct GuitarSheet {
    pub tab: Tab,
    /// The list of inputs is open.
    choosing_port: bool,
    /// The player wants the tuner instead of the sheet.
    to_tuner: bool,
}

impl GuitarSheet {
    /// Show the sheet. Returns true when it should close.
    pub fn show(&mut self, ctx: &Context, studio: &mut Studio, pretend: &Pretend) -> bool {
        let close = Sheet::new("Guitar and sound").width(WIDTH).show(ctx, |ui| {
            let row = form::row(ui, 52.0);
            let labels = TABS.map(|(_, label)| label);
            let on = TABS.iter().position(|(t, _)| *t == self.tab).unwrap_or(0);
            if let Some(i) = places(ui, row, "tabs", &labels, on) {
                self.tab = TABS[i].0;
            }
            ui.add_space(14.0);
            match self.tab {
                Tab::Guitar => self.setup(ui, studio, pretend),
                Tab::Playing => self.to_tuner |= playing::show(ui, studio),
                Tab::HandsFree => learn::show(ui, studio),
                Tab::Sound => sound::show(ui, studio, pretend),
            }
        });
        let to_tuner = std::mem::take(&mut self.to_tuner);
        if to_tuner {
            studio.open_tuner();
        }
        let close = close || to_tuner;
        if close {
            self.choosing_port = false;
            if studio.view().learning.is_some() {
                studio.dispatch(Action::Learn { command: None });
            }
        }
        close
    }
}

fn set(studio: &mut Studio, change: impl FnOnce(&mut InputConfig)) {
    let mut config = studio.view().input;
    change(&mut config);
    studio.dispatch(Action::SetInput { config });
}

/// A row of choices under a heading, with a line about the current one.
fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    options: &[(T, &str, &str)],
    current: T,
) -> Option<T> {
    let row = form::row(ui, 52.0);
    let labels: Vec<&str> = options.iter().map(|o| o.1).collect();
    let on = options.iter().position(|o| o.0 == current);
    let picked = places(ui, row, name, &labels, on.unwrap_or(usize::MAX));
    if let Some(about) = on.map(|i| options[i].2).filter(|t| !t.is_empty()) {
        form::note(ui, about);
    }
    picked.map(|i| options[i].0)
}
