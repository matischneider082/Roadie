//! Roadie Radio: all its stations, and behind each the sounds that fit, what to do with
//! them, and a drummer.

use super::{
    sounds::Shelf,
    tiles::{self, Met},
    Play,
};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        ai::parts::aloud,
        widgets::{
            balanced, close_button, field, focus_ring, line, line_width,
            paint::{self, lamp, touched},
            scrolling, square, station_mark, Button, Icon, NAME_AIR,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align, Align2, Galley, Rect, Sense, Ui, WidgetInfo,
};
use rh_model::{
    Action, GrooveInfo, Project, RegionId, Station, StationRole, StationSound, Tick, Track,
    TransportState,
};
use std::sync::Arc;

/// Bars of drums where nothing says how many: long enough to jam over for a while.
const BARS: Tick = 32;
/// "Which song?" above the stations, or whose sounds these are.
const TOP: f32 = size::TOUCH;
const TIP: f32 = 48.0;
/// Before somebody waits for music.
const SILENT: &str =
    "Roadie plays no radio. Turn it on in your game, pick the same station here and play along.";
/// The drummer with what it plays.
const DRUMMER: f32 = size::TOUCH;
/// From the top of a sound to the middle of its name, and to the first line about it.
const NAME: f32 = 14.0;
const HINT: f32 = 25.0;

/// The drummer that was added last, for as long as it is there.
#[derive(Clone, Debug, PartialEq)]
pub struct Drummer {
    groove: String,
    region: RegionId,
    bar: Tick,
}

impl Drummer {
    /// Put a drummer with this pattern into the song.
    pub fn add(studio: &mut Studio, groove: &GrooveInfo) -> Option<Self> {
        add_drummer(studio, groove)
    }

    /// It is there and can only be told about.
    pub fn told(&self, ui: &Ui, rect: Rect, state: TransportState) {
        let now = match state {
            TransportState::Stopped => ". Press play.",
            _ => "",
        };
        let about = format!("From bar {}{now}", self.bar + 1);
        tiles::told(ui, rect, Icon::Check, "Drummer added", &about);
    }
}

impl Play {
    /// All stations, or one of them with its sounds. `rect` begins at the text edge.
    pub(super) fn radio(&mut self, ui: &mut Ui, rect: Rect, studio: &mut Studio, track: &Track) {
        let stations = self.stations(studio);
        let Some(at) = self.station_at(&stations, &track.patch.id) else {
            self.shelf = None;
            return;
        };
        let (top, below) = rect.split_top_bottom_at_y(rect.top() + TOP);
        // What can be touched begins before the words.
        let below = below.with_min_x(below.left() - NAME_AIR);
        if self.station_open {
            if whose_sounds(ui, top, &stations[at]) {
                (self.station_open, self.reveal) = (false, true);
                // The list is drawn with the next frame.
                ui.ctx().request_repaint();
            }
            return self.station_sounds(ui, below, studio, track, &stations[at]);
        }
        let wide = (rect.width() * 0.32).clamp(180.0, 264.0);
        if which_song(ui, top.with_max_x(top.left() + wide)) {
            self.search.open();
        }
        let words = top.with_min_x(top.left() + wide + 18.0);
        let font = theme::text(size::SMALL);
        let text = balanced(
            ui.painter(),
            SILENT,
            &font,
            theme::QUIET,
            words.width(),
            Align::LEFT,
        );
        let corner = pos2(words.left(), words.center().y - text.size().y / 2.0);
        ui.painter().galley(corner, text, theme::QUIET);
        aloud(ui, words, "no radio", Role::Label, SILENT);
        if let Some(i) = self.station_list(ui, below, &stations, &track.patch.id, at) {
            (self.station, self.station_open) = (Some(stations[i].id.clone()), true);
            ui.ctx().request_repaint();
        }
    }

    /// The chosen station, or else the first one with the current sound.
    fn station_at(&self, stations: &[Station], sound: &str) -> Option<usize> {
        let chosen = |s: &Station| self.station.as_ref() == Some(&s.id);
        let has = |s: &Station| s.sounds.iter().any(|s| s.preset == sound);
        let at = stations.iter().position(chosen);
        let at = at.or_else(|| stations.iter().position(has));
        at.or((!stations.is_empty()).then_some(0))
    }

    /// The part the current sound plays, while its station is open.
    pub(super) fn part(&self, studio: &Studio, track: &Track) -> Option<String> {
        if self.shelf != Some(Shelf::Radio) {
            return None;
        }
        let stations = self.stations(studio);
        let station = &stations[self.station_at(&stations, &track.patch.id)?];
        let mut sounds = station.sounds.iter();
        sounds.find(|s| s.preset == track.patch.id).map(part)
    }

    /// The drummer that was added last, if it has this pattern and is still in the song.
    pub(super) fn drummer_there(&self, studio: &Studio, groove: &GrooveInfo) -> Option<&Drummer> {
        let last = self.drummer.as_ref().filter(|d| d.groove == groove.id)?;
        is_there(&studio.view().project, last.region).then_some(last)
    }

    /// The stations beside and below each other, with a lamp where the current sound is from. Returns the one that was
    /// tapped.
    fn station_list(
        &self,
        ui: &mut Ui,
        rect: Rect,
        stations: &[Station],
        sound: &str,
        at: usize,
    ) -> Option<usize> {
        let plays = |s: &Station| s.sounds.iter().any(|s| s.preset == sound);
        // Two stations can have the same sound. Then it is the one that was chosen.
        let on = Some(at).filter(|at| plays(&stations[*at]));
        let on = on.or_else(|| stations.iter().position(plays));
        let at = on.unwrap_or(at);
        let across = if rect.width() < 700.0 { 2 } else { 3 };
        let rows = stations.len().div_ceil(across);
        let seen = ((rect.height() + 0.5) / size::TOUCH).floor().max(1.0);
        let high = (rect.height() / seen.min(rows as f32)).clamp(size::TOUCH, 56.0);
        // The bar for scrolling needs a little room.
        let step = (rect.width() - 8.0) / across as f32;
        // Whole rows, with the one before the current station where there is one.
        let last = (rows as f32 - seen).max(0.0);
        let first = ((at / across) as f32 - 1.0).clamp(0.0, last);
        let reveal = self.reveal;
        let mut picked = None;
        scrolling(ui, rect, "stations", rows as f32 * high, |ui, area| {
            if reveal {
                let top = pos2(area.left(), area.top() + first * high);
                let row = Rect::from_min_size(top, vec2(area.width(), high));
                ui.scroll_to_rect(row, Some(Align::Min));
            }
            for (i, station) in stations.iter().enumerate() {
                let corner = vec2((i % across) as f32 * step, (i / across) as f32 * high);
                let tile = Rect::from_min_size(area.min + corner, vec2(step - 2.0, high));
                if station_tile(ui, tile, station, on == Some(i)) {
                    picked = Some(i);
                }
            }
        });
        picked
    }

    fn station_sounds(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        studio: &mut Studio,
        track: &Track,
        station: &Station,
    ) {
        // The strip with the pinned song has a drummer already, and two would play against each other.
        let pinned = self.pinned.as_ref().and_then(|p| p.song.groove.as_ref());
        let groove = station.groove.as_ref().filter(|_| pinned.is_none());
        let groove = groove.and_then(|id| {
            let mut all = studio.catalog().grooves.iter();
            all.find(|g| g.id == *id).cloned()
        });
        let inside = Cells::wide(rect) - NAME_AIR - 6.0;
        // The part that a sound takes stands beside its name, or before the hint where a name needs all of its line.
        let beside = station.sounds.iter().all(|s| {
            let name = name_of(studio, &s.preset).unwrap_or_default();
            let name = line_width(ui.painter(), name, &theme::medium(size::VIEW));
            let role = line_width(ui.painter(), role(s.role), &theme::text(size::SMALL));
            name + 12.0 + role <= inside
        });
        let hints: Vec<Arc<Galley>> = station
            .sounds
            .iter()
            .map(|s| {
                let words = if beside { s.hint.clone() } else { part(s) };
                let font = theme::text(size::SMALL);
                balanced(
                    ui.painter(),
                    &words,
                    &font,
                    theme::QUIET,
                    inside,
                    Align::LEFT,
                )
            })
            .collect();
        let mut highs: Vec<f32> = hints.iter().map(|h| HINT + h.size().y + 2.0).collect();
        highs.extend(groove.is_some().then_some(DRUMMER));
        let cells = Cells::new(rect, &highs);
        // Only where fast response keeps the game from being heard.
        let silent = studio.fast_response() && studio.fast_response_silences_others();
        let fast = self.pretend.fast || silent;
        let tip = if fast && !self.knows_silence {
            TIP + size::GAP
        } else {
            0.0
        };
        let (mut met, mut drummer, mut answer) = (Met::default(), false, None);
        let tag = ("station", &station.id);
        let height = cells.height() + tip;
        scrolling(ui, rect, tag, height, |ui, area| {
            if tip > 0.0 {
                answer = tip_about_silence(ui, area.with_max_y(area.top() + TIP));
            }
            let area = area.with_min_y(area.top() + tip);
            for (i, sound) in station.sounds.iter().enumerate() {
                let tile = cells.at(area, i);
                let on = sound.preset == track.patch.id;
                let about = (beside.then_some(sound.role), hints[i].clone());
                sound_cell(ui, tile, studio, sound, about, on, &mut met);
            }
            if let Some(groove) = &groove {
                let tile = cells.at(area, station.sounds.len());
                if let Some(there) = self.drummer_there(studio, groove) {
                    there.told(ui, tile, studio.status().state);
                } else {
                    let about = format!("{}, {:.0} bpm", groove.name, groove.tempo);
                    let add = (Icon::Drum, "Add drummer");
                    drummer = tiles::action_tile(ui, tile, add.0, add.1, &about, true).clicked();
                }
            }
        });
        self.looks = met.looks;
        if let Some(id) = met.picked {
            self.station = Some(station.id.clone());
            self.choose(studio, track, id);
        }
        if let (true, Some(groove)) = (drummer, groove) {
            self.drummer = add_drummer(studio, &groove);
        }
        if let Some(turn_off) = answer {
            self.knows_silence = true;
            if turn_off {
                studio.set_fast_response(false);
            }
        }
    }
}

/// Two cells in a row, each row as high as the longer of its two hints.
struct Cells {
    wide: f32,
    /// Where each row begins, and how high it is.
    rows: Vec<(f32, f32)>,
}

impl Cells {
    /// Between two rows, and between the two cells in one.
    const GAP: f32 = 3.0;

    fn wide(room: Rect) -> f32 {
        // The bar for scrolling needs a little room.
        (room.width() - 8.0 - Self::GAP) / 2.0
    }

    /// `highs` is how high each of them has to be.
    fn new(room: Rect, highs: &[f32]) -> Self {
        let mut top = 0.0;
        let row = |pair: &[f32]| {
            let high = pair.iter().copied().fold(size::TOUCH, f32::max);
            let row = (top, high);
            top += high + Self::GAP;
            row
        };
        Self {
            wide: Self::wide(room),
            rows: highs.chunks(2).map(row).collect(),
        }
    }

    fn height(&self) -> f32 {
        self.rows.last().map_or(0.0, |(top, high)| top + high)
    }

    fn at(&self, area: Rect, i: usize) -> Rect {
        let (top, high) = self.rows[i / 2];
        let left = (i % 2) as f32 * (self.wide + Self::GAP);
        Rect::from_min_size(area.min + vec2(left, top), vec2(self.wide, high))
    }
}

/// The way back to all stations, and the one whose sounds stand below.
fn whose_sounds(ui: &Ui, rect: Rect, station: &Station) -> bool {
    let back = Button::new("All stations").icon(Icon::ChevronLeft);
    let size = back.size(ui);
    let corner = pos2(rect.left() - Button::AIR, rect.center().y - size.y / 2.0);
    let at = Rect::from_min_size(corner, size);
    let back = back.at(ui, at).clicked();
    let painter = ui.painter();
    let y = rect.center().y;
    let mark = pos2(at.right() + 24.0, y);
    station_mark(painter, square(mark, 32.0), &station.id, false);
    let (from, font) = (Align2::LEFT_CENTER, theme::medium(size::VIEW));
    let name = pos2(mark.x + 26.0, y);
    let room = rect.right() - name.x;
    let name = line(
        painter,
        name,
        from,
        &station.name,
        &font,
        theme::IVORY,
        room,
    );
    aloud(ui, name, "station", Role::Heading, &station.name);
    // On the same line of writing as the name.
    let music = pos2(name.right() + 16.0, y + 1.5);
    let room = rect.right() - music.x;
    if room > 60.0 {
        let font = theme::text(size::SMALL);
        line(
            painter,
            music,
            from,
            &station.music,
            &font,
            theme::QUIET,
            room,
        );
    }
    back
}

/// Leads to the sounds of a station.
fn station_tile(ui: &Ui, rect: Rect, station: &Station, on: bool) -> bool {
    let response = ui.interact(
        rect,
        ui.unique_id().with(("station", &station.id)),
        Sense::click(),
    );
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, &station.name));
    tiles::about(ui, &response, &station.music);
    if ui.is_rect_visible(rect) {
        touched(ui, rect, &response);
        if response.has_focus() {
            focus_ring(ui, rect);
        }
        let painter = ui.painter();
        let y = rect.center().y;
        if on {
            lamp(painter, pos2(rect.left() + NAME_AIR - 13.0, y), true, 1.0);
        }
        let mark = pos2(rect.left() + NAME_AIR + 16.0, y);
        station_mark(painter, square(mark, 32.0), &station.id, false);
        let text = rect.with_min_x(mark.x + 26.0 - NAME_AIR);
        let ink = if on { theme::IVORY } else { theme::CHOICE };
        tiles::two_lines(ui, text, &station.name, &station.music, ink, None);
    }
    response.clicked()
}

/// Leads to the search. It looks like the field that opens, so that nobody has to look for it.
fn which_song(ui: &Ui, rect: Rect) -> bool {
    let response = ui.interact(rect, ui.unique_id().with("which song"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Which song?"));
    let painter = ui.painter();
    field(ui, rect, response.has_focus());
    touched(ui, rect, &response);
    let y = rect.center().y;
    let at = pos2(rect.left() + 23.0, y);
    Icon::Search.paint(painter, square(at, 22.0), theme::QUIET);
    let left = rect.left() + 42.0;
    let font = theme::text(size::LABEL);
    let room = rect.right() - left - 8.0;
    let at = pos2(left, y);
    line(
        painter,
        at,
        Align2::LEFT_CENTER,
        "Which song?",
        &font,
        theme::QUIET,
        room,
    );
    response.clicked()
}

pub(super) fn role(role: StationRole) -> &'static str {
    match role {
        StationRole::Chords => "Chords",
        StationRole::Lead => "Lead",
        StationRole::Bass => "Bass",
    }
}

/// "Bass: octaves on the low strings".
fn part(sound: &StationSound) -> String {
    match lower(&sound.hint) {
        hint if hint.is_empty() => role(sound.role).into(),
        hint => format!("{}: {hint}", role(sound.role)),
    }
}

/// For the middle of a sentence.
pub(super) fn lower(hint: &str) -> String {
    let mut letters = hint.trim().chars();
    let first = letters.next().map(|c| c.to_lowercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

fn name_of<'a>(studio: &'a Studio, preset: &str) -> Option<&'a str> {
    let mut patches = studio.catalog().patches.iter();
    patches.find(|p| p.id == preset).map(|p| p.name.as_str())
}

fn sound_cell(
    ui: &Ui,
    rect: Rect,
    studio: &Studio,
    sound: &StationSound,
    (role_beside, hint): (Option<StationRole>, Arc<Galley>),
    on: bool,
    met: &mut Met,
) {
    let mut patches = studio.catalog().patches.iter();
    let Some(patch) = patches.find(|p| p.id == sound.preset) else {
        return;
    };
    let id = ui.unique_id().with(("station sound", &sound.preset));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, &patch.name));
    tiles::about(ui, &response, &part(sound));
    met.with(patch, &response, on);
    touched(ui, rect, &response);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    // The name, at the end of its line the part it takes, and below what to do.
    let painter = ui.painter();
    let inner = rect
        .with_min_x(rect.left() + NAME_AIR)
        .with_max_x(rect.right() - 6.0);
    let (font, ink) = if on {
        (theme::medium(size::VIEW), theme::IVORY)
    } else {
        (theme::text(size::VIEW), theme::CHOICE)
    };
    let small = theme::text(size::SMALL);
    let y = rect.top() + NAME;
    if on {
        lamp(painter, pos2(inner.left() - 13.0, y), true, 1.0);
    }
    let role = role_beside.map_or("", role);
    let end = pos2(inner.right(), y + 1.0);
    let role = line(
        painter,
        end,
        Align2::RIGHT_CENTER,
        role,
        &small,
        theme::QUIET,
        80.0,
    );
    let room = role.left() - inner.left() - 10.0;
    let at = pos2(inner.left(), y);
    line(
        painter,
        at,
        Align2::LEFT_CENTER,
        &patch.name,
        &font,
        ink,
        room,
    );
    let below = pos2(inner.left(), rect.top() + HINT);
    painter.galley(below, hint, theme::QUIET);
    if super::sounds::is_loading(studio, patch) {
        paint::progress(ui, inner.x_range(), rect.bottom() - 4.0);
    }
}

fn is_there(project: &Project, region: RegionId) -> bool {
    let mut regions = project.tracks.iter().flat_map(|t| &t.regions);
    regions.any(|r| r.id == region)
}

/// Where the drummer starts and for how many bars: the cycle if it is on. Otherwise from the bar the
/// playhead is in, so that a running song has drums at once, to the end of the song.
fn place(project: &Project, tick: f64) -> (Tick, u16) {
    let bar = project.time_sig.bar_ticks();
    let regions = project.tracks.iter().flat_map(|t| &t.regions);
    let song = regions.map(|r| r.start + r.len).max().unwrap_or(0);
    let (start, end) = if project.cycle.on {
        (project.cycle.start, project.cycle.end)
    } else {
        ((tick.max(0.0) as Tick) / bar * bar, song)
    };
    let bars = (end - start + bar - 1).div_euclid(bar);
    let bars = if bars > 0 { bars } else { BARS };
    (start, bars.min(Tick::from(u16::MAX)) as u16)
}

fn add_drummer(studio: &mut Studio, groove: &GrooveInfo) -> Option<Drummer> {
    let project = &studio.view().project;
    let (start, bars) = place(project, studio.status().tick);
    let next_id = project.next_id;
    let empty = project.tracks.iter().all(|t| t.regions.is_empty());
    if empty && project.tempo != groove.tempo {
        // Nothing in the song could suffer, and the pattern was written for this tempo.
        studio.dispatch(Action::SetTempo { bpm: groove.tempo });
        studio.dispatch(Action::EndGesture);
    }
    studio.dispatch(Action::AddGroove {
        groove: groove.id.clone(),
        start,
        bars,
    });
    studio.dispatch(Action::EndGesture);
    let project = &studio.view().project;
    let mut regions = project.tracks.iter().flat_map(|t| &t.regions);
    let region = regions.find(|r| r.id >= next_id)?.id;
    Some(Drummer {
        groove: groove.id.clone(),
        region,
        bar: start / project.time_sig.bar_ticks(),
    })
}

/// While the sound device belongs to this app alone, a game on the same computer is silent. Returns
/// whether to change that, once there is an answer. The game may as well run on something else.
fn tip_about_silence(ui: &Ui, rect: Rect) -> Option<bool> {
    let close = rect.with_min_x(rect.right() - size::TOUCH);
    let button = Rect::from_min_max(pos2(close.left() - 112.0, rect.top()), close.left_bottom());
    let off = Button::new("Turn it off").says("Turn Fast response off");
    let off = off.at(ui, button).clicked();
    let keep = close_button(ui, close);
    let words = "Fast response is on, so a game on this computer cannot be heard.";
    let room = button.left() - rect.left() - 16.0;
    let text = ui
        .painter()
        .layout(words.into(), theme::text(15.0), theme::QUIET, room);
    let at = pos2(rect.left(), rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, theme::QUIET);
    (off || keep).then_some(off)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_model::{Cycle, Template};

    #[test]
    fn a_drummer_starts_where_the_music_is() {
        let new = |template| {
            let mut session = rh_session::Session::new();
            let _ = session.dispatch(Action::NewProject { template });
            let mut project = session.view().project.clone();
            project.cycle.on = false;
            project
        };
        let mut project = new(Template::Empty);
        let bar = project.time_sig.bar_ticks();
        assert_eq!(place(&project, 0.0), (0, 32), "an empty song: time to jam");
        assert_eq!(place(&project, bar as f64 * 2.6), (2 * bar, 32));
        assert_eq!(place(&project, -4.0), (0, 32));
        let song = new(Template::SlowSoul);
        let regions = song.tracks.iter().flat_map(|t| &t.regions);
        let bars = regions.map(|r| r.start + r.len).max().unwrap() / bar;
        assert!(bars > 3);
        assert_eq!(place(&song, bar as f64 * 2.0), (2 * bar, bars as u16 - 2));
        assert_eq!(place(&song, (bars * bar) as f64), (bars * bar, 32));
        project.cycle = Cycle {
            on: true,
            start: 4 * bar,
            end: 8 * bar,
        };
        assert_eq!(place(&project, 0.0), (4 * bar, 4), "the cycle comes first");
    }

    #[test]
    fn cells_stand_apart_and_never_get_too_small() {
        // Three sounds and their drummer, two of them with a hint that needs two lines, on the smallest screen.
        let small = Rect::from_min_size(pos2(0.0, 0.0), vec2(405.0, 142.0));
        let cells = Cells::new(small, &[65.0, 47.0, 65.0, DRUMMER]);
        assert!(cells.height() <= 142.0, "all of it in view");
        for (wide, count) in [(405.0, 2), (540.0, 4), (640.0, 5)] {
            let room = Rect::from_min_size(pos2(10.0, 20.0), vec2(wide, 180.0));
            let cells = Cells::new(room, &vec![40.0; count]);
            for i in 0..count {
                let cell = cells.at(room, i);
                assert!(cell.width() >= 180.0 && cell.height() >= size::TOUCH);
                assert!(cell.right() <= room.right());
                assert!(cell.bottom() <= room.top() + cells.height() + 0.01);
                for other in i + 1..count {
                    assert!(!cell.intersects(cells.at(room, other)));
                }
            }
        }
    }
}
