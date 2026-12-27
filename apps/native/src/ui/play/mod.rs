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
//! "Sounds | Pedalboard" stands in the second line of the frame. The search for a song takes the
//! place of everything above the neck.

mod keyboard;
mod learn;
mod mine;
mod neck;
mod radio;
mod search;
mod songs;
mod sounds;
mod tiles;

use super::{
    board::Board,
    frame::{no_track, Shell, Surface},
    widgets::{icon_button, line, menu, square, Button, Choice, Fader, Icon, Item, Places},
};
use crate::{
    files::{Folded, Workspace},
    studio::{GuitarLink, Studio},
    theme::{self, size, Measures},
};
use eframe::egui::{pos2, vec2, Align2, Rangef, Rect, Ui};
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
    drummer: Option<radio::Drummer>,
    radio_preview: bool,
    /// The songs with the sounds that are here, once they were needed.
    songs: OnceCell<Rc<songs::List>>,
    pub search: songs::Search,
    /// The song above the name of the sound.
    pub pinned: Option<Pinned>,
    /// The sounds of its parts, as the session was told last.
    row: Vec<String>,
    pub board: Board,
    /// What a footswitch has just changed, and when, for as long as the board is not in sight.
    pressed: Option<(String, f64)>,
    /// The same for the frame to tell, because the name of the sound is not in sight either.
    news: Option<String>,
    /// What was on the screen in the last frame.
    shown: Shown,
    /// The player knows that Fast response silences the game.
    knows_silence: bool,
    /// A menu or a question about one of the player's own sounds.
    open: Option<mine::Open>,
    /// The sound that was deleted last and its place, to put it back.
    deleted: Option<(Patch, usize)>,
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

/// For so many seconds it says under the name what a footswitch has changed.
const SAID: f64 = 2.2;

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

impl Layout {
    /// Every window is wider than this, so a narrower view stands beside a panel.
    const NARROWEST: f32 = 1130.0;
    /// The numbers of the frets, under the neck, and from the top of the neck to the middle of the line above it. In a
    /// large window, and in a small one.
    const NUMBERS: [f32; 2] = [36.0, 24.0];
    const HEADER: [f32; 2] = [36.0, 28.0];

    fn new(area: Rect, look: &'static Measures, pinned: bool, board: bool) -> Self {
        let wide = look.wide;
        let board = board && has_room_for_the_board(area.width());
        let pick = |a: f32, b: f32| if wide { a } else { b };
        // The song or the board take some of their room from the neck.
        let pitch = if board || pinned {
            look.pitch_low
        } else {
            look.pitch
        };
        let beside_panel = area.width() < Self::NARROWEST;
        // In a low window the neck gets lower, so that what is above it can still be read and hit.
        let keeps = match (pinned, beside_panel) {
            (true, true) => 388.0,
            (true, _) => 374.0,
            (_, true) => 364.0,
            _ if board => 360.0,
            _ => 320.0,
        };
        let bottom = area.bottom() - pick(Self::NUMBERS[0], Self::NUMBERS[1]);
        let lowest = 150.0;
        let high = (pitch * 6.0).min((area.height() - keeps).max(lowest));
        let surface = area.with_min_y(bottom - high).with_max_y(bottom);
        let middle = surface.top() - pick(Self::HEADER[0], Self::HEADER[1]);
        let header = Rect::from_min_max(
            pos2(area.left() + look.left, middle - size::TOUCH / 2.0),
            pos2(area.right() - look.right, middle + size::TOUCH / 2.0),
        );
        let above = header.with_min_y(area.top()).with_max_y(header.top());

        // What is left over goes above the name first, or above the song.
        let nominal = pick(378.0, 304.0);
        // The name stays where it is when the board takes the place of the sounds.
        let gained = if board && !pinned {
            (look.pitch - pitch) * 6.0
        } else {
            0.0
        };
        let spare = ((above.height() - gained - nominal) * 0.35).clamp(0.0, 24.0);
        let (pin, spare) = if pinned {
            let top = above.top() + spare.min(10.0);
            let high = pick(52.0, 48.0);
            (
                above.with_min_y(top).with_max_y(top + high),
                spare - spare.min(10.0),
            )
        } else {
            (above.with_max_y(above.top()), spare)
        };
        let base = pin.bottom() + spare + if pinned { 60.0 } else { 64.0 };
        let track_beside = pinned && !wide;
        let split = area.left() + look.column(area.width());
        let right = if beside_panel {
            above.right()
        } else {
            split - pick(60.0, 48.0)
        };
        let name = Name {
            across: Rangef::new(above.left(), right),
            base,
            arrows: base - 28.0,
            // Clear of the longest letters above it.
            about: base + if track_beside { 13.0 } else { 28.0 },
            track_beside,
        };
        let after = match (track_beside, wide) {
            (true, _) => name.about + 17.0,
            (_, true) => name.about + 28.0,
            (_, false) => name.about + 24.0,
        };
        let below = above.with_min_y(after);
        let columns = |left: f32, right: f32, top: f32| {
            let last = header.top() - pick(4.0, 0.0);
            Rect::from_min_max(pos2(left, top), pos2(right, last))
        };
        Self {
            look,
            above,
            pin,
            name,
            shelves: (!beside_panel).then(|| below.with_max_x(right)),
            macros: if beside_panel {
                columns(above.left() - 16.0, above.right() + 16.0, after)
            } else {
                let top = pin.bottom() + pick(8.0, 6.0);
                columns(split - 8.0, above.right() + 8.0, top)
            },
            board: board.then(|| below.with_max_x(above.right())),
            header,
            surface,
        }
    }
}

impl Layout {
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

impl Play {
    pub fn show(&mut self, ui: &mut Ui, studio: &mut Studio, shell: &Shell, link: &GuitarLink) {
        self.follow_armed(studio);
        let look = theme::measures(ui.ctx());
        let armed = armed_track(studio).cloned();
        let waiting = studio.status().state == TransportState::Waiting;
        let there = armed.is_some() && !waiting;
        let search = there && self.search.open;
        let learning = self.learning && there && !search;
        if (!there || learning || search) && self.radio_preview {
            songs::stop_preview(studio);
            self.radio_preview = false;
        }
        let board = there && !search && !learning && shell.board.get();
        let mut layout = Layout::new(ui.max_rect(), look, self.pinned.is_some(), board);
        let normal = there && !search && !learning;
        let workspace = if normal {
            studio.workspace()
        } else {
            Workspace::default()
        };
        let instrument = layout.place(ui.max_rect(), workspace);
        if learning {
            self.learn.layout(&mut layout);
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
        self.tell_pressed(ui, studio, there && !search);
        match &armed {
            _ if waiting => Shell::waiting(ui, ui.max_rect().with_max_y(layout.above.bottom())),
            Some(track) if self.search.open => self.search(ui, layout.above, studio, shell, track),
            Some(_) if learning => self.learn.show(ui, layout.above, layout.surface, studio),
            Some(track) => {
                self.pinned(ui, layout.pin, studio, track);
                self.name(ui, &layout, studio, shell, track);
                if folded == Folded::Sounds {
                    // The patch selector stays live above the expanded instrument.
                } else if let Some(board) = layout.board {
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
        self.tell_pedals(studio, armed.as_ref());
        self.header(ui, &layout, studio, shell, link);
        if learning || folded == Folded::Instrument {
            self.neck.release(studio);
            self.keyboard.release(studio);
        } else if self.show_keys {
            self.neck.release(studio);
            // Like the neck, they run from one edge to the other.
            let keys = instrument;
            self.keyboard.show(ui, keys, studio);
        } else {
            self.keyboard.release(studio);
            self.neck.show(ui, layout.surface, studio);
        }
    }

    /// Say what a footswitch has changed: the board shows it, otherwise it stands under the name of the sound, and
    /// where that is not in sight either it is a message.
    fn tell_pressed(&mut self, ui: &Ui, studio: &Studio, named: bool) {
        let now = ui.input(|i| i.time);
        let words = self.listen(studio, now).filter(|_| !self.shown.board);
        if words.is_some() && !named {
            self.news = words;
        } else if let Some(words) = words {
            self.pressed = Some((words, now));
            ui.ctx().request_repaint_after_secs(SAID as f32);
        }
        let shown = self.shown.board;
        self.pressed.take_if(|(_, at)| shown || now - *at >= SAID);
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
        studio.stop_clip();
        self.clip_menu = false;
        if self.radio_preview {
            songs::stop_preview(studio);
            self.radio_preview = false;
        }
        self.learn.stop(studio);
        self.neck.release(studio);
        self.keyboard.release(studio);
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
        let on = if self.learning {
            2
        } else {
            usize::from(self.show_keys)
        };
        let ways = Places::new("surface", &["Neck", "Keys", "Learn"], on).gap(look.words - 2.0);
        let mut left = rect.left() + ways.width(ui);
        if let Some(i) = ways.at(ui, rect.left_center()) {
            self.show_keys = i == 1;
            self.learning = i == 2;
            if !self.learning {
                self.learn.stop(studio);
            }
        }
        if !self.learning && !self.search.open && armed_track(studio).is_some() {
            let at = square(pos2(left + 40.0, rect.center().y), size::TOUCH);
            fold(ui, studio, Folded::Instrument, at);
            left = at.right();
            if let Some(area) = self.shown.instrument.filter(|_| !studio.jam().is_live()) {
                let remaining = studio.clip_remaining();
                let label = remaining.map_or_else(|| "Clip".to_string(), |s| format!("Stop {s}s"));
                let button = Button::new(&label).tag("clip").ink(if remaining.is_some() {
                    theme::RECORD
                } else {
                    theme::IVORY
                });
                let at = Rect::from_min_size(pos2(left, rect.top()), button.size(ui));
                left = at.right();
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
            }
        }
        let mut right = rect.right();
        if self.show_keys {
            right = self.keyboard.octave(ui, rect) - 16.0;
        }
        if shell.talks_above_the_neck() {
            return;
        }
        let painter = ui.painter();
        let (name, fresh) = shell.heard.show(ui.ctx());
        let at = ui.max_rect().left() + look.column(ui.max_rect().width());
        let at = at.min(right - 150.0);
        let mut free = right;
        if !name.is_empty() {
            let ink = if fresh { theme::IVORY } else { theme::QUIET };
            let from = Align2::LEFT_CENTER;
            let font = theme::sounding(look.chord);
            let middle = pos2(at, rect.center().y);
            let chord = line(painter, middle, from, name, &font, ink, right - at);
            // The single notes stand on the same line as the chord.
            let base = rect.center().y + (look.chord - look.about) * 0.35;
            let after = pos2(chord.right() + 18.0, base);
            let font = theme::text(size::LABEL);
            let notes = shell.heard.notes();
            line(
                painter,
                after,
                from,
                notes,
                &font,
                theme::QUIET,
                right - after.x,
            );
            free = at;
        }
        left += look.words + 32.0;
        let surface = if self.show_keys {
            Surface::Keys
        } else {
            Surface::Neck
        };
        let at = pos2(left, rect.center().y);
        shell.guitar_state(ui, at, free - left - 24.0, studio, link, surface);
    }
}

fn fold(ui: &Ui, studio: &mut Studio, panel: Folded, rect: Rect) {
    let mut layout = studio.workspace();
    let closed = layout.folded == panel;
    let icon = if closed {
        Icon::ChevronDown
    } else {
        Icon::ChevronUp
    };
    let what = if panel == Folded::Sounds {
        "sounds"
    } else {
        "instrument"
    };
    let action = if closed { "Show" } else { "Collapse" };
    if icon_button(icon, &format!("{action} {what}"))
        .at(ui, rect)
        .clicked()
    {
        layout.folded = if closed { Folded::None } else { panel };
        studio.place_workspace(layout);
    }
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
