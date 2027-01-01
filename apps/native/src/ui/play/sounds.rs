//! Choosing a sound: its patch display, arrows to step, and every sound one tap away.

use super::{tiles, Layout, Play};
use crate::{
    files::Folded,
    host::instruments::InstrumentState,
    studio::Studio,
    theme::{self, size},
    ui::{
        ai::parts::aloud,
        board::input::{trouble_in, why_silent},
        frame::Shell,
        widgets::{
            focus_ring, headline, icon_button, in_words, is_changed, line, line_width, menu, paint,
            square, touched, Button, Choice, Icon, Item, Places,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Rangef, Rect, Sense, StrokeKind, Ui, WidgetInfo,
};
use rh_model::{Action, Catalog, Category, Mix, Patch, Project, SongTone, Station, Track};
use rh_session::sounds::same_voice;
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
        // A list that is scrolled to a row stops there, and not a few pixels before it.
        ui.spacing_mut().item_spacing.y = 0.0;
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
                let met = tiles::grid(ui, list, studio, track, &sounds, self.reveal);
                self.looks = met.looks;
                if let Some(id) = met.picked {
                    self.choose(studio, track, id);
                }
            }
            Shelf::Mine => self.mine(ui, list, studio, track),
            Shelf::Radio => self.radio(ui, below, studio, track),
        }
        self.reveal = false;
    }

    /// See to it that the shelf goes with the sound of the armed track.
    pub(super) fn follow_armed(&mut self, studio: &Studio, now: f64) {
        if let Some(track) = super::armed_track(studio) {
            self.follow(studio, track, now);
        }
    }

    pub(super) fn choose(&mut self, studio: &mut Studio, track: &Track, preset: String) {
        let track = track.id;
        studio.dispatch(Action::SetPreset { track, preset });
    }

    /// A new sound brings its own shelf, unless it lies on the open one.
    fn follow(&mut self, studio: &Studio, track: &Track, now: f64) {
        let id = &track.patch.id;
        if self.sound == *id {
            return;
        }
        // Whoever opens the view with a shelf wants to see that one.
        let first = self.sound.is_empty() && self.shelf.is_some();
        let before = std::mem::replace(&mut self.sound, id.clone());
        // What the arrows only passed was not played.
        if !before.is_empty() && now - self.since >= PLAYED {
            self.lately.retain(|other| *other != before);
            self.lately.insert(0, before);
            self.lately.truncate(LATELY);
        }
        self.since = now;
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
            self.station_open = false;
        }
    }

    /// The sounds that were played last, the current one first.
    pub(super) fn played<'a>(&self, studio: &'a Studio) -> Vec<&'a Patch> {
        let known = |id: &String| {
            let all = studio.view().my_sounds.iter();
            all.chain(&studio.catalog().patches).find(|p| p.id == *id)
        };
        let others = self.lately.iter().filter(|id| **id != self.sound);
        let ids = std::iter::once(&self.sound).chain(others);
        ids.filter_map(known).collect()
    }

    /// The name of the sound with its arrows, and under it what it is good for and which track it is on. `silent` is why
    /// the track cannot be heard.
    pub(super) fn name(
        &mut self,
        ui: &Ui,
        layout: &Layout,
        studio: &mut Studio,
        shell: &Shell,
        track: &Track,
        silent: Option<Unheard>,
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
        let screen = Rect::from_min_max(
            pos2(left, place.base - 56.0),
            pos2((right - track_room - 8.0).min(left + 480.0), place.base),
        );
        // A button under the name begins a little above the foot of the patch screen.
        let beside = silent.is_some() && place.track_beside;
        let touch = screen.with_max_y(place.base - if beside { 4.0 } else { 0.0 });
        let folded = studio.workspace().folded == Folded::Sounds;
        let gone = folded || layout.shelves.is_none() && layout.board.is_none();
        let made = original(studio, &track.patch).filter(|made| differs(&track.patch, made));
        let made = made.cloned();
        let word = Button::new("Changed").font(theme::label(size::DENSE));
        let word = word.opens().open(self.changed_menu);
        let taken = made.as_ref().map_or(0.0, |_| word.size(ui).x);
        let touch = touch.with_max_x(screen.right() - taken);
        if self.display(ui, layout, screen, touch, &track.patch.name, gone) {
            self.search.open_sounds();
        }
        match made {
            Some(made) => {
                let after = screen.with_min_x(touch.right());
                let response = word.at(ui, after);
                in_words(&response, "Keep this sound, or put it back");
                self.changed_menu ^= response.clicked();
                self.changed(ui, studio, track, made, after);
            }
            None => self.changed_menu = false,
        }
        if gone || layout.board.is_some() {
            // The shelf with the sounds of one's own is not in sight.
            self.name_the_kept(ui, studio, screen);
        }
        let menu = if place.track_beside {
            pos2(right - 8.0, place.arrows)
        } else {
            pos2(place.across.max, place.about)
        };
        let menu_room = if place.track_beside { 120.0 } else { 260.0 };
        let track_from = shell.track_menu(ui, menu, menu_room, studio, track);

        let loading = self.pretend.loading || is_loading(studio, &track.patch);
        let pressed = self.pressed.as_ref().map(|(words, _)| words.clone());
        let silent = silent.filter(|_| pressed.is_none());
        let trouble = || trouble_in(studio.guitar_input(), self.shown.board);
        let urgent = pressed
            .or_else(|| silent.as_ref().map(|u| u.why.clone()))
            .or_else(trouble);
        let hint = self.board.hint().filter(|_| self.shown.board);
        let says = urgent
            .clone()
            .or_else(|| hint.map(String::from))
            .or_else(|| self.state_of_the_sound(studio, track, loading))
            .unwrap_or_else(|| track.patch.blurb.clone());
        // While somebody looks at another sound, it is about that one.
        let other = self.told.as_deref().filter(|_| urgent.is_none());
        let below = other.unwrap_or(&says);
        let ink = if urgent.is_some() {
            theme::IVORY
        } else {
            theme::QUIET
        };
        let end = match () {
            _ if beside => right,
            _ if place.track_beside => place.across.max,
            _ => track_from - 24.0,
        };
        // The way out stands behind the words.
        let way = silent.as_ref().map_or(0.0, |u| {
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
        aloud(ui, said, "about the sound", Role::Status, &says);
        if let Some(silent) = silent {
            let from = pos2(said.right() + 4.0, place.about - size::TOUCH / 2.0);
            let rect = Rect::from_min_size(from, vec2(way.max(size::TOUCH), size::TOUCH));
            if Button::new(silent.way).at(ui, rect).clicked() {
                silent.deeds.into_iter().for_each(|a| studio.dispatch(a));
                studio.dispatch(Action::EndGesture);
            }
        } else if loading && urgent.is_none() && hint.is_none() && other.is_none() {
            let across = Rangef::new(left, left + said.width().min(260.0));
            paint::progress(ui, across, said.bottom() + 3.0);
        }
    }

    /// What becomes of the sound that somebody has made of another one.
    fn changed(&mut self, ui: &Ui, studio: &mut Studio, track: &Track, made: Patch, anchor: Rect) {
        if !self.changed_menu {
            return;
        }
        let mut mine = studio.view().my_sounds.iter();
        let keep = if mine.any(|p| p.id == track.patch.id) {
            Item::new("Save changes").detail("In My sounds, as you hear it now")
        } else {
            Item::new("Keep this sound").detail("In My sounds, as you hear it now")
        };
        // While something is recorded, Undo is there for that.
        let back = match studio.view().recording {
            Some(_) => "As it was before",
            None => "As it was before. Undo brings your changes back",
        };
        let items = [
            keep.icon(Icon::Save),
            Item::new("Put back").icon(Icon::Reset).detail(back),
        ];
        let picked = menu(ui.ctx(), "changed sound", anchor, &items);
        self.changed_menu = picked == Choice::Open;
        match picked {
            Choice::Picked(0) => self.keep(studio, track.patch.clone()),
            Choice::Picked(_) => {
                let (track, patch) = (track.id, made);
                // Not one step with what the hand has done last.
                studio.dispatch(Action::EndGesture);
                studio.dispatch(Action::SetSound { track, patch });
                studio.dispatch(Action::EndGesture);
            }
            Choice::Open | Choice::Closed => {}
        }
    }

    /// The patch screen. It leads to all sounds, and says so in words where those are not in sight. What stands in it beyond
    /// `touch` is something else.
    fn display(
        &self,
        ui: &Ui,
        layout: &Layout,
        screen: Rect,
        touch: Rect,
        name: &str,
        in_words: bool,
    ) -> bool {
        const WAY: &str = "Find a sound or a song";
        let id = ui.unique_id().with("patch screen");
        let response = ui.interact(touch, id, Sense::click());
        let says = format!("{name}. {WAY}");
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &says));
        let painter = ui.painter();
        painter.rect_filled(screen, 6, theme::LOW);
        painter.rect_stroke(screen, 6, (1.0, theme::HAIR), StrokeKind::Inside);
        let screen = screen.with_max_x(touch.right());
        touched(ui, screen, &response);
        if response.has_focus() {
            focus_ring(ui, screen);
        }
        let middle = layout.name.arrows;
        let mut end = screen.right() - 40.0;
        let sign = square(pos2(screen.right() - 24.0, middle), 22.0);
        Icon::Search.paint(painter, sign, theme::QUIET);
        if in_words {
            let (from, font) = (Align2::RIGHT_CENTER, theme::text(size::DENSE));
            let at = pos2(end - 4.0, middle);
            let words = line(painter, at, from, "All sounds", &font, theme::QUIET, 120.0);
            end = words.left() - 10.0;
        }
        let sizes: &[f32] = if self.pinned.is_some() {
            &layout.look.names_low
        } else {
            &layout.look.names
        };
        let base = pos2(screen.left() + 14.0, middle + 12.0);
        headline(painter, base, name, sizes, end - base.x, theme::LAMP);
        response.on_hover_text(WAY).clicked()
    }

    /// What is to be known about the current sound before what it is good for.
    fn state_of_the_sound(&self, studio: &Studio, track: &Track, loading: bool) -> Option<String> {
        let waiting = loading.then(|| waiting_words(studio, &track.patch));
        let hint = || self.pinned_hint(track).filter(|_| !self.strip_told);
        waiting
            .or_else(|| why_silent(studio.guitar_input(), self.shown.board))
            .or_else(hint)
            .or_else(|| self.part(studio, track))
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
/// A sound that was on for so many seconds was played.
const PLAYED: f64 = 2.0;
/// So many of them are remembered.
const LATELY: usize = 12;

/// Why the track that is played makes no sound whatever one plays, and the way out.
pub(super) struct Unheard {
    why: String,
    way: &'static str,
    deeds: Vec<Action>,
}

pub(super) fn unheard(project: &Project, track: &Track) -> Option<Unheard> {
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

/// Whether somebody has turned a knob, pressed a footswitch or exchanged something. Whoever goes one step up and one down
/// again is back where the sound was.
fn differs(now: &Patch, made: &Patch) -> bool {
    let mut knobs = now.macros.iter().zip(&made.macros);
    knobs.any(|(now, made)| is_changed(*now, *made, &(0.0..=1.0))) || !same_voice(now, made)
}

/// The sound as its maker left it: the factory, a song, the player, or a language model. `None` when nobody knows it.
pub fn original<'a>(studio: &'a Studio, patch: &Patch) -> Option<&'a Patch> {
    let ideas = studio.ai().turns().iter().flat_map(|t| &t.reply.sounds);
    let all = studio
        .catalog()
        .patches
        .iter()
        .chain(&studio.view().my_sounds);
    let mut all = all.chain(ideas);
    all.find(|p| p.id == patch.id)
        .or_else(|| rh_session::songs::tone(&patch.id))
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
