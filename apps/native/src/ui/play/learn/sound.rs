//! The sound of a lesson: a few to compare it with, and the way to all of them.

use super::super::{armed_track, sounds::CATEGORIES, tiles::about};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::widgets::{choices, line_width, Button, Choice, Item},
};
use eframe::egui::{Rect, Ui};
use rh_model::{Action, Category, Patch};

pub(super) const MENU: &str = "Sound";

/// What somebody did with the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Did {
    Nothing,
    Changed,
    /// To look through all sounds.
    WantsAll,
}

/// The sound of the armed track, and behind it a few others. Another sound changes the song, and it says so.
pub(super) fn picker(
    ui: &Ui,
    row: Rect,
    studio: &mut Studio,
    menu: &mut Option<&'static str>,
) -> Did {
    let Some(track) = armed_track(studio) else {
        menu.take_if(|open| *open == MENU);
        return Did::Nothing;
    };
    let (id, current) = (track.id, &track.patch);
    let words = format!("Sound: {}", current.name);
    let says = format!("Choose sound, now {}", current.name);
    let changes = format!("This changes the sound of the track {}", track.name);
    let button = Button::new(&words)
        .opens()
        .known_as(MENU)
        .says(&says)
        .tag("lesson sound");
    let wide = button.size(ui).x.min(row.width());
    let area = row.with_max_x(row.left() + wide);
    let response = button.at(ui, area);
    about(ui, &response, &changes);
    if response.clicked() {
        *menu = Some(MENU);
    }
    if *menu != Some(MENU) {
        return Did::Nothing;
    }

    // The heading of a menu has one line, and that cuts off what is longer.
    let fits = |words: &String| line_width(ui.painter(), words, &theme::text(size::SMALL)) < 298.0;
    let shorter = format!("This changes the track {}", track.name);
    let group = [changes, shorter].into_iter().find(fits);
    let group = group.unwrap_or_else(|| "This changes the sound of your track".into());
    let group = group.as_str();
    // All of them in sight, two beside each other under the heading.
    let below = ui.ctx().content_rect().bottom() - area.bottom();
    let rows = ((below - 68.0) / 60.0).max(1.0) as usize;
    let near = near(&studio.catalog().patches, current, 2 * rows - 1);
    let mut items: Vec<Item> = near
        .iter()
        .map(|(patch, kind)| {
            let on = patch.id == current.id;
            Item::new(&patch.name).detail(kind).checked(on).group(group)
        })
        .collect();
    let all = Item::new("All sounds");
    items.push(
        all.detail("Search by name or kind, or look through the shelves")
            .group(group),
    );
    let preset = match choices(ui.ctx(), ("learn", MENU), area, &items) {
        Choice::Open => return Did::Nothing,
        Choice::Closed => None,
        Choice::Picked(i) if i == near.len() => {
            *menu = None;
            return Did::WantsAll;
        }
        Choice::Picked(i) => near.get(i).map(|(patch, _)| patch.id.clone()),
    };
    let preset = preset.filter(|preset| *preset != current.id);
    *menu = None;
    let Some(preset) = preset else {
        return Did::Nothing;
    };
    studio.dispatch(Action::SetPreset { track: id, preset });
    Did::Changed
}

/// The current sound, one or more of its kind, and the first of every other shelf that has notes to learn with, `most` in
/// all. Those of one kind that are called alike are nearest: "Velvet Lounge" to "Velvet Room", and then whatever else
/// has one of its words.
fn near<'a>(all: &'a [Patch], current: &'a Patch, most: usize) -> Vec<(&'a Patch, &'static str)> {
    let shelf = |category| all.iter().filter(move |p| p.category == category);
    // Without "and" and "of".
    let words = |patch: &'a Patch| patch.name.split(' ').filter(|word| word.len() > 3);
    let far = |patch: &&'a Patch| {
        let begins = words(patch).next() == words(current).next();
        let shares = words(patch).any(|word| words(current).any(|own| own == word));
        (!begins, !shares)
    };
    let mut here: Vec<&Patch> = shelf(current.category)
        .filter(|p| p.id != current.id)
        .collect();
    here.sort_by_key(far);
    let elsewhere = CATEGORIES
        .iter()
        .filter(|(category, _)| *category != current.category && *category != Category::Drums);
    let elsewhere =
        elsewhere.filter_map(|(category, name)| Some((shelf(*category).next()?, *name)));
    let elsewhere: Vec<_> = elsewhere.collect();
    let room = most.saturating_sub(1 + elsewhere.len()).clamp(1, 3);
    let here = std::iter::once(current).chain(here.into_iter().take(room));
    here.map(|patch| (patch, "")).chain(elsewhere).collect()
}
