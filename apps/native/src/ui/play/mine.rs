//! My sounds: what the player kept, with a button for more on each of them, and below them what can be done: keep the
//! current sound, import some, share all.

use super::{
    tiles::{self, Grid, MARGIN},
    Play,
};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::widgets::{
        icon_button, line, menu, popover, scrolling, square, text_field, Button, Choice, Icon,
        Item, NAME_AIR, POPOVER_MARGIN,
    },
};
use eframe::egui::{pos2, vec2, Align2, Id, Key, Rect, Ui};
use rh_model::{Action, Patch, Track};

/// What lies on top of the tiles. It belongs to the tile of the sound with this id.
#[derive(Clone, Debug, PartialEq)]
pub enum Open {
    More { id: String },
    Name { id: String, text: String },
}

impl Open {
    fn id(&self) -> &str {
        match self {
            Self::More { id } | Self::Name { id, .. } => id,
        }
    }
}

/// One place in the grid.
enum Tile<'a> {
    Sound(&'a Patch),
    /// Where the sound was that has just been deleted.
    PutBack(&'a Patch),
}

/// Something to do, in the row below the sounds.
struct Deed {
    icon: Icon,
    label: &'static str,
    detail: String,
    enabled: bool,
    wish: Wish,
}

/// What was tapped.
enum Wish {
    Keep,
    Choose(String),
    More(String),
    PutBack,
    Import,
    ShareAll,
}

impl Play {
    pub(super) fn mine(&mut self, ui: &mut Ui, rect: Rect, studio: &mut Studio, track: &Track) {
        // It may be here again, for example from a file.
        let gone = self.deleted.take();
        let mine = &studio.view().my_sounds;
        let gone = gone.filter(|(patch, _)| !mine.iter().any(|p| p.id == patch.id));
        let mut all: Vec<Tile> = mine.iter().map(Tile::Sound).collect();
        if let Some((patch, place)) = &gone {
            all.insert((*place).min(all.len()), Tile::PutBack(patch));
        }
        let (save, about, news) = saving(mine, &track.patch);
        let mut deeds = vec![
            Deed {
                icon: Icon::Save,
                label: save,
                detail: about,
                enabled: news,
                wish: Wish::Keep,
            },
            Deed {
                icon: Icon::Folder,
                label: "Import sounds",
                detail: "From a file that somebody gave you".into(),
                enabled: true,
                wish: Wish::Import,
            },
        ];
        if mine.len() > 1 {
            deeds.push(Deed {
                icon: Icon::Export,
                label: "Share all",
                detail: "To give away, or to keep safe".into(),
                enabled: true,
                wish: Wish::ShareAll,
            });
        }
        let (sounds, wish) = deed_row(ui, rect, deeds);
        let (chosen, anchor) = self.own_tiles(ui, sounds, studio, track, &all);
        if all.is_empty() {
            let look = theme::measures(ui.ctx());
            line(
                ui.painter(),
                pos2(sounds.left() + MARGIN, sounds.top() + size::TOUCH / 2.0),
                Align2::LEFT_CENTER,
                "Move the knobs until a sound is yours, then keep it here.",
                &theme::text(look.about),
                theme::QUIET,
                sounds.width() - MARGIN,
            );
        }
        self.deleted = gone;
        if let Some(wish) = wish.or(chosen) {
            self.grant(studio, track, wish);
        }
        self.over_tiles(ui, studio, anchor);
    }

    /// Draw the sounds. Returns what was tapped, and where the button is that something lies on.
    fn own_tiles(
        &self,
        ui: &mut Ui,
        area: Rect,
        studio: &Studio,
        track: &Track,
        all: &[Tile],
    ) -> (Option<Wish>, Option<Rect>) {
        let grid = Grid::new(area, all.len());
        let (mut wish, mut anchor) = (None, None);
        scrolling(ui, area, "my sounds", grid.height(), |ui, area| {
            for (i, tile) in all.iter().enumerate() {
                let rect = grid.tile(area, i);
                match tile {
                    Tile::Sound(patch) => {
                        let more = self.own_tile(ui, rect, studio, track, patch, &mut wish);
                        if self.open.as_ref().is_some_and(|o| o.id() == patch.id) {
                            anchor = Some(more);
                        }
                    }
                    Tile::PutBack(patch) => {
                        let about = format!("{} was deleted", patch.name);
                        if tiles::action_tile(ui, rect, Icon::Undo, "Put it back", &about, true) {
                            wish = Some(Wish::PutBack);
                        }
                    }
                }
            }
        });
        (wish, anchor)
    }

    /// One of the player's sounds with its button for more. Returns where that button is.
    fn own_tile(
        &self,
        ui: &Ui,
        tile: Rect,
        studio: &Studio,
        track: &Track,
        patch: &Patch,
        wish: &mut Option<Wish>,
    ) -> Rect {
        let on = patch.id == track.patch.id;
        if on && self.reveal {
            ui.scroll_to_rect(tile, None);
        }
        let loading = super::sounds::is_loading(studio, patch);
        let response = tiles::sound_tile(ui, tile, patch, on, loading, 40.0);
        if response.clicked() && !on {
            *wish = Some(Wish::Choose(patch.id.clone()));
        }
        let middle = pos2(tile.right() - size::TOUCH / 2.0, tile.center().y);
        let corner = square(middle, size::TOUCH);
        let says = format!("More for {}", patch.name);
        let button = icon_button(Icon::More, &says).ink(theme::QUIET);
        if button.at(ui, corner).clicked() {
            *wish = Some(Wish::More(patch.id.clone()));
        }
        corner
    }

    fn grant(&mut self, studio: &mut Studio, track: &Track, wish: Wish) {
        match wish {
            Wish::Keep => self.keep(studio, track.patch.clone()),
            Wish::Choose(id) => self.choose(studio, track, id),
            Wish::More(id) => self.open = Some(Open::More { id }),
            Wish::PutBack => {
                if let Some((patch, _)) = self.deleted.take() {
                    studio.dispatch(Action::SaveSound { patch });
                }
            }
            Wish::Import => studio.import_sounds(),
            Wish::ShareAll => studio.share_sounds(&[]),
        }
    }

    /// Save a sound. One that is new here gets a name of its own next.
    fn keep(&mut self, studio: &mut Studio, patch: Patch) {
        let ids = |studio: &Studio| -> Vec<String> {
            let mine = studio.view().my_sounds.iter();
            mine.map(|p| p.id.clone()).collect()
        };
        let before = ids(studio);
        studio.dispatch(Action::SaveSound { patch });
        let mut mine = studio.view().my_sounds.iter();
        let new = mine.find(|p| !before.contains(&p.id));
        self.open = new.map(|patch| Open::Name {
            id: patch.id.clone(),
            text: patch.name.clone(),
        });
        self.reveal |= self.open.is_some();
    }

    /// The menu of a sound, and the field for its name.
    fn over_tiles(&mut self, ui: &Ui, studio: &mut Studio, anchor: Option<Rect>) {
        let Some(open) = self.open.take() else {
            return;
        };
        let mine = &studio.view().my_sounds;
        let Some(place) = mine.iter().position(|p| p.id == open.id()) else {
            return;
        };
        let patch = mine[place].clone();
        // A new sound has no tile before the next frame.
        let Some(anchor) = anchor else {
            self.open = Some(open);
            return ui.ctx().request_repaint();
        };
        self.open = match open {
            Open::More { id } => self.more(ui, studio, (patch, place), anchor, id),
            Open::Name { id, text } => name(ui, studio, id, anchor, text),
        };
    }

    fn more(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        (patch, place): (Patch, usize),
        anchor: Rect,
        id: String,
    ) -> Option<Open> {
        let items = [
            Item::new("Rename").icon(Icon::Pencil),
            Item::new("Make a copy").icon(Icon::Duplicate),
            Item::new("Share as a file").icon(Icon::Export),
            Item::new("Delete").icon(Icon::Trash),
        ];
        match menu(ui.ctx(), ("my sound", &id), anchor, &items) {
            Choice::Open => return Some(Open::More { id }),
            Choice::Closed => {}
            Choice::Picked(0) => {
                let text = patch.name;
                return Some(Open::Name { id, text });
            }
            Choice::Picked(1) => {
                let id = String::new();
                self.keep(studio, Patch { id, ..patch });
                return self.open.take();
            }
            Choice::Picked(2) => studio.share_sounds(&[id]),
            Choice::Picked(_) => {
                studio.dispatch(Action::DeleteSound { id });
                self.deleted = Some((patch, place));
            }
        }
        None
    }
}

/// What can be done here, beside each other at the foot of `rect`. Returns the part above that is left for the sounds,
/// and what was tapped. Where all the explanations do not fit, there are none: half a sentence helps nobody.
fn deed_row(ui: &Ui, rect: Rect, deeds: Vec<Deed>) -> (Rect, Option<Wish>) {
    // The glyphs begin at the text edge, as the names above them do.
    let left = rect.left() + MARGIN - NAME_AIR;
    let room = rect.right() - left;
    let wide = |about: bool| -> Vec<f32> {
        let of = |d: &Deed| tiles::action_width(ui, d.label, if about { &d.detail } else { "" });
        deeds.iter().map(of).collect()
    };
    let explained = wide(true);
    let about = explained.iter().sum::<f32>() <= room;
    let mut wide = if about { explained } else { wide(false) };
    // What is left over keeps them apart.
    let spare = room - wide.iter().sum::<f32>();
    let gaps = (wide.len() - 1).max(1) as f32;
    let apart = (spare / gaps).clamp(0.0, 40.0);
    let high = if about { 54.0 } else { size::TOUCH };
    let (above, row) = rect.split_top_bottom_at_y(rect.bottom() - high);
    let mut x = left;
    let mut wish = None;
    for (deed, wide) in deeds.into_iter().zip(wide.drain(..)) {
        let place = Rect::from_min_size(pos2(x, row.top()), vec2(wide, high));
        x += wide + apart;
        let detail = if about { deed.detail.as_str() } else { "" };
        if tiles::action_tile(ui, place, deed.icon, deed.label, detail, deed.enabled) {
            wish = Some(deed.wish);
        }
    }
    (above, wish)
}

/// What the first deed offers for the current sound: its label, an explanation, and whether there is
/// anything to do.
fn saving(mine: &[Patch], current: &Patch) -> (&'static str, String, bool) {
    match mine.iter().find(|p| p.id == current.id) {
        None => (
            "Keep this sound",
            format!("{}, with the knobs as they are", current.name),
            true,
        ),
        Some(saved) if saved == current => {
            ("Saved", "Move a knob to change this sound".into(), false)
        }
        Some(_) => (
            "Save changes",
            format!("{} keeps the knobs as they are", current.name),
            true,
        ),
    }
}

/// Type a name for a sound.
fn name(ui: &Ui, studio: &mut Studio, id: String, anchor: Rect, mut text: String) -> Option<Open> {
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
    let field_id = Id::unique(("name of my sound", &id));
    let size = vec2(420.0, 52.0) + 2.0 * POPOVER_MARGIN;
    let (done, close) = popover(ui.ctx(), "name my sound", anchor, size, |ui| {
        let area = ui.max_rect();
        let field = area.with_max_x(area.right() - 104.0);
        // Before the field is shown, so that it selects the old name.
        if ui.ctx().memory(|m| m.focused().is_none()) {
            ui.ctx().memory_mut(|m| m.request_focus(field_id));
        }
        text_field(ui, field, field_id, &mut text, theme::medium(size::LABEL));
        let button = area.with_min_x(area.right() - 96.0);
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        Button::new("Done").answer().at(ui, button).clicked() || enter
    });
    if done || (close && !escaped) {
        let name = text.trim().to_string();
        let mut mine = studio.view().my_sounds.iter();
        let same = mine.any(|p| p.id == id && p.name == name);
        if !name.is_empty() && !same {
            studio.dispatch(Action::RenameSound { id, name });
        }
        return None;
    }
    (!close).then_some(Open::Name { id, text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_says_what_it_would_do() {
        let factory = rh_session::catalog().patches[0].clone();
        assert_eq!(saving(&[], &factory).0, "Keep this sound");
        let mut own = factory.clone();
        own.id = "my-own".into();
        let kept = [own.clone()];
        assert!(!saving(&kept, &own).2, "nothing has changed");
        own.macros[0] += 0.1;
        assert_eq!(saving(&kept, &own).0, "Save changes");
    }
}
