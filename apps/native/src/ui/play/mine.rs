//! My sounds: the current sound to keep, what the player kept with a button for more on each of them, what was played
//! lately, and last how sounds come in and go out.

use super::{
    tiles::{self, Grid, Met, MARGIN},
    Play,
};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        ai::parts::aloud,
        widgets::{
            balanced, icon_button, line, menu, popover, scrolling, square, text_field, Button,
            Choice, Icon, Item, NAME_AIR, POPOVER_MARGIN,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align, Align2, Id, Key, Rect, Response, Ui, UiBuilder,
};
use rh_model::{Action, Patch, Track};

/// Above the sounds that were played lately.
const HEADING: f32 = 34.0;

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

/// Something to do with sounds.
struct Deed {
    icon: Icon,
    label: &'static str,
    detail: &'static str,
    enabled: bool,
    wish: Wish,
}

/// What was tapped.
#[derive(Clone)]
enum Wish {
    Keep,
    More(String),
    PutBack(String),
    Import,
    ShareAll,
}

impl Play {
    pub(super) fn mine(&mut self, ui: &mut Ui, rect: Rect, studio: &mut Studio, track: &Track) {
        let mine = &studio.view().my_sounds;
        let is_own = |patch: &Patch| mine.iter().any(|p| p.id == patch.id);
        // One of them may be here again, for example from a file.
        self.deleted.retain(|(patch, _)| !is_own(patch));
        let mut all: Vec<Tile> = mine.iter().map(Tile::Sound).collect();
        // Each place is as the sound left it, so the one that went last comes back first.
        for (patch, place) in self.deleted.iter().rev() {
            all.insert((*place).min(all.len()), Tile::PutBack(patch));
        }
        let mut lately = self.played(studio);
        lately.retain(|patch| !is_own(patch));
        let (label, detail, news) = saving(mine, &track.patch);
        let keep = Deed {
            icon: Icon::Save,
            label,
            detail,
            enabled: news,
            wish: Wish::Keep,
        };
        let mut deeds = vec![Deed {
            icon: Icon::Folder,
            label: "Import sounds",
            detail: "From a file you were given",
            enabled: true,
            wish: Wish::Import,
        }];
        if mine.len() > 1 {
            deeds.push(Deed {
                icon: Icon::Export,
                label: "Share all as a file",
                detail: "To give away or keep safe",
                enabled: true,
                wish: Wish::ShareAll,
            });
        }

        let heading = if lately.is_empty() { 0.0 } else { HEADING };
        let counts = [1 + all.len(), lately.len(), deeds.len()];
        let grid = Grid::below_each_other(rect, &counts, heading + size::GAP);
        let [own, played, last] = counts.map(|count| grid.of(count));
        let to_played = own.height() + heading;
        let to_last = to_played + played.height() + size::GAP;
        let (mut met, mut wish, mut anchor) = (Met::default(), None, None);
        scrolling(
            ui,
            rect,
            "my sounds",
            to_last + last.height(),
            |ui, area| {
                let from = |down: f32| area.with_min_y(area.top() + down);
                let first = own.tile(area, 0);
                wish = deed(ui, first, &keep);
                if all.is_empty() {
                    let beside = Rect::from_min_max(first.right_top(), area.right_bottom());
                    nothing_yet(ui, beside.with_max_y(first.bottom()));
                }
                for (i, tile) in (1..).zip(&all) {
                    let rect = own.tile(area, i);
                    match tile {
                        Tile::Sound(patch) => {
                            let more = self.own_tile(ui, rect, studio, track, patch, &mut met);
                            if more.clicked() {
                                wish = Some(Wish::More(patch.id.clone()));
                            }
                            if self.open.as_ref().is_some_and(|o| o.id() == patch.id) {
                                anchor = Some(more.rect);
                            }
                        }
                        Tile::PutBack(patch) => {
                            let salt = UiBuilder::new().id_salt(&patch.id).max_rect(rect);
                            let place = ui.new_child(salt);
                            let (icon, label) = (Icon::Undo, "Put it back");
                            let tile =
                                tiles::action_tile(&place, rect, icon, label, &patch.name, true);
                            tiles::about(ui, &tile, &format!("{} was deleted", patch.name));
                            if tile.clicked() {
                                wish = Some(Wish::PutBack(patch.id.clone()));
                            }
                        }
                    }
                }
                if !lately.is_empty() {
                    let at = pos2(area.left() + MARGIN, area.top() + to_played - 14.0);
                    let (words, font) = ("Played lately", theme::label(size::DENSE));
                    let middle = Align2::LEFT_CENTER;
                    let at = line(ui.painter(), at, middle, words, &font, theme::QUIET, 300.0);
                    aloud(ui, at, "played lately", Role::Heading, words);
                }
                for (i, patch) in lately.iter().enumerate() {
                    let (tile, on) = (played.tile(from(to_played), i), patch.id == track.patch.id);
                    let loading = super::sounds::is_loading(studio, patch);
                    met.with(patch, &tiles::sound_tile(ui, tile, patch, on, loading), on);
                }
                for (i, last_deed) in deeds.iter().enumerate() {
                    let tapped = deed(ui, last.tile(from(to_last), i), last_deed);
                    wish = tapped.or(wish.take());
                }
            },
        );
        self.looks = met.looks;
        if let Some(id) = met.picked {
            self.choose(studio, track, id);
        }
        if let Some(wish) = wish {
            self.grant(studio, track, wish);
        }
        self.over_tiles(ui, studio, anchor);
    }

    /// One of the player's sounds, and beside it its button for more, which is returned.
    fn own_tile(
        &self,
        ui: &Ui,
        tile: Rect,
        studio: &Studio,
        track: &Track,
        patch: &Patch,
        met: &mut Met,
    ) -> Response {
        let on = patch.id == track.patch.id;
        if on && self.reveal {
            ui.scroll_to_rect(tile, None);
        }
        let loading = super::sounds::is_loading(studio, patch);
        let (name, more) = tile.split_left_right_at_x(tile.right() - size::TOUCH);
        met.with(patch, &tiles::sound_tile(ui, name, patch, on, loading), on);
        let says = format!("More for {}", patch.name);
        let button = icon_button(Icon::More, &says).ink(theme::QUIET);
        button.at(ui, square(more.center(), size::TOUCH))
    }

    fn grant(&mut self, studio: &mut Studio, track: &Track, wish: Wish) {
        match wish {
            Wish::Keep => self.keep(studio, track.patch.clone()),
            Wish::More(id) => self.open = Some(Open::More { id }),
            Wish::PutBack(id) => {
                let Some(at) = self.deleted.iter().position(|(patch, _)| patch.id == id) else {
                    return;
                };
                let before = studio.view().my_sounds.len();
                let patch = self.deleted[at].0.clone();
                studio.dispatch(Action::SaveSound { patch });
                // Where there is no room for it, it waits here until there is.
                if studio.view().my_sounds.len() > before {
                    self.deleted.remove(at);
                }
            }
            Wish::Import => studio.import_sounds(),
            Wish::ShareAll => studio.share_sounds(&[]),
        }
    }

    /// Save a sound. One that is new here gets a name of its own next.
    pub(super) fn keep(&mut self, studio: &mut Studio, patch: Patch) {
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

    /// The field for the name of a sound that was kept while its shelf is not in sight.
    pub(super) fn name_the_kept(&mut self, ui: &Ui, studio: &mut Studio, anchor: Rect) {
        let is_name = |open: &mut Open| matches!(open, Open::Name { .. });
        let Some(Open::Name { id, text }) = self.open.take_if(is_name) else {
            return;
        };
        if studio.view().my_sounds.iter().any(|p| p.id == id) {
            self.open = name(ui, studio, id, anchor, text);
        }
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
                self.deleted.push((patch, place));
            }
        }
        None
    }
}

/// Something to do in the place of a sound. Half a sentence about it helps nobody, so without room there is none.
fn deed(ui: &Ui, tile: Rect, deed: &Deed) -> Option<Wish> {
    let fits = tiles::action_width(ui, deed.label, deed.detail) <= tile.width();
    let seen = if fits { deed.detail } else { "" };
    let response = tiles::action_tile(ui, tile, deed.icon, deed.label, seen, deed.enabled);
    tiles::about(ui, &response, deed.detail);
    response.clicked().then(|| deed.wish.clone())
}

/// What this is for, beside the deed that begins it.
fn nothing_yet(ui: &Ui, rect: Rect) {
    const WORDS: &str =
        "No sounds of your own yet. Move the sliders until a sound is yours, then keep it here.";
    let look = theme::measures(ui.ctx());
    let left = rect.left() + NAME_AIR;
    let room = rect.right() - left - 12.0;
    let lay = |size: f32| {
        let font = theme::text(size);
        balanced(ui.painter(), WORDS, &font, theme::QUIET, room, Align::LEFT)
    };
    let sizes = [look.about, 17.0, size::BODY].map(lay);
    let mut sizes = sizes.into_iter();
    let text = sizes.find(|text| text.size().y <= rect.height());
    let text = text.unwrap_or_else(|| lay(size::SMALL));
    let at = pos2(left, rect.center().y - text.size().y / 2.0);
    let place = Rect::from_min_size(at, text.size());
    ui.painter().galley(at, text, theme::QUIET);
    aloud(ui, place, "no sounds yet", Role::Label, WORDS);
}

/// What the first deed offers for the current sound: its label, an explanation, and whether there is
/// anything to do.
fn saving(mine: &[Patch], current: &Patch) -> (&'static str, &'static str, bool) {
    match mine.iter().find(|p| p.id == current.id) {
        None => ("Keep this sound", "With the sliders as they are", true),
        Some(saved) if saved == current => ("Saved", "Move a slider to change it", false),
        Some(_) => ("Save changes", "With the sliders as they are", true),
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
