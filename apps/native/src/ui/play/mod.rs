//! The view for playing: which sound, how it is shaped, and a neck or keys to touch.
//!
//! ```text
//! pinned song                                      only while there is one
//! name of the sound                                six sliders
//! names and stations                               or, across both, the pedalboard
//! Neck | Keys, the guitar, the chord
//! neck or keys
//! ```
//!
//! "Sounds | Pedalboard" stands in the second line of the frame. The search for a song or a sound takes
//! the place of everything above the neck.

mod keyboard;
mod learn;
#[cfg(test)]
mod learn_tests;
mod mine;
mod neck;
#[cfg(test)]
mod page_tests;
mod radio;
mod search;
mod songs;
mod sounds;
mod tiles;
pub(super) mod typed;

use super::{
    board::{route, Board},
    frame::{no_track, Shell, Surface},
    widgets::{icon_button, line, menu, square, Button, Choice, Fader, Icon, Item, Places},
};
use crate::{
    files::{Folded, Workspace},
    studio::{GuitarLink, Studio},
    theme::{self, size, Measures},
};
use eframe::egui::{pos2, vec2, Align2, Context, Pos2, Rangef, Rect, Ui, Vec2};
use rh_model::{
    Action, MotionKind, Patch, RemoteCommand, Station, Track, TransportState, MACRO_COUNT,
    MACRO_NAMES,
};
pub use songs::{Pinned, Song};
pub use sounds::{original, Pretend, Shelf};
use std::{cell::OnceCell, rc::Rc};

#[derive(Default)]
pub struct Play {
    /// Keys instead of the neck.
    pub show_keys: bool,
    pub learning: bool,
    learn: learn::Learn,
    /// The sounds that are listed; at first those of the current sound's category.
    pub shelf: Option<Shelf>,
    pub pretend: Pretend,
    /// The sound for which `shelf` was chosen; a new sound brings its own shelf.
    sound: String,
    /// Scroll to the current sound with the next frame.
    reveal: bool,
    /// The stations with the sounds that are here, once they were needed.
    on_air: OnceCell<Rc<Vec<Station>>>,
    /// The station whose sounds are shown, by its id.
    station: Option<String>,
    /// Its sounds are in sight, and not all the stations.
    station_open: bool,
    drummer: Option<radio::Drummer>,
    radio_preview: bool,
    /// The songs with the sounds that are here, once they were needed.
    songs: OnceCell<Rc<songs::List>>,
    pub search: songs::Search,
    /// The song above the name of the sound.
    pub pinned: Option<Pinned>,
    /// Its strip had room for what there is to play. Otherwise that stands under the name of the sound.
    strip_told: bool,
    /// The sounds of its parts, as the session was told last.
    row: Vec<String>,
    pub board: Board,
    /// What a footswitch has just changed, or why something could not be done, and until when it is said.
    pressed: Option<(String, f64)>,
    /// The same for the frame to tell, because the name of the sound is not in sight either.
    news: Option<String>,
    /// What the sound is good for that somebody looks at and has not chosen, as of the last frame and of this one.
    told: Option<String>,
    looks: Option<String>,
    /// The sounds before the current one, the last one first, and since when that is on.
    lately: Vec<String>,
    since: f64,
    /// What was on the screen in the last frame.
    shown: Shown,
    /// The player knows that Fast response silences the game.
    knows_silence: bool,
    /// What can be done with a sound that was changed.
    changed_menu: bool,
    /// A menu or a question about one of the player's own sounds.
    open: Option<mine::Open>,
    /// The sounds that were deleted and their places, to put them back.
    deleted: Vec<(Patch, usize)>,
    /// The player has been told what a finger can do on the neck.
    knows_gestures: bool,
    neck: neck::Neck,
    keyboard: keyboard::Keyboard,
    clip_menu: bool,
}

/// What is really on the screen, whatever was chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    /// The pedalboard.
    pub board: bool,
    /// "Which song?".
    pub search: bool,
    /// The row above the neck. What is written in the middle of it is about the notes that are played.
    pub header: Option<Rect>,
    pub instrument: Option<Rect>,
}

/// Told at the first touch, because nothing shows that the neck can do more than sound.
const GESTURES: &str = "Slide along a string, pull across it to bend, sweep across to strum.";

/// For so many seconds it says under the name what a footswitch has changed, and longer what takes longer to read.
fn said_for(words: &str) -> f64 {
    2.2_f64.max(1.2 + 0.07 * words.chars().count() as f64)
}

/// Where the parts of the view go. Everything but the neck keeps to the text edges of the window.
struct Layout {
    look: &'static Measures,
    /// Everything above the neck.
    above: Rect,
    /// The pinned song; without height while there is none.
    pin: Rect,
    /// The name of the sound, its arrows, what it is good for and which track it is on.
    name: Name,
    /// The names of the sounds. `None` beside a panel, where there is only room for the name and the sliders.
    shelves: Option<Rect>,
    /// Six columns, a finger wide each.
    macros: Rect,
    /// `None` where the view is too narrow for a pedalboard, beside a panel.
    board: Option<Rect>,
    /// The line above the neck.
    header: Rect,
    /// The neck or the keys, from one edge of the view to the other.
    surface: Rect,
}

/// The lines of the name.
#[derive(Clone, Copy, Debug)]
struct Name {
    /// From the text edge to where the arrows end.
    across: Rangef,
    /// The lower edge of the patch screen.
    base: f32,
    /// The arrows and the lines below.
    arrows: f32,
    about: f32,
    /// The name of the track stands beside the arrows instead of under them.
    track_beside: bool,
}

/// The board needs a view that is so wide, for seven units with knobs a finger can hold.
pub fn has_room_for_the_board(view: f32) -> bool {
    view >= 1050.0
}

/// A narrower view stands beside a panel and has no room for the sounds beside the sliders.
pub fn has_room_for_the_sounds(view: f32) -> bool {
    view >= Layout::NARROWEST
}

impl Layout {
    /// Every window is wider than this, so a narrower view stands beside a panel.
    const NARROWEST: f32 = 1130.0;
    /// The numbers of the frets, under the neck, and from the top of the neck to the middle of the line above it. In a
    /// large window, and in a small one.
    const NUMBERS: [f32; 2] = [36.0, 17.0];
    const HEADER: [f32; 2] = [36.0, 24.0];
    /// What stands under the name needs so much: the shelves with four rows of names, or the sliders where there is only
    /// room for them, or the pedalboard.
    const SHELVES: f32 = 5.0 * size::TOUCH;
    const SLIDERS: f32 = 172.0;
    const BOARD: f32 = 212.0;
    /// On a lower neck fingers would hit the wrong string.
    const LOWEST: f32 = 150.0;
    /// From the arrows of the name to what stands beside them.
    const ASIDE: [f32; 2] = [60.0, 48.0];

    fn new(area: Rect, look: &'static Measures, pinned: bool, board: bool) -> Self {
        let wide = look.wide;
        let pick = |a: f32, b: f32| if wide { a } else { b };
        let board = board && has_room_for_the_board(area.width());
        let beside_panel = !has_room_for_the_sounds(area.width());
        let pin_high = if pinned { pick(52.0, 48.0) } else { 0.0 };
        // From the song or the top to the foot of the patch screen, on to the line below it, and to what comes next. In
        // a small window the track stands beside the arrows, so that line is only as high as its words.
        let base = if wide && !pinned { 64.0 } else { 60.0 };
        let about = pick(28.0, 13.0);
        let after = base + about + pick(28.0, 12.0);
        let numbers = pick(Self::NUMBERS[0], Self::NUMBERS[1]);
        let to_header = pick(Self::HEADER[0], Self::HEADER[1]);
        let header_high = to_header + size::TOUCH / 2.0;
        let foot = pick(4.0, 0.0);

        // In a low window the neck gets lower, so that what is above it can still be read and hit.
        let neck = |pitch: f32, below: f32| {
            let keeps = pin_high + after + below + foot + header_high + numbers;
            (pitch * 6.0).min((area.height() - keeps).max(Self::LOWEST))
        };
        // The song or the board take some of their room from the neck.
        let pitch = if pinned { look.pitch_low } else { look.pitch };
        let below = if beside_panel {
            Self::SLIDERS
        } else {
            Self::SHELVES
        };
        let with_sounds = neck(pitch, below);
        let high = if board {
            neck(look.pitch_low, Self::BOARD)
        } else {
            with_sounds
        };
        let bottom = area.bottom() - numbers;
        let surface = area.with_min_y(bottom - high).with_max_y(bottom);
        let middle = surface.top() - to_header;
        let header = Rect::from_min_max(
            pos2(area.left() + look.left, middle - size::TOUCH / 2.0),
            pos2(area.right() - look.right, middle + size::TOUCH / 2.0),
        );
        let above = header.with_min_y(area.top()).with_max_y(header.top());

        // What is left over goes above the name first, or above the song. The name stays where it is when the board takes
        // the place of the sounds.
        let nominal = after + Self::SHELVES + pick(18.0, 0.0);
        let over = area.height() - numbers - with_sounds - header_high - pin_high - nominal;
        let spare = (over * 0.35).clamp(0.0, 24.0);
        let pin_top = above.top() + if pinned { spare.min(10.0) } else { 0.0 };
        let pin = above.with_min_y(pin_top).with_max_y(pin_top + pin_high);
        let top = above.top() + pin_high + spare;
        let split = area.left() + look.column(area.width());
        // Beside the arrows there is room for the sliders, or for the order of the pedalboard.
        let right = if has_room_for_the_board(area.width()) {
            split - pick(Self::ASIDE[0], Self::ASIDE[1])
        } else {
            above.right()
        };
        let name = Name {
            across: Rangef::new(above.left(), right),
            base: top + base,
            arrows: top + base - 28.0,
            // Clear of the longest letters above it.
            about: top + base + about,
            track_beside: !wide,
        };
        let below = above.with_min_y(top + after);
        let columns = |left: f32, right: f32, top: f32| {
            Rect::from_min_max(pos2(left, top), pos2(right, header.top() - foot))
        };
        Self {
            look,
            above,
            pin,
            name,
            shelves: (!beside_panel).then(|| below.with_max_x(right)),
            macros: if beside_panel {
                columns(above.left() - 16.0, above.right() + 16.0, below.top())
            } else {
                let top = pin.bottom() + pick(8.0, 6.0);
                columns(split - 8.0, above.right() + 8.0, top)
            },
            board: board.then(|| below.with_max_x(above.right())),
            header,
            surface,
        }
    }

    /// A word that can be tapped stands in the line under the name. Where that line is only as high as its words, what is
    /// below gives way.
    fn make_room_for_a_button(&mut self) {
        if !self.name.track_beside {
            return;
        }
        // Under the name of the track, which ends 4 pixels above the foot of the patch screen.
        self.name.about = self.name.base + size::TOUCH / 2.0 - 4.0;
        let below = self.name.about + size::TOUCH / 2.0;
        for r in self.shelves.iter_mut().chain(self.board.iter_mut()) {
            r.min.y = below;
        }
        if self.shelves.is_none() {
            self.macros.min.y = below;
        }
    }
}

impl Layout {
    /// Beside the arrows of the name, while the pedalboard is below them.
    fn beside_the_name(&self) -> Rect {
        let aside = Self::ASIDE[usize::from(!self.look.wide)];
        let across = Rangef::new(self.name.across.max + aside, self.above.right());
        let y = self.name.arrows;
        let high = Rangef::new(y - size::TOUCH / 2.0, y + size::TOUCH / 2.0);
        Rect::from_x_y_ranges(across, high)
    }

    /// Snap whole regions. Their hit testing and drawing both use the relocated rectangles.
    fn place(&mut self, area: Rect, layout: Workspace) -> Rect {
        let gap = self.surface.top() - self.header.bottom();
        let numbers = area.bottom() - self.surface.bottom();
        let mut edge = self.header.top();
        match layout.folded {
            Folded::Sounds => edge = self.name.about + 26.0,
            Folded::Instrument => edge = area.bottom() - self.header.height(),
            Folded::None => {}
        }
        let extra = edge - self.header.top();
        self.header = self.header.translate(vec2(0.0, extra));
        self.surface.min.y = self.header.bottom() + gap;
        if layout.folded == Folded::Instrument {
            self.macros.max.y += extra;
            for r in self.shelves.iter_mut().chain(self.board.iter_mut()) {
                r.max.y += extra;
            }
        }
        let mut offset = vec2(0.0, 0.0);
        if layout.controls_left
            && self.board.is_none()
            && self.shelves.is_some()
            && layout.folded != Folded::Sounds
        {
            offset.x = self.above.right() - self.name.across.max;
            self.macros = self
                .macros
                .translate(vec2(self.above.left() - 8.0 - self.macros.left(), 0.0));
        }
        let mut patch = 0.0;
        if layout.patch_bottom && layout.folded != Folded::Sounds {
            let below = self.board.or(self.shelves).unwrap_or(self.macros);
            patch = below.height();
            if self.shelves.is_none() && self.board.is_none() {
                self.macros = self
                    .macros
                    .translate(vec2(0.0, self.pin.bottom() - below.top()));
            }
            for r in self.shelves.iter_mut().chain(self.board.iter_mut()) {
                *r = r.translate(vec2(0.0, self.pin.bottom() - r.top()));
            }
        }
        if layout.instrument_top {
            let dy = area.top() - self.header.top();
            self.header = self.header.translate(vec2(0.0, dy));
            self.surface = self.surface.translate(vec2(0.0, dy));
            offset.y = area.bottom() - edge;
            self.macros = self.macros.translate(vec2(0.0, offset.y));
            self.pin = self.pin.translate(vec2(0.0, offset.y));
            self.board = self.board.map(|r| r.translate(vec2(0.0, offset.y)));
        }
        self.shelves = self.shelves.map(|r| r.translate(offset));
        self.name.across.min += offset.x;
        self.name.across.max += offset.x;
        self.name.arrows += offset.y + patch;
        self.name.about += offset.y + patch;
        self.name.base += offset.y + patch;
        self.surface.with_max_y(self.surface.bottom() + numbers)
    }
}

/// Whoever asks for the neck or the keys wants to see them.
fn unfold(studio: &mut Studio) {
    let mut workspace = studio.workspace();
    if workspace.folded == Folded::Instrument {
        workspace.folded = Folded::None;
        studio.place_workspace(workspace);
    }
}

impl Play {
    pub fn show(&mut self, ui: &mut Ui, studio: &mut Studio, shell: &Shell, link: &GuitarLink) {
        self.follow_armed(studio, ui.input(|i| i.time));
        let look = theme::measures(ui.ctx());
        let armed = armed_track(studio).cloned();
        let waiting = studio.status().state == TransportState::Waiting;
        let there = armed.is_some() && !waiting;
        if typed::take_wish(ui.ctx()) && armed.is_some() {
            // A lesson goes with them.
            self.show_keys = true;
            unfold(studio);
        }
        let search = there && self.search.open;
        let learning = self.learning && there && !search;
        if (!there || learning || search) && self.radio_preview {
            songs::stop_preview(studio);
            self.radio_preview = false;
        }
        let board = there && !search && !learning && shell.board.get();
        let mut layout = Layout::new(ui.max_rect(), look, self.pinned.is_some(), board);
        let normal = there && !search && !learning;
        let silent = armed.as_ref().filter(|_| normal);
        let silent = silent.and_then(|t| sounds::unheard(&studio.view().project, t));
        if silent.is_some() {
            layout.make_room_for_a_button();
        }
        let workspace = if normal {
            studio.workspace()
        } else {
            Workspace::default()
        };
        let instrument = layout.place(ui.max_rect(), workspace);
        if learning {
            self.learn.layout(&mut layout, self.show_keys);
        } else {
            // An example does not go on, or begin again, where nobody sees why.
            self.learn.stop(studio);
        }
        let folded = workspace.folded;
        if !normal || folded == Folded::Instrument {
            self.clip_menu = false;
            studio.stop_clip();
        }
        self.shown = Shown {
            board: layout.board.is_some() && folded != Folded::Sounds,
            instrument: (normal && folded != Folded::Instrument).then_some(instrument),
            search,
            header: Some(layout.header),
        };
        self.tell_pressed(ui, studio, normal);
        match &armed {
            _ if waiting => Shell::waiting(ui, ui.max_rect().with_max_y(layout.above.bottom())),
            Some(track) if self.search.open => self.search(ui, layout.above, studio, shell, track),
            Some(_) if learning => {
                let keys = self.show_keys.then(|| {
                    let width = layout.surface.width();
                    self.keyboard.range(width)
                });
                if self.learn.show(ui, layout.above, studio, keys) {
                    self.search.open_sounds();
                }
            }
            Some(track) => {
                self.pinned(ui, layout.pin, studio, track);
                self.name(ui, &layout, studio, shell, track, silent);
                if folded == Folded::Sounds {
                    // The patch selector stays live above the expanded instrument.
                } else if let Some(board) = layout.board {
                    route(ui, layout.beside_the_name(), studio, track);
                    self.board.show(ui, board, studio, track);
                } else {
                    if let Some(shelves) = layout.shelves {
                        self.shelves(ui, shelves, studio, track);
                    }
                    macros(ui, layout.macros, studio, track);
                }
            }
            None => no_track(ui, ui.max_rect().with_max_y(layout.above.bottom()), studio),
        }
        self.tell_looks(ui);
        self.tell_pedals(studio, armed.as_ref());
        self.header(ui, &layout, studio, shell, link);
        if learning {
            self.neck.release(studio);
            if self.show_keys {
                let keys = layout.surface.with_max_y(instrument.bottom());
                let shift = self.learn.shift(studio);
                self.keyboard.show(ui, keys, studio, true, shift);
                self.learn.on_keys(ui, keys, studio, &self.keyboard);
            } else {
                self.keyboard.release(studio);
                self.learn.on_neck(ui, layout.surface, studio);
            }
        } else if folded == Folded::Instrument {
            self.neck.release(studio);
            self.keyboard.release(studio);
        } else if self.show_keys {
            self.neck.release(studio);
            // Like the neck, they run from one edge to the other.
            let keys = instrument;
            // While somebody looks for a song, the letters are for its name. A recording that waits for the first note
            // takes it from them as well.
            let free = armed.is_some() && !search;
            self.keyboard.show(ui, keys, studio, free, 0);
        } else {
            self.keyboard.release(studio);
            self.neck.show(ui, layout.surface, studio);
            if !self.knows_gestures && self.neck.was_touched() && there {
                self.knows_gestures = true;
                studio.notify(GESTURES);
            }
        }
    }

    /// Say what a footswitch has changed: the board shows it, otherwise it stands under the name of the sound, and
    /// where that is not in sight either it is a message. So is what an empty place on the board has to say.
    fn tell_pressed(&mut self, ui: &Ui, studio: &Studio, named: bool) {
        let now = ui.input(|i| i.time);
        let board = self.shown.board;
        let words = self.listen(studio, now);
        let words = words.filter(|words| !board || words.starts_with("No "));
        if words.is_some() && (board || !named) {
            self.news = words;
        } else if let Some(words) = words {
            self.say(ui, words);
        }
        self.pressed.take_if(|(_, until)| now >= *until);
    }

    /// Something for the line under the name, until there was time to read it.
    fn say(&mut self, ui: &Ui, words: impl Into<String>) {
        let words = words.into();
        let seconds = said_for(&words);
        let now = ui.input(|i| i.time);
        self.pressed = Some((words, now + seconds));
        ui.ctx().request_repaint_after_secs(seconds as f32);
    }

    /// What the sound is good for that somebody looks at, from the next frame on.
    fn tell_looks(&mut self, ui: &Ui) {
        let looks = self.looks.take();
        if self.told != looks {
            self.told = looks;
            ui.ctx().request_repaint();
        }
    }

    /// What is on the screen, as of the last frame.
    pub fn shown(&self) -> Shown {
        self.shown
    }

    /// Something to tell in a message, once.
    pub fn take_news(&mut self) -> Option<String> {
        self.news.take()
    }

    /// What a footswitch has changed since last time, wherever it was pressed: "Dirt off". Play asks for itself
    /// and says it beside the sound or on the board; the frame asks in the other views.
    pub fn listen(&mut self, studio: &Studio, now: f64) -> Option<String> {
        self.board.listen(studio.view(), now)
    }

    /// End everything held on the screen, because the view is no longer shown.
    pub fn leave(&mut self, studio: &mut Studio) {
        self.put_away(studio);
        self.keyboard.release(studio);
    }

    /// The number of the count stands in front of everything. Whoever plays along with it on the letters goes on.
    pub fn cover(&mut self, ctx: &Context, studio: &mut Studio) {
        self.put_away(studio);
        self.keyboard.cover(ctx, studio);
    }

    fn put_away(&mut self, studio: &mut Studio) {
        studio.stop_clip();
        self.clip_menu = false;
        if self.radio_preview {
            songs::stop_preview(studio);
            self.radio_preview = false;
        }
        self.learn.stop(studio);
        self.neck.release(studio);
        self.shown = Shown::default();
    }

    /// Neck or keys, the state of the guitar, and what is being played.
    fn header(
        &mut self,
        ui: &Ui,
        layout: &Layout,
        studio: &mut Studio,
        shell: &Shell,
        link: &GuitarLink,
    ) {
        let (look, rect) = (layout.look, layout.header);
        let (y, search) = (rect.center().y, self.shown.search);
        let there = !search && armed_track(studio).is_some();
        let normal = there && !self.learning;
        let waiting = studio.status().state == TransportState::Waiting;
        let lesson = there && self.learning && !waiting;
        // While somebody searches, the neck or the keys are below, whatever was there before.
        let on = if self.learning && !search {
            2
        } else {
            usize::from(self.show_keys)
        };
        let ways = Places::new("surface", &["Neck", "Keys", "Learn"], on).gap(look.words - 2.0);
        let mut left = rect.left() + ways.width(ui);
        if let Some(i) = ways.at(ui, rect.left_center()) {
            self.learning = i == 2;
            if self.learning {
                self.search.open = false;
            } else {
                self.show_keys = i == 1;
                self.learn.stop(studio);
                unfold(studio);
            }
        }
        // A message takes the place of the arrows and of what is going on.
        let told = shell.talks_above_the_neck();
        let mut right = rect.right();
        if normal {
            right = folds(ui, studio, pos2(right, y), !told) - 30.0;
        }
        if self.show_keys {
            right = self.keyboard.octave(ui, rect.with_max_x(right)) - 16.0;
        } else if lesson {
            left = self.learn.turn(ui, pos2(left + 2.0 * look.words, y));
        }
        if normal {
            left = self.clip(ui, studio, pos2(left + 16.0, y));
            left = self.type_to_play(ui, studio, pos2(left, y), right);
        }
        if told {
            return;
        }
        let painter = ui.painter();
        let (name, fresh) = shell.heard.show(ui.ctx());
        let state = left + look.words + 32.0;
        // The chord stands over the sliders, or further on where the state of the guitar needs the room.
        let last = right - 150.0;
        let at = ui.max_rect().left() + look.column(ui.max_rect().width());
        let at = at.max(state + 120.0).min(last).max(left + 12.0);
        let mut free = right;
        if !name.is_empty() {
            let ink = if fresh { theme::IVORY } else { theme::QUIET };
            let from = Align2::LEFT_CENTER;
            let font = theme::sounding(look.chord);
            let middle = pos2(at, y);
            let chord = line(painter, middle, from, name, &font, ink, right - at);
            // The single notes stand on the same line as the chord.
            let base = y + (look.chord - look.about) * 0.35;
            let after = pos2(chord.right() + 18.0, base);
            let font = theme::text(size::LABEL);
            let notes = shell.heard.notes();
            let room = right - after.x;
            if room > 24.0 {
                line(painter, after, from, notes, &font, theme::QUIET, room);
            }
            free = at;
        }
        let room = free - state - 24.0;
        if room < 40.0 {
            return;
        }
        // Nobody is asked to tap what is not there or would stay silent.
        let surface = if self.shown.instrument.is_none() && !self.learning && !search {
            Surface::None
        } else if self.show_keys {
            Surface::Keys
        } else {
            Surface::Neck
        };
        shell.guitar_state(ui, pos2(state, y), room, studio, link, surface);
    }

    /// Take a short video of what is played. `left` is where it begins; returns where it ends.
    fn clip(&mut self, ui: &Ui, studio: &mut Studio, left: Pos2) -> f32 {
        let Some(area) = self.shown.instrument.filter(|_| !studio.jam().is_live()) else {
            return left.x;
        };
        let remaining = studio.clip_remaining();
        let label = remaining.map_or_else(|| "Clip".to_string(), |s| format!("Stop {s}s"));
        let button = Button::new(&label).tag("clip");
        let button = match remaining {
            Some(_) => button.ink(theme::RECORD),
            None => button.opens().open(self.clip_menu),
        };
        let at = beside(left, button.size(ui));
        if button.at(ui, at).clicked() {
            if remaining.is_some() {
                studio.stop_clip();
            } else {
                self.clip_menu = !self.clip_menu;
            }
        }
        if self.clip_menu {
            let choices = [
                Item::new("Record video").detail("MP4 with the mix · up to 15 seconds"),
                Item::new("Silent GIF").detail("Loop the notes · up to 15 seconds"),
            ];
            let result = menu(ui.ctx(), "clip format", at, &choices);
            self.clip_menu = matches!(result, Choice::Open);
            if let Choice::Picked(i) = result {
                studio.start_clip(i == 0, area);
            }
        }
        at.right()
    }

    /// Letters of the computer's keyboard for notes. Beside a panel there is no room for the word.
    fn type_to_play(&mut self, ui: &Ui, studio: &mut Studio, left: Pos2, right: f32) -> f32 {
        if !self.show_keys || self.shown.instrument.is_none() {
            return left.x;
        }
        let on = typed::is_on(ui.ctx());
        let button = Button::new("Type to play").lamp(on);
        let at = beside(left, button.size(ui));
        // What is played stands behind it.
        if at.right() + 160.0 > right {
            return left.x;
        }
        let response = button.at(ui, at).on_hover_text(typed::HINT);
        if response.clicked() {
            typed::switch(ui.ctx(), studio, !on);
        }
        at.right()
    }
}

/// So large, beginning here; `left` is the middle of its height.
fn beside(left: Pos2, size: Vec2) -> Rect {
    Rect::from_min_size(left - vec2(0.0, size.y / 2.0), size)
}

/// The line above the neck stands between the sounds and the instrument, and moves towards what it folds away: two arrows
/// at its right end, or only the one that brings back what is gone. Returns where their room begins, `shown` or not.
fn folds(ui: &Ui, studio: &mut Studio, right: Pos2, shown: bool) -> f32 {
    let mut layout = studio.workspace();
    let mut parts = [
        (Folded::Sounds, "sounds"),
        (Folded::Instrument, "instrument"),
    ];
    if layout.instrument_top {
        parts.reverse();
    }
    let alone = layout.folded != Folded::None;
    // The glyphs end at the margin of the window.
    let last = pos2(right.x - 10.0, right.y);
    let first = last - vec2(if alone { 0.0 } else { size::TOUCH }, 0.0);
    let begin = first.x - size::TOUCH / 2.0;
    if !shown {
        return begin;
    }
    for (i, (part, name)) in parts.into_iter().enumerate() {
        let closed = layout.folded == part;
        if alone && !closed {
            continue;
        }
        // The first part lies above the line.
        let up = (i == 0) != closed;
        let icon = if up {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        };
        let action = if closed { "Show" } else { "Collapse" };
        let at = square(if i == 0 { first } else { last }, size::TOUCH);
        let words = format!("{action} {name}");
        if icon_button(icon, &words)
            .known_as(name)
            .at(ui, at)
            .clicked()
        {
            layout.folded = if closed { Folded::None } else { part };
            studio.place_workspace(layout);
        }
    }
    begin
}

/// How far a string of the neck swings, 0 to 1, for tests.
#[cfg(test)]
pub fn swing(play: &Play, string: u8) -> f32 {
    play.neck.swings().open(string)
}

/// Where a finger plays this fret, for tests.
#[cfg(test)]
pub fn neck_spot(area: Rect, board: bool, fret: u8, string: u8) -> eframe::egui::Pos2 {
    let look = theme::measures_at(area.width());
    neck::spot(
        Layout::new(area, look, false, board).surface,
        look,
        fret,
        string,
    )
}

pub fn armed_track(studio: &Studio) -> Option<&Track> {
    let view = studio.view();
    let mut tracks = view.project.tracks.iter();
    tracks.find(|t| Some(t.id) == view.armed)
}

/// The part of the pedalboard that a slider belongs to, if somebody has switched it off.
fn switched_off(sound: &Patch, slider: usize) -> Option<RemoteCommand> {
    let off = sound.bypass;
    // In the order of `MACRO_NAMES`.
    let (off, command) = match slider {
        1 => (off.amp, RemoteCommand::Stomp3),
        // Without a motion there is nothing to switch on.
        2 => (
            off.motion && sound.motion != MotionKind::None,
            RemoteCommand::Stomp4,
        ),
        3 => (off.space, RemoteCommand::Stomp6),
        4 => (off.echo, RemoteCommand::Stomp5),
        _ => return None,
    };
    off.then_some(command)
}

/// The same six controls for every sound, always here. A number with an arrow leads back to where the sound
/// has it, and "Off" switches a part of the sound on again that a footswitch has switched off.
fn macros(ui: &Ui, rect: Rect, studio: &mut Studio, track: &Track) {
    let step = rect.width() / MACRO_COUNT as f32;
    let usual = original(studio, &track.patch).map(|p| p.macros);
    for (column, i) in studio.workspace().controls.into_iter().enumerate() {
        let name = MACRO_NAMES[i];
        let corner = pos2(rect.left() + step * column as f32 + 1.0, rect.top());
        let slot = Rect::from_min_size(corner, vec2(step - 2.0, rect.height()));
        let mut value = track.patch.macros[i];
        let off = switched_off(&track.patch, i);
        let fader = Fader::column(name).usual(usual.map(|m| m[i]));
        let drag = fader.off(off.is_some()).at(ui, slot, &mut value);
        if drag.changed {
            studio.dispatch(Action::SetMacro {
                track: track.id,
                index: i as u8,
                value,
            });
        }
        if drag.ended {
            studio.dispatch(Action::EndGesture);
        }
        if let Some(command) = off.filter(|_| drag.wake) {
            studio.dispatch(Action::RunRemote { command });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_has_room_at_every_size() {
        let sizes = [
            (1140.0, 660.0),
            (1180.0, 720.0),
            (1366.0, 768.0),
            (1536.0, 864.0),
            (1536.0, 900.0),
            (1920.0, 1200.0),
            // Beside a panel, in a window as wide as the third number.
            (1096.0, 864.0),
            (780.0, 720.0),
            (740.0, 660.0),
        ];
        for (wide, high) in sizes {
            let window = if (1000.0..1140.0).contains(&wide) {
                1536.0
            } else {
                wide
            };
            let look = theme::measures_at(window);
            let area = Rect::from_min_max(pos2(0.0, look.content), pos2(wide, high));
            for (pinned, board) in [(false, false), (true, false), (false, true), (true, true)] {
                let l = Layout::new(area, look, pinned, board);
                let what = format!("{wide} x {high}, {pinned}, {board}");
                assert!(l.name.across.span() >= 480.0, "{what}: {:?}", l.name);
                assert!(
                    l.name.base - 40.0 > l.pin.bottom() - 8.0,
                    "{what}: {:?}",
                    l.name
                );
                assert!(l.surface.height() >= 150.0, "{what}: {:?}", l.surface);
                assert!(l.surface.bottom() < area.bottom(), "{what}");
                if let Some(board) = l.board {
                    assert!(board.height() >= 160.0, "{what}: {board:?}");
                    assert!(board.top() >= l.name.about, "{what}");
                    assert!(board.bottom() <= l.header.top(), "{what}");
                    continue;
                }
                let step = l.macros.width() / 6.0;
                assert!(step >= size::TOUCH, "{what}: {step}");
                assert!(l.macros.height() >= 170.0, "{what}: {:?}", l.macros);
                assert!(l.macros.bottom() <= l.header.top(), "{what}");
                if let Some(shelves) = l.shelves {
                    // The categories and at least a row of names.
                    let least = 2.0 * size::TOUCH;
                    assert!(shelves.height() >= least, "{what}: {shelves:?}");
                    assert!(shelves.right() < l.macros.left(), "{what}");
                }
            }
        }
    }
}
