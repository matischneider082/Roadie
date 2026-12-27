//! The sound of a lesson: one tap opens every sound, the next one takes it.

use super::super::{armed_track, sounds::CATEGORIES};
use crate::{
    studio::Studio,
    ui::widgets::{choices, Button, Choice, Item},
};
use eframe::egui::{Rect, Ui};
use rh_model::Action;

pub(super) const MENU: &str = "Sound";

/// The current sound of the armed track, and behind it the player's own and every factory sound.
/// Stops a running example when another sound is picked, and says so with `true`.
pub(super) fn picker(
    ui: &Ui,
    area: Rect,
    studio: &mut Studio,
    menu: &mut Option<&'static str>,
) -> bool {
    let Some(track) = armed_track(studio) else {
        if *menu == Some(MENU) {
            *menu = None;
        }
        return false;
    };
    let (id, current) = (track.id, &track.patch.id);
    let says = format!("Choose sound, now {}", track.patch.name);
    let button = Button::new(&track.patch.name)
        .opens()
        .says(&says)
        .tag("lesson sound");
    if button.at(ui, area).clicked() {
        *menu = Some(MENU);
    }
    if *menu != Some(MENU) {
        return false;
    }

    let mine = &studio.view().my_sounds;
    let factory = &studio.catalog().patches;
    let own = mine.iter().map(|p| ("My sounds", p));
    let made = CATEGORIES.iter().flat_map(|&(category, name)| {
        let of = factory.iter().filter(move |p| p.category == category);
        of.map(move |p| (name, p))
    });
    let (ids, items): (Vec<&str>, Vec<Item>) = own
        .chain(made)
        .map(|(group, p)| {
            let item = Item::new(&p.name).group(group).checked(&p.id == current);
            (p.id.as_str(), item)
        })
        .unzip();
    let preset = match choices(ui.ctx(), ("learn", MENU), area, &items) {
        Choice::Open => return false,
        Choice::Closed => None,
        Choice::Picked(i) => ids.get(i).map(|&id| id.to_owned()),
    };
    *menu = None;
    let Some(preset) = preset.filter(|preset| preset != current) else {
        return false;
    };
    studio.stop_demo();
    studio.dispatch(Action::SetPreset { track: id, preset });
    true
}
