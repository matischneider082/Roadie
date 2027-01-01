//! The guitar sheet: is it connected, how it is read, playing without touching the screen, and the
//! sound device.

mod drawings;
pub(super) mod learn;
mod live;
mod playing;
mod setup;
mod sound;
#[cfg(test)]
mod tests;

use super::{
    frame::Pretend,
    widgets::{among, form, paint, places, Sheet},
};
use crate::studio::{GuitarLink, Studio};
use eframe::egui::{style::ScrollAnimation, vec2, Align, Context, Id, Rect, Ui};
use rh_model::{Action, GuitarMode, InputConfig, ModeSetting};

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
    (Tab::Guitar, "Connection"),
    (Tab::Playing, "Tuning and feel"),
    (Tab::HandsFree, "Hands-free"),
    (Tab::Sound, "Sound output"),
];

/// Everything but the page that is open is forgotten when the sheet closes.
#[derive(Default)]
pub struct GuitarSheet {
    pub tab: Tab,
    /// The list of inputs is open.
    choosing_port: bool,
    /// The player wants the tuner instead of the sheet.
    to_tuner: bool,
    live: live::Row,
    playing: playing::Page,
    learning: learn::Page,
    /// Another page was opened in the last frame.
    turned: bool,
    /// What the keys have reached, and for how many frames.
    reached: Option<(Id, u32)>,
}

/// Begin with this part when the sheet is shown next, for whatever leads here for one thing only.
pub fn begin_at(ctx: &Context, tab: Tab) {
    ctx.data_mut(|data| data.insert_temp(Id::unique("guitar sheet begins at"), tab));
}

impl GuitarSheet {
    /// Show the sheet. Returns true when it should close.
    pub fn show(&mut self, ctx: &Context, studio: &mut Studio, pretend: &Pretend) -> bool {
        let wanted = Id::unique("guitar sheet begins at");
        if let Some(tab) = ctx.data_mut(|data| data.remove_temp(wanted)) {
            self.turned |= self.tab != tab;
            self.tab = tab;
        }
        let close = Sheet::new("Guitar and sound").width(WIDTH).show(ctx, |ui| {
            let (page, away) = self.tabs(ui);
            ui.add_space(14.0);
            let kind = Kind::of(&pretend.link(studio), studio);
            let ((), reached) = among(ui, |ui| {
                ui.scope(|ui| {
                    ui.set_clip_rect(page);
                    match self.tab {
                        Tab::Guitar => self.setup(ui, studio, pretend, kind),
                        Tab::Playing => self.to_tuner |= self.playing.show(ui, studio, kind),
                        Tab::HandsFree => self.learning.show(ui, studio, kind),
                        Tab::Sound => sound::show(ui, studio, pretend),
                    }
                });
            });
            paint::fade_ends(ui.painter(), page, [away, 0.0]);
            self.follow(ui, page, reached);
        });
        let to_tuner = std::mem::take(&mut self.to_tuner);
        if to_tuner {
            studio.open_tuner();
        }
        let close = close || to_tuner;
        if close {
            *self = Self {
                tab: self.tab,
                ..Self::default()
            };
            if studio.view().learning.is_some() {
                studio.dispatch(Action::Learn { command: None });
            }
        }
        close
    }

    /// The names of the pages. They stay below the title while a page scrolls away under them. Returns the part of the
    /// window where a page can be seen, and how much of it is hidden above.
    fn tabs(&mut self, ui: &mut Ui) -> (Rect, f32) {
        let row = form::row(ui, 52.0);
        let seen = ui.clip_rect();
        let away = (seen.top() + ABOVE - row.top()).max(0.0);
        let stays = row.translate(vec2(0.0, away));
        let labels = TABS.map(|(_, label)| label);
        let on = TABS.iter().position(|(t, _)| *t == self.tab).unwrap_or(0);
        let picked = places(ui, stays, "tabs", &labels, on);
        if let Some(i) = picked {
            self.tab = TABS[i].0;
        }
        // A page begins at its beginning. With the keys, what they have reached is scrolled to in the first frame.
        if std::mem::replace(&mut self.turned, picked.is_some()) || picked.is_some() {
            let top = row.translate(vec2(0.0, -ABOVE));
            ui.scroll_to_rect_animation(top, Some(Align::TOP), ScrollAnimation::none());
            ui.ctx().request_repaint();
        }
        (seen.with_min_y(stays.bottom()), away)
    }

    /// The sheet brings into sight what the keys reach, but knows nothing of the tabs, which may cover it.
    fn follow(&mut self, ui: &Ui, page: Rect, reached: Option<(Id, Rect)>) {
        let before = self.reached.take();
        let Some((id, rect)) = reached else {
            return;
        };
        let frames = match before {
            Some((last, frames)) if last == id => frames.saturating_add(1),
            _ => 0,
        };
        self.reached = Some((id, frames));
        if frames == 0 {
            ui.ctx().request_repaint();
        } else if frames == 1 {
            let covered = page.top() - ui.clip_rect().top() + 16.0;
            ui.scroll_to_rect(rect.with_min_y(rect.top() - covered), None);
        }
    }
}

/// Between the title of the sheet and its tabs.
const ABOVE: f32 = 8.0;

/// What is plugged in, as far as its name or its notes tell. Nothing tells an MPE keyboard from an MPE guitar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Guitar,
    Keyboard,
    Unknown,
}

impl Kind {
    /// `None` while nothing is connected.
    fn of(link: &GuitarLink, studio: &Studio) -> Option<Self> {
        let GuitarLink::Connected { name, is_jamstik } = link else {
            return None;
        };
        let config = studio.view().input;
        // What the player has set counts at once. What Roadie finds out by itself takes a few notes.
        let heard = match config.mode {
            ModeSetting::Auto => {
                let status = studio.status();
                status.mode_known.then_some(status.mode)
            }
            ModeSetting::Single => Some(GuitarMode::Single),
            ModeSetting::Multi => Some(GuitarMode::Multi),
            ModeSetting::Mpe => Some(GuitarMode::Mpe),
        };
        let named = *is_jamstik || name.to_lowercase().contains("guitar");
        let guitar = named || heard == Some(GuitarMode::Multi) || config.fret_remote;
        Some(match heard {
            _ if guitar => Self::Guitar,
            Some(GuitarMode::Single) => Self::Keyboard,
            _ => Self::Unknown,
        })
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
