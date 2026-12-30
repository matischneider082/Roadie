//! Adding tracks and drummers, and what a track's menu opens.

use super::{act, newest_region, scene, sections, time, words, Arrange, Sight};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        state::{Selection, UiState},
        widgets::{
            line, menu, places, popover, text_field, Button, Choice, Entry, Icon, Item, Sheet,
            POPOVER_MARGIN,
        },
    },
};
use eframe::egui::{pos2, vec2, Align2, Id, Key, Rect, Ui};
use rh_model::{Action, Category, SectionId, Tick, TrackId, MAX_TRACKS};

/// What lies on top of Arrange.
#[derive(Clone, Debug, PartialEq)]
pub enum Open {
    AddTrack(Category),
    AddDrummer {
        bars: u16,
    },
    ChangeSound {
        track: TrackId,
        category: Category,
    },
    Menu {
        track: TrackId,
        anchor: Rect,
    },
    Rename {
        track: TrackId,
        anchor: Rect,
        text: String,
    },
    /// A name for a section that begins here.
    NewSection {
        at: Tick,
        anchor: Rect,
        own: String,
    },
    /// The name and the start of one that is there.
    Section {
        section: SectionId,
        anchor: Rect,
        name: String,
    },
}

const CATEGORIES: [Category; 7] = [
    Category::Keys,
    Category::Organ,
    Category::Guitar,
    Category::Bass,
    Category::Pads,
    Category::Leads,
    Category::Drums,
];

impl Arrange {
    pub(super) fn sheets(&mut self, ui: &Ui, studio: &mut Studio, state: &mut UiState) {
        self.panels(ui, studio, state);
        self.open = match self.open.take() {
            None => None,
            Some(Open::AddTrack(category)) => add_track(ui, studio, category),
            Some(Open::AddDrummer { bars }) => self.add_drummer(ui, studio, state, bars),
            Some(Open::ChangeSound { track, category }) => {
                change_sound(ui, studio, track, category)
            }
            Some(Open::Menu { track, anchor }) => track_menu(ui, studio, track, anchor),
            Some(Open::Rename {
                track,
                anchor,
                text,
            }) => rename(ui, studio, track, anchor, text),
            Some(Open::NewSection { at, anchor, own }) => {
                sections::new_section(ui, studio, state, at, anchor, own)
            }
            Some(Open::Section {
                section,
                anchor,
                name,
            }) => sections::section(ui, studio, section, anchor, name),
        };
    }

    fn add_drummer(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &mut UiState,
        mut bars: u16,
    ) -> Option<Open> {
        let project = &studio.view().project;
        let sig = project.time_sig;
        // With the cycle on, the drummer plays there; otherwise from the playhead.
        let start = if project.cycle.on {
            project.cycle.start
        } else {
            time::floor(studio.status().tick, sig.bar_ticks())
        };
        let tempo = project.tempo;
        let grooves = studio.catalog().grooves.clone();
        let mut picked = None;
        let close = Sheet::new("Add a drummer").show(ui.ctx(), |ui| {
            let row = row(ui, 52.0);
            line(
                ui.painter(),
                pos2(row.left(), row.center().y),
                Align2::LEFT_CENTER,
                "Bars",
                &theme::medium(size::LABEL),
                theme::IVORY,
                80.0,
            );
            let choices = [2u16, 4, 8, 16, 32];
            let labels = choices.map(|n| n.to_string());
            let labels = labels.each_ref().map(|s| s.as_str());
            let cells = Rect::from_min_max(pos2(row.left() + 80.0, row.top()), row.max);
            let active = choices.iter().position(|n| *n == bars).unwrap_or(2);
            if let Some(i) = places(ui, cells, "bars", &labels, active) {
                bars = choices[i];
            }
            let bar = words::position(start, sig).to_lowercase();
            let note = format!("Starts at {bar}. Your song runs at {tempo:.0} bpm.");
            ui.label(
                eframe::egui::RichText::new(note)
                    .font(theme::text(size::BODY))
                    .color(theme::QUIET),
            );
            ui.add_space(6.0);
            for groove in &grooves {
                let detail = format!("{:.0} bpm", groove.tempo);
                let near = (groove.tempo - tempo).abs() <= 12.0;
                if entry(ui, &groove.name, &groove.blurb, &detail, None, near) {
                    picked = Some(groove.id.clone());
                }
            }
        });
        if let Some(groove) = picked {
            let next_id = studio.view().project.next_id;
            act(
                studio,
                Action::AddGroove {
                    groove,
                    start,
                    bars,
                },
            );
            if let Some(region) = newest_region(&studio.view().project, next_id) {
                state.selected = Selection::of(region);
                self.reveal = Some(Sight::Region(region));
            }
            return None;
        }
        (!close).then_some(Open::AddDrummer { bars })
    }
}

fn row(ui: &mut Ui, height: f32) -> Rect {
    let width = ui.available_width();
    ui.allocate_space(vec2(width, height)).1
}

/// A line of a list: name, explanation, a short detail on the right. Returns true when tapped.
fn entry(
    ui: &mut Ui,
    name: &str,
    blurb: &str,
    detail: &str,
    icon: Option<Icon>,
    strong_detail: bool,
) -> bool {
    let entry = Entry::deed(name).about(blurb).word(detail);
    let entry = entry.font(theme::text(size::VIEW));
    let entry = match icon {
        Some(icon) => entry.icon(icon),
        None => entry,
    };
    let ink = if strong_detail {
        theme::IVORY
    } else {
        theme::QUIET
    };
    entry.word_ink(ink).show(ui).clicked()
}

/// Sounds of one category at a time. Returns the category to show next and a picked sound.
fn sounds(
    ui: &mut Ui,
    studio: &Studio,
    category: Category,
    current: Option<&str>,
) -> (Category, Option<String>) {
    let labels = CATEGORIES.map(super::heads::category);
    let active = CATEGORIES.iter().position(|c| *c == category).unwrap_or(0);
    let cells = row(ui, 52.0);
    let shown = places(ui, cells, "category", &labels, active).map_or(category, |i| CATEGORIES[i]);
    ui.add_space(6.0);
    let mut picked = None;
    let patches = &studio.catalog().patches;
    for patch in patches.iter().filter(|p| p.category == category) {
        let on = current == Some(patch.id.as_str());
        let detail = if on { "Now" } else { "" };
        let icon = Some(Icon::of(category));
        if entry(ui, &patch.name, &patch.blurb, detail, icon, true) {
            picked = Some(patch.id.clone());
        }
    }
    (shown, picked)
}

fn add_track(ui: &Ui, studio: &mut Studio, category: Category) -> Option<Open> {
    let mut next = category;
    let mut picked = None;
    let full = studio.view().project.tracks.len() >= MAX_TRACKS;
    let close = Sheet::new("Add a track").width(620.0).show(ui.ctx(), |ui| {
        if full {
            let text = format!("A song can hold {MAX_TRACKS} tracks. Delete one to make room.");
            ui.label(
                eframe::egui::RichText::new(text)
                    .font(theme::text(size::LABEL))
                    .color(theme::QUIET),
            );
            return;
        }
        (next, picked) = sounds(ui, studio, category, None);
    });
    if let Some(preset) = picked {
        act(studio, Action::AddTrack { preset });
        return None;
    }
    (!close).then_some(Open::AddTrack(next))
}

/// Stays open, so that one sound after the other can be tried on the guitar. One undo step.
fn change_sound(ui: &Ui, studio: &mut Studio, track: TrackId, category: Category) -> Option<Open> {
    let project = &studio.view().project;
    let found = &project.tracks[scene::track_index(project, track)?];
    let title = format!("Sound of {}", found.name);
    let current = found.patch.id.clone();
    let mut next = category;
    let mut picked = None;
    let close = Sheet::new(&title).width(620.0).show(ui.ctx(), |ui| {
        (next, picked) = sounds(ui, studio, category, Some(&current));
    });
    if let Some(preset) = picked {
        studio.dispatch(Action::SetPreset { track, preset });
    }
    if close {
        studio.dispatch(Action::EndGesture);
        return None;
    }
    Some(Open::ChangeSound {
        track,
        category: next,
    })
}

fn track_menu(ui: &Ui, studio: &mut Studio, track: TrackId, anchor: Rect) -> Option<Open> {
    let project = &studio.view().project;
    let index = scene::track_index(project, track)?;
    let found = &project.tracks[index];
    let room = project.tracks.len() < MAX_TRACKS;
    let items = [
        Item::new("Rename").icon(Icon::Pencil),
        Item::new("Change sound").icon(Icon::of(found.patch.category)),
        Item::new("Duplicate").icon(Icon::Duplicate).enabled(room),
        Item::new("Move up")
            .icon(Icon::ChevronUp)
            .enabled(index > 0),
        Item::new("Move down")
            .icon(Icon::ChevronDown)
            .enabled(index + 1 < project.tracks.len()),
        Item::new("Delete track").icon(Icon::Trash),
    ];
    let shift = |by: i32| Action::MoveTrack {
        track,
        to_index: (index as i32 + by).max(0) as u32,
    };
    let action = match menu(ui.ctx(), ("track", track), anchor, &items) {
        Choice::Open => return Some(Open::Menu { track, anchor }),
        Choice::Closed => return None,
        Choice::Picked(0) => {
            let text = found.name.clone();
            return Some(Open::Rename {
                track,
                anchor,
                text,
            });
        }
        Choice::Picked(1) => {
            let category = found.patch.category;
            studio.dispatch(Action::ArmTrack { track });
            return Some(Open::ChangeSound { track, category });
        }
        Choice::Picked(2) => Action::DuplicateTrack { track },
        Choice::Picked(3) => shift(-1),
        Choice::Picked(4) => shift(1),
        Choice::Picked(_) => Action::DeleteTrack { track },
    };
    act(studio, action);
    None
}

fn rename(
    ui: &Ui,
    studio: &mut Studio,
    track: TrackId,
    anchor: Rect,
    mut text: String,
) -> Option<Open> {
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
    let id = Id::unique(("track name", track));
    let size = vec2(420.0, 52.0) + 2.0 * POPOVER_MARGIN;
    let (done, close) = popover(ui.ctx(), "rename track", anchor, size, |ui| {
        let area = ui.max_rect();
        let field = Rect::from_min_max(area.min, pos2(area.right() - 104.0, area.bottom()));
        // Before the field is shown, so that it selects the old name.
        if ui.ctx().memory(|m| m.focused().is_none()) {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        text_field(ui, field, id, &mut text, theme::medium(size::LABEL));
        let button = Rect::from_min_max(pos2(area.right() - 96.0, area.top()), area.max);
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        Button::new("Done").answer().at(ui, button).clicked() || enter
    });
    if done || (close && !escaped) {
        act(studio, Action::RenameTrack { track, name: text });
        return None;
    }
    (!close).then_some(Open::Rename {
        track,
        anchor,
        text,
    })
}
