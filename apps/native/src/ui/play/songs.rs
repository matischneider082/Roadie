//! "Which song?": the songs that can be played along with, the search for one or for a sound, and the song that is pinned
//! above the sound.

use super::{
    radio::{role, Drummer},
    search::{Index, MOST_RESULTS},
    sounds::{is_loading, CATEGORIES},
    tiles::{self, Sign},
    Play,
};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        ai::parts::aloud,
        frame::Shell,
        keys,
        widgets::{
            balanced, focus_ring, icon_button, line, line_width,
            paint::{self, across, lamp},
            scrolling, square, touched, Button, Icon, Places, NAME_AIR,
        },
    },
};
use eframe::egui::{
    accesskit::Role,
    pos2,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat, TextWrapping},
    vec2, Align, Align2, Event, Frame, Id, Key, Margin, Modifiers, Painter, Pos2, Rect, Response,
    RichText, Sense, TextEdit, Ui, WidgetInfo,
};
use rh_model::TransportState;
use rh_model::{Action, Catalog, Category, GrooveInfo, Patch, SongTone, Station, Track};
use std::{fmt::Write, rc::Rc};

fn recording_url(song: &Song) -> String {
    let mut url = String::from("https://music.youtube.com/search?q=");
    for byte in format!("{} {}", song.artist, song.title).bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            url.push(char::from(byte));
        } else {
            write!(url, "%{byte:02X}").unwrap();
        }
    }
    url
}

pub(super) fn stop_preview(studio: &mut Studio) {
    studio.stop_demo();
    studio.dispatch(Action::PreviewGroove { groove: None });
}

fn preview(studio: &mut Studio, song: &Song) {
    if studio.status().state != TransportState::Stopped || studio.view().tuner {
        return;
    }
    let groove = song.groove.as_ref().map(|g| g.id.clone());
    studio.dispatch(Action::PreviewGroove { groove });
    studio.play_demo();
}

/// Of what is typed, in characters.
const LONGEST: usize = 80;
/// One result. High enough for a finger, low enough for many of them.
const ROW: f32 = 56.0;
/// Of the field with its buttons.
const FIELD: f32 = 56.0;
/// The line under the field: songs or sounds.
const HALVES: f32 = size::TOUCH;
const DRUMMING: &str = "This is the drummer. Choose another track to play a part.";

#[derive(Debug, PartialEq)]
pub struct Part {
    pub preset: String,
    /// "Bass"; with a number where a song has two of a kind.
    pub name: String,
    /// What to do with it, in a few words.
    pub hint: String,
}

#[derive(Debug, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    /// Id of the station that plays it, if one does.
    pub station: Option<String>,
    /// Best first, at least one.
    pub parts: Vec<Part>,
    pub groove: Option<GrooveInfo>,
}

impl Song {
    /// "Bass, Lead": every kind of part once.
    fn kinds(&self) -> String {
        let mut kinds: Vec<&str> = vec![];
        for part in &self.parts {
            let kind = part.name.split(' ').next().unwrap_or_default();
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        kinds.join(", ")
    }
}

/// The songs without parts whose sound does not exist, and without songs that have none left.
pub fn playable(songs: &[SongTone], catalog: &Catalog) -> Vec<Rc<Song>> {
    let here = |id: &str| catalog.patches.iter().any(|p| p.id == id);
    let groove = |song: &SongTone| {
        let on = |s: &&Station| song.station.as_ref() == Some(&s.id);
        let station = catalog.stations.iter().find(on);
        let of_station = station.and_then(|s| s.groove.as_ref());
        let id = song.groove.as_ref().or(of_station)?;
        catalog.grooves.iter().find(|g| g.id == *id).cloned()
    };
    let song = |song: &SongTone| {
        let there: Vec<_> = song.parts.iter().filter(|p| here(&p.preset)).collect();
        let part = |(i, part): (usize, &&rh_model::StationSound)| {
            let alike = |parts: &[&rh_model::StationSound]| {
                parts.iter().filter(|p| p.role == part.role).count()
            };
            let name = role(part.role);
            let name = match alike(&there) {
                1 => name.into(),
                _ => format!("{name} {}", alike(&there[..=i])),
            };
            Part {
                preset: part.tone.as_ref().unwrap_or(&part.preset).clone(),
                name,
                hint: part.hint.clone(),
            }
        };
        let parts: Vec<Part> = there.iter().enumerate().map(part).collect();
        (!parts.is_empty()).then(|| {
            Rc::new(Song {
                title: song.title.clone(),
                artist: song.artist.clone(),
                station: song.station.clone(),
                parts,
                groove: groove(song),
            })
        })
    };
    songs.iter().filter_map(song).collect()
}

/// The song being played along with. It belongs to the screen, not to the song file.
#[derive(Clone, Debug)]
pub struct Pinned {
    pub song: Rc<Song>,
    /// The part that was chosen last.
    pub part: usize,
}

impl Pinned {
    /// The part that is on the track, or none when another sound has been put there since.
    pub fn current(&self, sound: &str) -> Option<usize> {
        let parts = &self.song.parts;
        if parts.get(self.part).is_some_and(|p| p.preset == sound) {
            return Some(self.part);
        }
        parts.iter().position(|p| p.preset == sound)
    }

    /// Where the arrows lead: round and round the parts, and back to the last one from any other sound.
    pub fn after(&self, sound: &str, step: i32) -> usize {
        let count = self.song.parts.len() as i32;
        match self.current(sound) {
            Some(at) => (at as i32 + step).rem_euclid(count) as usize,
            None => self.part,
        }
    }

    /// Songs with a single part leave the arrows to all the sounds.
    pub fn has_steps(&self) -> bool {
        self.song.parts.len() > 1
    }
}

/// The songs, ready to be searched.
pub struct List {
    songs: Vec<Rc<Song>>,
    index: Index,
}

/// One's own sounds and then all others, ready to be searched by name, by what they are good for and by their shelf.
struct Sounds {
    /// Id and name of each of one's own, as they were when this was made.
    mine: Vec<[String; 2]>,
    index: Index,
}

impl Sounds {
    fn new(studio: &Studio) -> Self {
        let mine = &studio.view().my_sounds;
        let words: Vec<String> = all_sounds(studio)
            .iter()
            .map(|p| format!("{} {}", p.blurb, shelf_of(studio, p)))
            .collect();
        let names = all_sounds(studio).into_iter().map(|p| p.name.as_str());
        Self {
            mine: mine
                .iter()
                .map(|p| [p.id.clone(), p.name.clone()])
                .collect(),
            index: Index::new(names.zip(words.iter().map(String::as_str))),
        }
    }

    fn is_of(&self, studio: &Studio) -> bool {
        let mine = &studio.view().my_sounds;
        let same = |(then, now): (&[String; 2], &Patch)| then[0] == now.id && then[1] == now.name;
        self.mine.len() == mine.len() && self.mine.iter().zip(mine).all(same)
    }
}

/// In the order of [`Sounds`].
fn all_sounds(studio: &Studio) -> Vec<&Patch> {
    let mine = studio.view().my_sounds.iter();
    mine.chain(&studio.catalog().patches).collect()
}

fn shelf_of(studio: &Studio, patch: &Patch) -> &'static str {
    if studio.view().my_sounds.iter().any(|p| p.id == patch.id) {
        return "My sounds";
    }
    let mut all = CATEGORIES.iter();
    let shelf = all.find(|(category, _)| *category == patch.category);
    shelf.map_or("", |(_, name)| name)
}

/// What is looked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Half {
    #[default]
    Songs,
    Sounds,
}

/// The search. It takes the place of everything above the neck, because Windows' keyboard covers the rest.
#[derive(Default)]
pub struct Search {
    pub open: bool,
    /// Kept for the next time.
    pub typed: String,
    half: Half,
    /// For which text, and the places in the lists of the songs and the sounds that fit it.
    found: (String, [Vec<usize>; 2]),
    sounds: Option<Sounds>,
    /// The result that Enter takes. Before anything is typed there is none, until an arrow goes to one.
    at: Option<usize>,
    /// How many results there were in the last frame, and how many of them beside each other.
    shown: usize,
    columns: usize,
    /// A sound was chosen. The search stays open for another one.
    chosen: bool,
    /// The sounds that were played last when the search was opened. They keep their places while one after the other is
    /// tried, so that nothing moves under a finger.
    played: Option<Vec<String>>,
    /// The next frame puts the cursor into the field.
    cursor: Option<Cursor>,
    /// Bring the chosen result, or the first one, into view.
    reveal: bool,
}

/// How the cursor comes into the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cursor {
    /// Over everything that is there, so that the next letter replaces it.
    All,
    /// Behind the last letter.
    End,
}

impl Search {
    pub fn open(&mut self) {
        self.open_half(Half::Songs);
    }

    /// The same for a sound.
    pub fn open_sounds(&mut self) {
        self.open_half(Half::Sounds);
    }

    /// What was typed last is there again, unless it was the name of something else.
    fn open_half(&mut self, half: Half) {
        if self.half != half {
            self.typed.clear();
        }
        (self.open, self.chosen, self.played) = (true, false, None);
        self.cursor = Some(Cursor::All);
        self.show_half(half);
    }

    fn show_half(&mut self, half: Half) {
        self.half = half;
        self.at = (!self.is_empty()).then_some(0);
        self.reveal = true;
    }

    fn is_empty(&self) -> bool {
        self.typed.trim().is_empty()
    }
}

/// What was tapped or typed.
enum Wish {
    Choose(Rc<Song>),
    /// A sound by its id.
    Sound(String),
    Ask,
    Close,
}

/// One of the results, or the line below them.
enum Hit {
    Result(usize),
    Ask,
}

fn field_id() -> Id {
    Id::unique("which song")
}

impl Play {
    /// Every song that has a sound here.
    pub(super) fn songs(&self, studio: &Studio) -> Rc<List> {
        let make = |songs: &[SongTone]| {
            let songs = playable(songs, studio.catalog());
            let index = Index::new(songs.iter().map(|s| (s.title.as_str(), s.artist.as_str())));
            Rc::new(List { songs, index })
        };
        if !self.pretend.songs.is_empty() {
            return make(&self.pretend.songs);
        }
        let all = || make(&studio.catalog().songs);
        self.songs.get_or_init(all).clone()
    }

    /// Choose a song by its title, as if it had been tapped. For pictures and tests.
    pub fn pin(&mut self, studio: &mut Studio, title: &str) {
        let list = self.songs(studio);
        let song = list.songs.iter().find(|s| s.title == title).cloned();
        if let (Some(song), Some(track)) = (song, super::armed_track(studio).cloned()) {
            self.play_part(studio, &track, song, 0);
        }
    }

    /// Give the current track the sound of a part and keep the song in sight. The drummer keeps the drums.
    fn play_part(&mut self, studio: &mut Studio, track: &Track, song: Rc<Song>, part: usize) {
        let Some(preset) = song.parts.get(part).map(|p| p.preset.clone()) else {
            return;
        };
        // A song that no station plays leaves the open one open.
        if song.station.is_some() {
            self.station.clone_from(&song.station);
            self.station_open = true;
        }
        self.pinned = Some(Pinned { song, part });
        if !is_drummer(track) {
            studio.dispatch(Action::EndGesture);
            self.choose(studio, track, preset);
        }
    }

    /// Whether the arrows beside the name go through the parts of a song rather than through all sounds.
    pub(super) fn steps_through_parts(&self, track: &Track) -> bool {
        self.pinned.as_ref().is_some_and(Pinned::has_steps) && !is_drummer(track)
    }

    /// What the arrows beside the name do: the parts of the pinned song, or else all sounds in turn.
    pub(super) fn step(&mut self, studio: &mut Studio, track: &Track, offset: i32) {
        let parts = self.steps_through_parts(track);
        match self.pinned.clone().filter(|_| parts) {
            Some(pinned) => {
                let part = pinned.after(&track.patch.id, offset);
                self.play_part(studio, track, pinned.song, part);
            }
            None => studio.dispatch(Action::StepPreset {
                track: track.id,
                offset,
            }),
        }
    }

    /// "Next sound" on a pedal or the fret remote means the same as the arrow on the screen, so the session is told
    /// what is pinned. The part that is on, or was on last, comes first: that is where it goes on from any other
    /// sound, and it tells apart two parts with the same one.
    pub(super) fn tell_pedals(&mut self, studio: &mut Studio, track: Option<&Track>) {
        let mut row = vec![];
        if let Some(pinned) = &mut self.pinned {
            let current = track.and_then(|t| pinned.current(&t.patch.id));
            pinned.part = current.unwrap_or(pinned.part);
            if pinned.has_steps() {
                row.extend(pinned.song.parts.iter().map(|p| p.preset.clone()));
                row.rotate_left(pinned.part);
            }
        }
        if self.row != row {
            self.row.clone_from(&row);
            studio.dispatch(Action::SetSoundRow { presets: row });
        }
    }

    // ------------------------------------------------------------ the pinned song

    /// Title and artist, the parts, what to do with the current one, a drummer, and a way to let go.
    pub(super) fn pinned(&mut self, ui: &Ui, rect: Rect, studio: &mut Studio, track: &Track) {
        let Some(pinned) = self.pinned.clone() else {
            return;
        };
        let song = &pinned.song;
        let row = Rect::from_center_size(rect.center(), vec2(rect.width(), size::TOUCH));
        let painter = ui.painter();
        let mut right = row.right();
        let close = row
            .with_min_x(right - size::TOUCH)
            .translate(vec2(16.0, 0.0));
        let button = icon_button(Icon::Close, "Let go of this song");
        if button.at(ui, close).clicked() {
            stop_preview(studio);
            self.pinned = None;
            return;
        }
        right = close.left() - size::GAP;

        // The parts are what fingers go for, so they always have their full size.
        let drummer = is_drummer(track);
        let current = pinned.current(&track.patch.id);
        let roomy = rect.width() >= 1000.0;
        let label = "Find the original on YouTube Music";
        let button = if roomy {
            Button::new("YouTube Music").says(label)
        } else {
            icon_button(Icon::Search, label)
        };
        let link = row.with_min_x(right - button.size(ui).x).with_max_x(right);
        // A mere sign says by itself what it means.
        let in_full = |button: Response, label| {
            if roomy {
                button.on_hover_text(label)
            } else {
                button
            }
        };
        let tapped = in_full(button.at(ui, link), label).clicked();
        if roomy {
            // It leads out of Roadie, like every word with a line under it.
            let under = link.center().y + 11.0;
            let words = link.shrink2(vec2(Button::AIR, 0.0));
            across(painter, words.x_range(), under, 1.0, theme::QUIET);
        }
        if tapped {
            stop_preview(studio);
            ui.ctx()
                .open_url(eframe::egui::OpenUrl::new_tab(recording_url(song)));
        }
        right = link.left() - size::GAP;
        let playing = studio.status().previewing_groove || studio.demo_is_playing();
        self.radio_preview = playing;
        let (icon, label) = if playing {
            (Icon::Stop, "Stop preview")
        } else if song.groove.is_some() {
            (Icon::Play, "Preview tone and groove")
        } else {
            (Icon::Play, "Preview tone")
        };
        let button = if roomy {
            Button::new(if playing { "Stop preview" } else { "Preview" })
                .icon(icon)
                .says(label)
        } else {
            icon_button(icon, label)
        };
        let play = row.with_min_x(right - button.size(ui).x).with_max_x(right);
        if in_full(button.at(ui, play), label).clicked() {
            if playing {
                stop_preview(studio);
            } else if drummer {
                self.say(ui, DRUMMING);
            } else if studio.status().state != TransportState::Stopped {
                self.say(ui, "Stop the song first, then the preview plays.");
            } else {
                preview(studio, song);
                self.radio_preview = true;
            }
        }
        right = play.left() - size::GAP;
        let look = theme::measures(ui.ctx());
        let names: Vec<&str> = song.parts.iter().map(|p| p.name.as_str()).collect();
        let parts = Places::new("parts", &names, current)
            .gap(look.words)
            .enabled(!drummer);
        let drummer_width = Button::new("Drummer added").icon(Icon::Drum).size(ui).x;
        let drummer_space = if roomy && song.groove.is_some() {
            drummer_width + size::GAP
        } else {
            0.0
        };
        // As wide as its words, but never at the cost of the parts.
        let most = (rect.width() * if roomy { 0.42 } else { 0.5 })
            .min(right - drummer_space - row.left() - parts.width(ui) - 2.0 * look.words - 8.0);
        let wide = title_size(painter, song, most).map_or(most, |s| {
            let title = line_width(painter, &song.title, &theme::medium(s));
            let artist = line_width(painter, &song.artist, &theme::text(size::SMALL));
            (title.max(artist) + 2.0).max(60.0).min(most)
        });
        let title = row.with_max_x(row.left() + wide);
        if song_button(ui, title, song) {
            self.search.open();
        }
        let start = title.right() + look.words + 8.0;
        let mut left = start + parts.width(ui) + look.words;
        let picked = parts.at(ui, pos2(start, row.center().y));
        if let Some(part) = picked {
            self.play_part(studio, track, song.clone(), part);
        }

        if let Some(groove) = song.groove.as_ref().filter(|_| roomy) {
            // As wide as the longer of the two labels, so that nothing moves.
            let place = row.with_min_x(right - drummer_width).with_max_x(right);
            if let Some(there) = self.drummer_there(studio, groove) {
                // Nothing to tap any more. Its sign stays where that of the deed was.
                let place = place.with_min_x(place.left() + Button::AIR - NAME_AIR);
                there.told(ui, place, studio.status().state);
            } else {
                let says = format!("Add drummer: {}, {:.0} bpm", groove.name, groove.tempo);
                let button = Button::new("Add drummer").icon(Icon::Drum).says(&says);
                if button.at(ui, place).clicked() {
                    stop_preview(studio);
                    self.drummer = Drummer::add(studio, groove);
                }
            }
            right = place.left() - size::GAP;
        }
        left -= 8.0;
        let words = match current {
            _ if drummer => DRUMMING,
            Some(i) => song.parts[i].hint.as_str(),
            None => "Another sound is on. Tap a part to go back.",
        };
        let room = right - left - 16.0;
        let at = pos2(left + 8.0, row.center().y);
        // Where it does not fit in full, the line under the name of the sound says it.
        self.strip_told = roomy && room >= 80.0 && quiet_words(painter, at, words, room);
        if self.strip_told {
            let place = row.with_min_x(at.x).with_max_x(at.x + room);
            aloud(ui, place, "what to play", Role::Status, words);
        }
    }

    /// The hint of the current part, for where the strip has no room for it.
    pub(super) fn pinned_hint(&self, track: &Track) -> Option<String> {
        let pinned = self.pinned.as_ref()?;
        if is_drummer(track) {
            return Some(DRUMMING.into());
        }
        let part = &pinned.song.parts[pinned.current(&track.patch.id)?];
        Some(format!(
            "{}: {}",
            part.name,
            super::radio::lower(&part.hint)
        ))
    }

    // ------------------------------------------------------------ the search

    pub(super) fn search(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        studio: &mut Studio,
        shell: &Shell,
        track: &Track,
    ) {
        let wish = self.search.keys(ui);
        let top = Rect::from_min_size(rect.min + vec2(0.0, 8.0), vec2(rect.width(), FIELD));
        let wish = self.search.field(ui, top).or(wish);
        let songs = self.songs(studio);
        self.search.look(&songs, studio);
        let halves = top
            .with_min_y(top.bottom())
            .with_max_y(top.bottom() + HALVES);
        // The words begin at the text edge.
        let below = rect.with_min_y(halves.bottom());
        let below = below.with_min_x(below.left() - NAME_AIR);
        let found = match self.search.half {
            Half::Songs => self.songs_found(ui, halves, below, studio, &songs),
            Half::Sounds => self.sounds_found(ui, halves, below, studio, track),
        };
        match found.or(wish) {
            None => return,
            Some(Wish::Sound(id)) => {
                if self.search.chosen && id == track.patch.id {
                    // Once more the same: that is the one.
                } else {
                    self.search.chosen = true;
                    if id != track.patch.id {
                        self.choose(studio, track, id);
                    }
                    return;
                }
            }
            Some(Wish::Choose(song)) => {
                self.play_part(studio, track, song.clone(), 0);
                if is_drummer(track) {
                    stop_preview(studio);
                } else {
                    preview(studio, &song);
                    self.radio_preview = true;
                }
            }
            Some(Wish::Ask) => self.ask_for_song(shell),
            Some(Wish::Close) => {}
        }
        self.search.open = false;
        ui.memory_mut(|m| m.surrender_focus(field_id()));
    }

    fn songs_found(
        &mut self,
        ui: &mut Ui,
        halves: Rect,
        below: Rect,
        studio: &Studio,
        list: &List,
    ) -> Option<Wish> {
        // Reuse the same playable stations as the radio shelf on every search frame.
        let stations = self.stations(studio);
        // Before anything is typed: something to look at, and for those who do not know what to type.
        let mut there = stations.iter();
        let station = there.find(|s| self.station.as_ref() == Some(&s.id));
        let has_songs = |id: &str| list.songs.iter().any(|s| s.station.as_deref() == Some(id));
        let station = station.filter(|s| has_songs(&s.id));
        let station = station.or_else(|| stations.iter().find(|s| has_songs(&s.id)));
        let search = &mut self.search;
        let empty = search.is_empty();
        let found: Vec<Rc<Song>> = if empty {
            let on = |s: &&Rc<Song>| {
                station.is_some_and(|station| s.station.as_ref() == Some(&station.id))
            };
            list.songs.iter().filter(on).cloned().collect()
        } else {
            let places = search.found.1[0].iter().take(MOST_RESULTS);
            places.filter_map(|i| list.songs.get(*i)).cloned().collect()
        };
        let (count, all) = (found.len(), list.songs.len());
        let fit = search.found.1[0].len();
        let words = match station.map(|s| &s.name) {
            _ if !empty => count_words(fit, "song"),
            Some(station) => format!(
                "Type a title or an artist. {all} songs are in the list. These are on {station}:"
            ),
            None => format!("Type a title or an artist. {all} songs are in the list."),
        };
        search.halves(ui, halves, &words, empty || says_more(fit));
        let row = |ui: &Ui, rect, i: usize, marked| result(ui, rect, &found[i], marked);
        Some(match search.results(ui, below, count, row)? {
            Hit::Result(i) => Wish::Choose(found[i].clone()),
            Hit::Ask => Wish::Ask,
        })
    }

    fn sounds_found(
        &mut self,
        ui: &mut Ui,
        halves: Rect,
        below: Rect,
        studio: &Studio,
        track: &Track,
    ) -> Option<Wish> {
        let all = all_sounds(studio);
        if self.search.played.is_none() {
            let played = self.played(studio).into_iter();
            self.search.played = Some(played.map(|p| p.id.clone()).collect());
        }
        let found: Vec<&Patch> = if self.search.is_empty() {
            let known = |id: &String| all.iter().copied().find(|p| p.id == *id);
            let played = self.search.played.iter().flatten();
            let played: Vec<&Patch> = played.filter_map(known).collect();
            let others = all.iter().copied();
            let others = others.filter(|p| !played.iter().any(|other| other.id == p.id));
            played.iter().copied().chain(others).collect()
        } else {
            let places = self.search.found.1[1].iter().take(MOST_RESULTS);
            places.filter_map(|i| all.get(*i)).copied().collect()
        };
        let search = &mut self.search;
        let (empty, count) = (search.is_empty(), found.len());
        let fit = search.found.1[1].len();
        let words = if empty {
            "Type a name, or a word for how it sounds. Those you played last come first.".into()
        } else {
            count_words(fit, "sound")
        };
        search.halves(ui, halves, &words, empty || says_more(fit));
        let row = |ui: &Ui, rect, i: usize, marked| {
            let patch = found[i];
            let on = patch.id == track.patch.id;
            let tapped = sound_result(ui, rect, patch, shelf_of(studio, patch), on, marked);
            if is_loading(studio, patch) && ui.is_rect_visible(rect) {
                let under = rect.shrink2(vec2(NAME_AIR, 0.0));
                paint::progress(ui, under.x_range(), rect.bottom() - 3.0);
            }
            tapped
        };
        Some(match search.results(ui, below, count, row)? {
            Hit::Result(i) => Wish::Sound(found[i].id.clone()),
            Hit::Ask => Wish::Ask,
        })
    }

    /// Not in the list: over to the language model, with the words already there.
    pub(in crate::ui) fn ask_for_song(&mut self, shell: &Shell) {
        let typed: Vec<&str> = self.search.typed.split_whitespace().collect();
        let typed = typed.join(" ");
        let wish = match self.search.half {
            Half::Songs => format!("The sound of {typed}"),
            Half::Sounds => typed.clone(),
        };
        shell.ask_for(&wish, &as_name(&typed));
    }
}

/// Its sounds are drums. A part of a song would leave its pattern to a piano.
fn is_drummer(track: &Track) -> bool {
    track.patch.category == Category::Drums
}

impl Search {
    /// Find what fits, when something else was typed or the player's own sounds have changed.
    fn look(&mut self, songs: &List, studio: &Studio) {
        let known = self.sounds.take().filter(|s| s.is_of(studio));
        let (old, fresh) = (self.found.0 == self.typed, known.is_none());
        let sounds = known.unwrap_or_else(|| Sounds::new(studio));
        if !old || fresh {
            let found = [&songs.index, &sounds.index].map(|index| index.find(&self.typed));
            self.found = (self.typed.clone(), found);
        }
        if !old {
            self.show_half(self.half);
        }
        self.sounds = Some(sounds);
    }

    /// Before the field sees them: the arrows move the mark, up and down between the rows as they are seen, and across
    /// them once the cursor has nowhere to go. Letters are for the field, even when a tap somewhere has taken the cursor
    /// away.
    fn keys(&mut self, ui: &Ui) -> Option<Wish> {
        if ui.memory(|m| m.top_modal_layer().is_some()) {
            // They belong to the sheet on top.
            return None;
        }
        if ui.memory(|m| m.focused().is_none()) {
            let mut back = false;
            let typed = ui.input_mut(|i| {
                let mut typed = String::new();
                i.events.retain(|event| match event {
                    Event::Text(text) | Event::Paste(text) => {
                        typed.extend(text.chars().filter(|c| !c.is_control()));
                        false
                    }
                    Event::Key {
                        key: Key::Backspace,
                        pressed: true,
                        ..
                    } => {
                        back = true;
                        false
                    }
                    _ => true,
                });
                typed
            });
            if back {
                self.typed.pop();
            }
            if back || !typed.is_empty() {
                let all = self.typed.chars().chain(typed.chars());
                self.typed = all.take(LONGEST).collect();
                self.cursor = Some(Cursor::End);
            }
        }
        let (up, down, escape) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if up != down {
            self.at = match self.at {
                Some(at) => Some(next_row(at, self.columns, self.shown, down)),
                None => (down && self.shown > 0).then_some(0),
            };
            self.reveal = true;
        }
        if let Some(at) = self.at.filter(|_| self.columns == 2 && self.at_the_end(ui)) {
            let (key, next) = match at % 2 {
                0 => (Key::ArrowRight, at + 1),
                _ => (Key::ArrowLeft, at - 1),
            };
            let there = next < self.shown;
            if there && ui.input_mut(|i| keys::pressed(i, Modifiers::NONE, key)) {
                (self.at, self.reveal) = (Some(next), true);
            }
        }
        escape.then_some(Wish::Close)
    }

    /// Whether the cursor stands behind the last letter, or nowhere.
    fn at_the_end(&self, ui: &Ui) -> bool {
        match ui.memory(|m| m.focused()) {
            None => true,
            Some(id) if id == field_id() => {
                let state = TextEdit::load_state(ui.ctx(), id);
                let range = state.and_then(|s| s.cursor.char_range());
                let end = CCursor::new(self.typed.chars().count());
                range.is_some_and(|r| r.primary == end && r.secondary == end)
            }
            Some(_) => false,
        }
    }

    /// Songs or sounds, with how many of them fit. Beside that stand the `words` about them, where they say more than
    /// the number. They are read out as they change.
    fn halves(&mut self, ui: &Ui, rect: Rect, words: &str, written: bool) {
        let labels = if self.is_empty() {
            ["Songs".to_string(), "Sounds".to_string()]
        } else {
            let [songs, sounds] = &self.found.1;
            [(songs, "song"), (sounds, "sound")].map(|(found, thing)| match found.len() {
                0 => format!("No {thing}s"),
                1 => format!("1 {thing}"),
                n => format!("{n} {thing}s"),
            })
        };
        let look = theme::measures(ui.ctx());
        let labels = [labels[0].as_str(), labels[1].as_str()];
        let tabs = Places::new("songs or sounds", &labels, self.half as usize).gap(look.dense);
        let left = rect.left() + tabs.width(ui) + look.words;
        if let Some(i) = tabs.at(ui, rect.left_center()) {
            self.show_half([Half::Songs, Half::Sounds][i]);
        }
        let told = rect.with_min_x(left);
        aloud(ui, told, "how many", Role::Status, words);
        if written {
            quiet_words(ui.painter(), told.left_center(), words, told.width());
        }
    }

    /// The field, a cross to empty it, and the way out.
    fn field(&mut self, ui: &mut Ui, rect: Rect) -> Option<Wish> {
        let id = field_id();
        // egui takes the cursor out of a field when anything else is tapped, in the frame of the tap. So whoever
        // taps the cross gets it back one frame later.
        let cursor = self.cursor.take();
        if cursor.is_some() {
            ui.memory_mut(|m| m.request_focus(id));
        }
        // The word ends at the margin. A sound that was chosen stays.
        let leave = if self.chosen { "Done" } else { "Cancel" };
        let cancel = Button::new(leave).tag("leave");
        let wide = cancel.size(ui).x;
        let side = rect
            .with_min_x(rect.right() + Button::AIR - wide)
            .with_max_x(rect.right() + Button::AIR);
        let field = rect.with_max_x(side.left() - size::GAP);
        let close = cancel.at(ui, side).clicked();
        let painter = ui.painter();
        crate::ui::widgets::field(ui, field, ui.memory(|m| m.has_focus(id)));
        let at = pos2(field.left() + 30.0, field.center().y);
        Icon::Search.paint(painter, square(at, 26.0), theme::QUIET);

        let mut right = field.right() - 14.0;
        if !self.typed.is_empty() {
            let corner = pos2(field.right() - 54.0, field.center().y - 24.0);
            let cross = Rect::from_min_size(corner, vec2(48.0, 48.0));
            let button = icon_button(Icon::Close, "Clear").icon_size(20.0);
            if button.ink(theme::QUIET).at(ui, cross).clicked() {
                self.typed.clear();
                self.cursor = Some(Cursor::End);
            }
            right = cross.left();
        }
        let inside = Rect::from_min_max(
            pos2(field.left() + 56.0, field.top() + 4.0),
            pos2(right, field.bottom() - 4.0),
        );
        // The whole surface takes a tap, not only the line of text.
        let surface = field.with_max_x(right);
        if ui
            .interact(surface, id.with("surface"), Sense::CLICK)
            .clicked()
        {
            self.cursor = Some(Cursor::All);
        }
        if self.cursor.is_some() {
            ui.ctx().request_repaint();
        }
        let font = theme::text(24.0);
        let (hint, name) = match self.half {
            Half::Songs => ("Which song?", "Title or artist of a song"),
            Half::Sounds => ("Which sound?", "Name or kind of a sound"),
        };
        let hint = RichText::new(hint).font(font.clone()).color(theme::QUIET);
        let edit = TextEdit::singleline(&mut self.typed)
            .id(id)
            .font(font)
            .hint_text(hint)
            .char_limit(LONGEST)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .align(Align2::LEFT_CENTER)
            .text_color(theme::IVORY)
            .return_key(None);
        let response = ui.place(inside, edit);
        crate::ui::ai::parts::name_field(ui, id, name);
        if response.gained_focus() {
            let end = self.typed.chars().count();
            let from = if cursor == Some(Cursor::End) { end } else { 0 };
            select(ui, id, from, end);
        }
        close.then_some(Wish::Close)
    }

    /// What fits, best first, and below it the way on for what is not here. `row` shows one of `count` and returns
    /// whether it was tapped.
    fn results(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        count: usize,
        row: impl Fn(&Ui, Rect, usize, bool) -> bool,
    ) -> Option<Hit> {
        let may_ask = !self.is_empty();
        let columns = if rect.width() >= 900.0 { 2 } else { 1 };
        let gap = 24.0;
        let step = (rect.width() - 12.0 + gap) / columns as f32;
        let rows = count.div_ceil(columns);
        let ask = if may_ask { ROW + 2.0 * size::GAP } else { 0.0 };
        let height = rows as f32 * ROW + ask;
        (self.shown, self.columns) = (count, columns);
        self.at = self.at.map(|at| at.min(count.saturating_sub(1)));
        // A button that was reached with the Tab key keeps its keys.
        let mine = ui.memory(|m| m.focused().is_none_or(|id| id == field_id()));
        let mine = mine && ui.memory(|m| m.top_modal_layer().is_none());
        let marked = self.at.filter(|_| mine);
        let mut hit = None;
        if ui.input(|i| i.key_pressed(Key::Enter)) {
            hit = marked.map(|at| if count > 0 { Hit::Result(at) } else { Hit::Ask });
        }
        let reveal = std::mem::take(&mut self.reveal).then_some(self.at.unwrap_or(0));
        scrolling(
            ui,
            rect,
            ("results", self.half as u8),
            height,
            |ui, area| {
                for i in 0..count {
                    let corner = vec2((i % columns) as f32 * step, (i / columns) as f32 * ROW);
                    let place = Rect::from_min_size(area.min + corner, vec2(step - gap, ROW));
                    if reveal == Some(i) {
                        let align = (i == 0).then_some(Align::Min);
                        ui.scroll_to_rect(place, align);
                    }
                    if row(ui, place, i, marked == Some(i)) {
                        hit = Some(Hit::Result(i));
                    }
                }
                if may_ask {
                    let top =
                        area.top() + rows as f32 * ROW + if rows > 0 { size::GAP } else { 0.0 };
                    let wide = area.width().min(560.0);
                    let place = Rect::from_min_size(pos2(area.left(), top), vec2(wide, ROW));
                    let words = match self.half {
                        _ if count == 0 => "Not in the list. Ask for it",
                        Half::Songs => "Another song? Ask for it",
                        Half::Sounds => "Another sound? Ask for it",
                    };
                    let typed = self.typed.trim();
                    let about =
                        format!("A language model makes a sound for \u{201c}{typed}\u{201d}");
                    if tiles::action_tile(ui, place, Sign::Roadie, words, &about, true).clicked() {
                        hit = Some(Hit::Ask);
                    }
                }
            },
        );
        hit
    }
}

/// As the name of a sound: what was typed, with a capital at the start of a word unless capitals were typed.
fn as_name(song: &str) -> String {
    if song.chars().any(char::is_uppercase) {
        return song.into();
    }
    let capital = |word: &str| {
        let mut letters = word.chars();
        let first = letters.next().map(|c| c.to_uppercase().to_string());
        first.unwrap_or_default() + letters.as_str()
    };
    song.split(' ').map(capital).collect::<Vec<_>>().join(" ")
}

/// Mark what is typed between these letters. With both the same, the cursor stands there.
fn select(ui: &Ui, id: Id, from: usize, end: usize) {
    let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    let range = CCursorRange::two(CCursor::new(from), CCursor::new(end));
    state.cursor.set_char_range(Some(range));
    state.store(ui.ctx(), id);
}

/// The result below or above `at`, where `count` of them stand in rows of `columns`. Without one it stays.
fn next_row(at: usize, columns: usize, count: usize, down: bool) -> usize {
    let columns = columns.max(1);
    if !down {
        return at.checked_sub(columns).unwrap_or(at);
    }
    let last = count.saturating_sub(1);
    match at + columns {
        next if next <= last => next,
        // The last row may be shorter than the others.
        _ if at / columns < last / columns => last,
        _ => at,
    }
}

/// What was found, in words: of songs or of sounds.
fn count_words(found: usize, thing: &str) -> String {
    match found {
        0 => format!("No {thing} like that in the list"),
        1 => format!("1 {thing}"),
        n if n > MOST_RESULTS => {
            format!("{MOST_RESULTS} of {n} {thing}s. Type more to narrow it down.")
        }
        n => format!("{n} {thing}s"),
    }
}

/// Whether those words say more than the number, which stands beside them already.
fn says_more(found: usize) -> bool {
    found == 0 || found > MOST_RESULTS
}

/// Quiet words beginning at `left`, as large as fits, or over two lines rather than cut off. Returns whether all of them
/// are there; where not, there is nothing.
fn quiet_words(painter: &Painter, left: Pos2, words: &str, room: f32) -> bool {
    let ink = theme::QUIET;
    let fits = |s: &f32| line_width(painter, words, &theme::text(*s)) <= room;
    if let Some(size) = [18.0, size::BODY, size::SMALL].into_iter().find(fits) {
        let font = theme::text(size);
        line(painter, left, Align2::LEFT_CENTER, words, &font, ink, room);
        return true;
    }
    let small = theme::text(size::SMALL);
    let lines = balanced(painter, words, &small, ink, room, Align::LEFT);
    let whole = lines.rows.len() <= 2;
    if whole {
        painter.galley(left - vec2(0.0, lines.size().y / 2.0), lines, ink);
    }
    whole
}

/// One song: title and artist, and at the end what there is to play.
fn result(ui: &Ui, rect: Rect, song: &Song, marked: bool) -> bool {
    let id = ui.unique_id().with(("result", &song.title, &song.artist));
    let response = ui.interact(rect, id, Sense::click());
    let kinds = song.kinds();
    response.widget_info(|| {
        let words = format!("{} by {}: {kinds}", song.title, song.artist);
        WidgetInfo::labeled(Role::Button, true, words)
    });
    if !ui.is_rect_visible(rect) {
        return response.clicked();
    }
    let painter = ui.painter();
    touched(ui, rect, &response);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    let end = pos2(rect.right() - 14.0, rect.center().y);
    let small = theme::text(15.0);
    let muted = theme::QUIET;
    let kinds = line(
        painter,
        end,
        Align2::RIGHT_CENTER,
        &kinds,
        &small,
        muted,
        150.0,
    );
    let words = rect.with_max_x(kinds.left() - 2.0);
    // Enter would choose the marked one.
    let (title, artist) = (&song.title, &song.artist);
    let here = marked.then_some(11.0);
    tiles::two_lines(ui, words, title, artist, theme::IVORY, here);
    response.clicked()
}

/// One sound: its name over what it is good for, and at the end the shelf it lies on.
fn sound_result(ui: &Ui, rect: Rect, patch: &Patch, shelf: &str, on: bool, marked: bool) -> bool {
    let id = ui.unique_id().with(("found sound", &patch.id));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, &patch.name));
    tiles::about(ui, &response, &patch.blurb);
    if !ui.is_rect_visible(rect) {
        return response.clicked();
    }
    let painter = ui.painter();
    touched(ui, rect, &response);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    let y = rect.center().y;
    if on {
        let beside = pos2(rect.left() + NAME_AIR - 13.0, y - 10.0);
        lamp(painter, beside, true, 1.0);
    }
    let (end, from) = (pos2(rect.right() - 14.0, y), Align2::RIGHT_CENTER);
    let small = theme::text(size::SMALL);
    let shelf = line(painter, end, from, shelf, &small, theme::QUIET, 150.0);
    let words = rect.with_max_x(shelf.left() - 2.0);
    let ink = if on { theme::IVORY } else { theme::CHOICE };
    // Before the lamp.
    let here = marked.then_some(20.0);
    tiles::two_lines(ui, words, &patch.name, &patch.blurb, ink, here);
    response.clicked()
}

/// The largest in which the whole title stands on one line of this width.
fn title_size(painter: &Painter, song: &Song, room: f32) -> Option<f32> {
    let fits = |s: &f32| line_width(painter, &song.title, &theme::medium(*s)) <= room;
    let sizes = [size::VIEW, 18.0, 17.0, size::BODY, size::SMALL];
    sizes.into_iter().find(fits)
}

/// The title and the artist of the pinned song. A tap leads to another one.
fn song_button(ui: &Ui, rect: Rect, song: &Song) -> bool {
    let around = rect.expand2(vec2(12.0, 0.0));
    let response = ui.interact(around, ui.unique_id().with("pinned song"), Sense::click());
    response.widget_info(|| {
        let words = format!("{} by {}. Choose another song", song.title, song.artist);
        WidgetInfo::labeled(Role::Button, true, words)
    });
    let painter = ui.painter();
    touched(ui, around, &response);
    if response.has_focus() {
        focus_ring(ui, around);
    }
    let room = rect.width() + 1.0;
    let small = theme::text(size::SMALL);
    let (left, y) = (rect.left(), rect.center().y);
    if let Some(size) = title_size(painter, song, room) {
        for (at, text, font, ink) in [
            (
                pos2(left, y - 10.0),
                &song.title,
                theme::medium(size),
                theme::IVORY,
            ),
            (pos2(left, y + 13.0), &song.artist, small, theme::QUIET),
        ] {
            line(painter, at, Align2::LEFT_CENTER, text, &font, ink, room);
        }
    } else {
        // Rather than cut off the title goes on in the second line, and the artist after it.
        let mut words = LayoutJob {
            wrap: TextWrapping {
                max_width: room,
                max_rows: 2,
                ..Default::default()
            },
            ..Default::default()
        };
        let title = TextFormat::simple(theme::medium(size::BODY), theme::IVORY);
        words.append(&song.title, 0.0, title);
        let artist = TextFormat::simple(small, theme::QUIET);
        words.append(&format!(", {}", song.artist), 0.0, artist);
        let words = painter.layout_job(words);
        painter.galley(pos2(left, y - words.size().y / 2.0), words, theme::IVORY);
    }
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_model::{StationRole, StationSound};

    fn tone(title: &str, parts: &[(&str, StationRole)]) -> SongTone {
        let part = |(preset, role): &(&str, StationRole)| StationSound {
            tone: None,
            preset: (*preset).into(),
            role: *role,
            hint: "Hold big chords".into(),
        };
        SongTone {
            title: title.into(),
            artist: "Somebody".into(),
            station: Some(rh_session::catalog().stations[0].id.clone()),
            groove: None,
            parts: parts.iter().map(part).collect(),
        }
    }

    #[test]
    fn songs_keep_only_what_can_be_played() {
        use StationRole::*;
        let catalog = rh_session::catalog();
        let songs = [
            tone("None", &[("not-here", Bass)]),
            tone(
                "Some",
                &[
                    ("velvet-room", Chords),
                    ("not-here", Lead),
                    ("nylon-evening", Chords),
                    ("flatwound", Bass),
                ],
            ),
        ];
        let songs = playable(&songs, &catalog);
        assert_eq!(songs.len(), 1);
        let names: Vec<&str> = songs[0].parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Chords 1", "Chords 2", "Bass"]);
        assert_eq!(songs[0].kinds(), "Chords, Bass");
    }

    #[test]
    fn a_song_without_a_station_brings_its_own_drummer() {
        let catalog = rh_session::catalog();
        let parts = [("flatwound", StationRole::Bass)];
        let on_station = tone("On air", &parts);
        let own = SongTone {
            station: None,
            groove: Some("blues-shuffle".into()),
            ..tone("Off air", &parts)
        };
        let songs = playable(&[on_station, own], &catalog);
        let drummers = songs
            .iter()
            .map(|s| s.groove.as_ref().map(|g| g.id.clone()));
        let expected = [
            catalog.stations[0].groove.clone(),
            Some("blues-shuffle".into()),
        ];
        assert_eq!(drummers.collect::<Vec<_>>(), expected);
        assert_eq!(songs[1].station, None);
    }

    #[test]
    fn the_arrows_go_round_the_parts_and_come_back() {
        use StationRole::*;
        let parts = [("velvet-room", Chords), ("flatwound", Bass)];
        let songs = playable(&[tone("Two", &parts)], &rh_session::catalog());
        let song = songs[0].clone();
        let mut pinned = Pinned { song, part: 0 };
        assert_eq!(pinned.current("velvet-room"), Some(0));
        assert_eq!(pinned.after("velvet-room", 1), 1);
        assert_eq!(pinned.after("velvet-room", -1), 1);
        assert_eq!(pinned.after("flatwound", 1), 0);
        pinned.part = 1;
        assert_eq!(pinned.current("open-grand"), None);
        assert_eq!(pinned.after("open-grand", 1), 1, "back to the last one");
        assert!(pinned.has_steps());
    }

    #[test]
    fn down_and_up_stay_in_their_column() {
        // Seven results in two columns: 0 1, 2 3, 4 5, 6.
        let down = |at| next_row(at, 2, 7, true);
        let up = |at| next_row(at, 2, 7, false);
        assert_eq!([0, 1, 4].map(down), [2, 3, 6]);
        assert_eq!(down(5), 6, "the last row is short");
        assert_eq!(down(6), 6);
        assert_eq!([6, 3, 1, 0].map(up), [4, 1, 1, 0]);
        assert_eq!(next_row(0, 1, 3, true), 1);
        assert_eq!(next_row(0, 2, 0, true), 0, "nothing was found");
    }
}
