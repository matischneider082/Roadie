//! Choosing a sound: its patch display, arrows to step, and every sound one tap away.

use super::{tiles, Layout, Play};
use crate::{
    host::instruments::InstrumentState,
    studio::Studio,
    theme::{self, size},
    ui::{
        board::input::why_silent,
        frame::Shell,
        widgets::{headline, icon_button, line, line_width, paint, square, Button, Icon, Places},
    },
};
use eframe::egui::{accesskit::Role, pos2, vec2, Align2, Rangef, Rect, Sense, Ui, WidgetInfo};
use rh_model::{Action, Catalog, Category, Mix, Patch, Project, SongTone, Station, Track};
use std::rc::Rc;

pub const CATEGORIES: [(Category, &str); 7] = [
    (Category::Keys, "Keys"),
    (Category::Organ, "Organ"),
    (Category::Guitar, "Guitar"),
    (Category::Bass, "Bass"),
    (Category::Pads, "Pads"),
    (Category::Leads, "Leads"),
    (Category::Drums, "Drums"),
];

/// What the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    Category(Category),
    /// The player's own sounds.
    Mine,
    /// Sounds for the stations of a game's radio.
    Radio,
}

/// What pictures and tests show instead of the truth. Never set while someone plays.
#[derive(Clone, Debug, Default)]
pub struct Pretend {
    pub stations: Vec<Station>,
    pub songs: Vec<SongTone>,
    /// The recordings of the current sound are on their way.
    pub loading: bool,
    /// The sound device is reserved for this app.
    pub fast: bool,
}

impl Play {
    /// Every sound one tap away: the categories, the player's own, and those for a station.
    pub(super) fn shelves(&mut self, ui: &mut Ui, rect: Rect, studio: &mut Studio, track: &Track) {
        self.filter(ui, rect, studio, self.shelf(track));
        // The one that was just tapped is drawn at once, because `reveal` is for its first frame.
        let shelf = self.shelf(track);
        let below = rect.with_min_y(rect.top() + size::TOUCH);
        // Lamps hang in the margin.
        let list = below.with_min_x(below.left() - tiles::MARGIN);
        match shelf {
            Shelf::Category(category) => {
                let patches = &studio.catalog().patches;
                let sounds: Vec<&Patch> =
                    patches.iter().filter(|p| p.category == category).collect();
                if let Some(id) = tiles::grid(ui, list, studio, track, &sounds, self.reveal) {
                    self.choose(studio, track, id);
                }
            }
            Shelf::Mine => self.mine(ui, list, studio, track),
            Shelf::Radio => self.radio(ui, below, studio, track),
        }
        self.reveal = false;
    }

    /// See to it that the shelf goes with the sound of the armed track.
    pub(super) fn follow_armed(&mut self, studio: &Studio) {
        if let Some(track) = super::armed_track(studio) {
            self.follow(studio, track);
        }
    }

    pub(super) fn choose(&mut self, studio: &mut Studio, track: &Track, preset: String) {
        let track = track.id;
        studio.dispatch(Action::SetPreset { track, preset });
    }

    /// A new sound brings its own shelf, unless it lies on the open one.
    fn follow(&mut self, studio: &Studio, track: &Track) {
        let id = &track.patch.id;
        if self.sound == *id {
            return;
        }
        // Whoever opens the view with a shelf wants to see that one.
        let first = self.sound.is_empty() && self.shelf.is_some();
        self.sound = id.clone();
        self.reveal = true;
        let home = if studio.view().my_sounds.iter().any(|p| p.id == *id) {
            Shelf::Mine
        } else {
            Shelf::Category(track.patch.category)
        };
        let of_the_song = self
            .pinned
            .as_ref()
            .is_some_and(|p| p.current(id).is_some());
        let on_air = self.shelf == Some(Shelf::Radio)
            && (of_the_song
                || self
                    .stations(studio)
                    .iter()
                    .any(|s| s.sounds.iter().any(|s| s.preset == *id)));
        if !on_air && !first {
            self.shelf = Some(home);
        }
    }

    fn shelf(&self, track: &Track) -> Shelf {
        self.shelf.unwrap_or(Shelf::Category(track.patch.category))
    }

    /// The categories at the left, and at the right the shelves that cut across them.
    fn filter(&mut self, ui: &Ui, rect: Rect, studio: &Studio, shelf: Shelf) {
        let look = theme::measures(ui.ctx());
        let mut more = vec![(Shelf::Mine, "My sounds")];
        if !self.stations(studio).is_empty() {
            more.push((Shelf::Radio, "Roadie Radio"));
        }
        let names = CATEGORIES.map(|(_, label)| label);
        let extra: Vec<&str> = more.iter().map(|(_, label)| *label).collect();
        let font = if look.wide { size::LABEL } else { size::DENSE };
        let on = more.iter().position(|(s, _)| *s == shelf);
        let extra = Places::new("shelf", &extra, on).size(font).gap(look.dense);
        let y = rect.top() + size::TOUCH / 2.0;
        let start = rect.right() - extra.width(ui);
        let on = CATEGORIES
            .iter()
            .position(|(c, _)| shelf == Shelf::Category(*c));
        let names = Places::new("category", &names, on)
            .size(font)
            .gap(look.dense);
        // More air between the two rows than between two words.
        let names = names.fitted(ui, start - look.dense * 1.6 - rect.left());
        let mut next = names
            .at(ui, pos2(rect.left(), y))
            .map(|i| Shelf::Category(CATEGORIES[i].0));
        if let Some(i) = extra.at(ui, pos2(start, y)) {
            next = Some(more[i].0);
        }
        if next.is_some() {
            self.shelf = next;
            self.reveal = true;
            // What was deleted is no longer offered back.
            self.deleted = None;
        }
    }

    /// The name of the sound with its arrows, and under it what it is good for and which track it is on.
    pub(super) fn name(
        &mut self,
        ui: &Ui,
        layout: &Layout,
        studio: &mut Studio,
        shell: &Shell,
        track: &Track,
    ) {
        let (look, place) = (layout.look, layout.name);
        let painter = ui.painter();
        let thing = if self.steps_through_parts(track) {
            "part"
        } else {
            "sound"
        };
        /// Of the glyph of an arrow, so that its line ends at the margin.
        const GLYPH: f32 = 36.0;
        let mut right = place.across.max + size::TRANSPORT / 2.0 - 12.0;
        for (icon, name, offset) in [
            (Icon::ChevronRight, "Next", 1),
            (Icon::ChevronLeft, "Previous", -1),
        ] {
            let middle = pos2(right - size::TRANSPORT / 2.0, place.arrows);
            let rect = square(middle, size::TRANSPORT);
            let says = format!("{name} {thing}");
            let button = icon_button(icon, &says).icon_size(GLYPH);
            if button.at(ui, rect).clicked() {
                self.step(studio, track, offset);
            }
            right = rect.left() - 4.0;
        }
        let left = place.across.min;
        let track_room = if place.track_beside { 130.0 } else { 0.0 };
        let sizes: &[f32] = if self.pinned.is_some() {
            &look.names_low
        } else {
            &look.names
        };
        let end = right - track_room;
        let fold_at = square(pos2(end - 24.0, place.arrows), size::TOUCH);
        super::fold(ui, studio, super::Folded::Sounds, fold_at);
        let screen = Rect::from_min_max(
            pos2(left, place.base - 56.0),
            pos2((fold_at.left() - 8.0).min(left + 480.0), place.base),
        );
        painter.rect_filled(screen, 6, theme::LOW);
        painter.rect_stroke(
            screen,
            6,
            (1.0, theme::HAIR),
            eframe::egui::StrokeKind::Inside,
        );
        let base = pos2(left + 14.0, place.arrows + 12.0);
        headline(
            painter,
            base,
            &track.patch.name,
            sizes,
            screen.width() - 28.0,
            theme::LAMP,
        );
        let menu = if place.track_beside {
            pos2(right - 8.0, place.arrows)
        } else {
            pos2(place.across.max, place.about)
        };
        let menu_room = if place.track_beside { 120.0 } else { 260.0 };
        let track_from = shell.track_menu(ui, menu, menu_room, studio, track);

        let loading = self.pretend.loading || is_loading(studio, &track.patch);
        let waiting = loading.then(|| waiting_words(studio, &track.patch));
        // The strip with the song says what to do, unless there is a panel beside it.
        let hint = self
            .pinned_hint(track)
            .filter(|_| ui.max_rect().width() < 1000.0);
        let part = hint.or_else(|| self.part(studio, track));
        let silent = why_silent(studio.guitar_input(), self.shown.board);
        let pressed = self.pressed.as_ref().map(|(words, _)| words);
        let unheard = unheard(&studio.view().project, track).filter(|_| pressed.is_none());
        let below = pressed.or(unheard.as_ref().map(|u| &u.why));
        let below = below.or(waiting.as_ref());
        let below = below.or(silent.as_ref()).or(part.as_ref());
        let below = below.unwrap_or(&track.patch.blurb).as_str();
        let ink = if pressed.is_some() || unheard.is_some() {
            theme::IVORY
        } else {
            theme::QUIET
        };
        let end = if place.track_beside {
            place.across.max
        } else {
            track_from - 24.0
        };
        // The way out stands behind the words.
        let way = unheard.as_ref().map_or(0.0, |u| {
            line_width(painter, u.way, &theme::label(size::LABEL)) + 2.0 * AIR
        });
        let room = end - left - way;
        let at = pos2(left, place.about);
        let fits = |s: &f32| line_width(painter, below, &theme::text(*s)) <= room;
        let sizes = [look.about, 18.0, 17.0, 16.0]
            .into_iter()
            .filter(|s| *s <= look.about);
        let font = theme::text(sizes.into_iter().find(fits).unwrap_or(size::SMALL));
        let said = line(painter, at, Align2::LEFT_CENTER, below, &font, ink, room);
        if pressed.is_some() {
            let id = ui.unique_id().with("pressed");
            let response = ui.interact(said, id, Sense::hover());
            response.widget_info(|| WidgetInfo::labeled(Role::Status, true, below));
        }
        if let Some(unheard) = unheard {
            let from = pos2(said.right() + 4.0, place.about - size::TOUCH / 2.0);
            let rect = Rect::from_min_size(from, vec2(way.max(size::TOUCH), size::TOUCH));
            if Button::new(unheard.way).at(ui, rect).clicked() {
                unheard.deeds.into_iter().for_each(|a| studio.dispatch(a));
                studio.dispatch(Action::EndGesture);
            }
        } else if loading {
            let across = Rangef::new(left, left + said.width().min(260.0));
            paint::progress(ui, across, said.bottom() + 3.0);
        }
    }

    /// The stations whose sounds are here, each with those sounds only.
    pub(super) fn stations(&self, studio: &Studio) -> Rc<Vec<Station>> {
        let catalog = studio.catalog();
        if !self.pretend.stations.is_empty() {
            return Rc::new(on_air(&self.pretend.stations, catalog));
        }
        let find = || Rc::new(on_air(&catalog.stations, catalog));
        self.on_air.get_or_init(find).clone()
    }
}

/// Around the word that brings a track back.
const AIR: f32 = 12.0;

/// Why the track that is played makes no sound whatever one plays, and the way out.
struct Unheard {
    why: String,
    way: &'static str,
    deeds: Vec<Action>,
}

fn unheard(project: &Project, track: &Track) -> Option<Unheard> {
    let with = |track: &Track, change: fn(&mut Mix)| {
        let mut mix = track.mix;
        change(&mut mix);
        let track = track.id;
        Action::SetMix { track, mix }
    };
    if track.mix.mute {
        return Some(Unheard {
            why: "This track is muted.".into(),
            way: "Unmute",
            deeds: vec![with(track, |mix| mix.mute = false)],
        });
    }
    let alone: Vec<&Track> = project.tracks.iter().filter(|t| t.mix.solo).collect();
    let first = alone.first().filter(|_| !track.mix.solo)?;
    Some(Unheard {
        why: format!("{} is on solo, so this track is silent.", first.name),
        way: "End solo",
        deeds: alone
            .iter()
            .map(|t| with(t, |mix| mix.solo = false))
            .collect(),
    })
}

/// The sound as its maker left it: the factory, the player, or a language model. `None` when nobody knows it.
pub fn original<'a>(studio: &'a Studio, patch: &Patch) -> Option<&'a Patch> {
    let ideas = studio.ai().turns().iter().flat_map(|t| &t.reply.sounds);
    let all = studio
        .catalog()
        .patches
        .iter()
        .chain(&studio.view().my_sounds);
    let mut all = all.chain(ideas);
    all.find(|p| p.id == patch.id)
}

pub(super) fn on_air(stations: &[Station], catalog: &Catalog) -> Vec<Station> {
    let here = |id: &str| catalog.patches.iter().any(|p| p.id == id);
    let plays = |id: &str| catalog.grooves.iter().any(|g| g.id == id);
    let mut stations = stations.to_vec();
    for station in &mut stations {
        station.sounds.retain(|s| here(&s.preset));
        station.groove.take_if(|id| !plays(id));
    }
    stations.retain(|s| !s.sounds.is_empty());
    stations
}

fn waiting_words(studio: &Studio, patch: &Patch) -> String {
    let instruments = &studio.catalog().instruments;
    let mut ids = rh_dsp::samples::needed_by(patch);
    let name = ids.find_map(|id| instruments.iter().find(|i| i.id == id));
    let name = name.map_or("the recordings", |i| i.name.as_str());
    format!("Loading {name}. Until then a stand-in plays.")
}

/// Whether a sound plays its stand-in because its recordings are not here yet.
pub fn is_loading(studio: &Studio, patch: &Patch) -> bool {
    rh_dsp::samples::needed_by(patch)
        .any(|id| studio.instrument_state(id) == Some(InstrumentState::Loading))
}
