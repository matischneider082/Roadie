//! Adding tracks and drummers, and what a track's menu opens.

use super::{act, newest_region, pick, scene, sections, status, time, words, Arrange, Sight};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        state::{Selection, UiState},
        widgets::{
            among, form, line, menu, paint, places, popover, text_field, Button, Choice, Entry,
            Icon, Item, Sheet, POPOVER_MARGIN,
        },
    },
};
use eframe::egui::{
    pos2,
    style::ScrollAnimation,
    text::{LayoutJob, TextFormat},
    vec2, Align, Align2, Frame, Id, Key, Margin, Rect, ScrollArea, Ui, UiBuilder,
};
use rh_model::{
    Action, Category, GrooveInfo, Patch, SectionId, Tick, Track, TrackId, TransportState,
    MAX_TRACKS,
};
use std::{fmt::Debug, hash::Hash};

/// What lies on top of Arrange.
#[derive(Clone, Debug, PartialEq)]
pub enum Open {
    Sounds(Sounds),
    Drummer(Drummer),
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

/// The kinds of sounds. The last one is for the player's own.
const KINDS: [Option<Category>; 8] = [
    Some(Category::Keys),
    Some(Category::Organ),
    Some(Category::Guitar),
    Some(Category::Bass),
    Some(Category::Pads),
    Some(Category::Leads),
    Some(Category::Drums),
    None,
];

/// A sound for a track, or for a new one.
#[derive(Clone, Debug, PartialEq)]
pub struct Sounds {
    /// It stays as it is while the sheet is open, or that would open anew: a track without a name of its own is
    /// called after each sound it gets.
    title: String,
    /// A new one comes with its first sound.
    track: Option<TrackId>,
    adds: bool,
    /// One of [`KINDS`].
    kind: Option<Category>,
}

impl Sounds {
    /// It begins with something that the song does not have yet.
    pub fn for_new_track(studio: &Studio) -> Self {
        let tracks = &studio.view().project.tracks;
        let missing = [
            Category::Keys,
            Category::Bass,
            Category::Pads,
            Category::Guitar,
        ]
        .into_iter()
        .find(|c| tracks.iter().all(|t| t.patch.category != *c));
        Self {
            title: "Add a track".into(),
            track: None,
            adds: true,
            kind: missing.or(Some(Category::Keys)),
        }
    }

    fn of(studio: &Studio, track: &Track) -> Self {
        let mut mine = studio.view().my_sounds.iter();
        let is_mine = mine.any(|p| p.id == track.patch.id);
        Self {
            title: format!("Sound for {}", track.name),
            track: Some(track.id),
            adds: false,
            kind: (!is_mine).then_some(track.patch.category),
        }
    }

    pub fn add(&mut self, studio: &mut Studio, preset: String) {
        let next_id = studio.view().project.next_id;
        act(studio, Action::AddTrack { preset });
        let tracks = studio.view().project.tracks.iter();
        self.track = tracks.map(|t| t.id).filter(|id| *id >= next_id).max();
    }
}

/// In bars.
const LENGTHS: [u16; 5] = [2, 4, 8, 16, 32];
/// In beats a minute: as far from its own tempo a pattern still feels the same.
const CLOSE: f32 = 12.0;

/// A drummer before it is added.
#[derive(Clone, Debug, PartialEq)]
pub struct Drummer {
    groove: String,
    start: Tick,
    bars: u16,
    /// What is where it begins.
    at: &'static str,
    /// Its pattern has been played, and may still be.
    heard: bool,
}

impl Drummer {
    /// Along the cycle, or from the bar that the playhead is in.
    pub fn new(studio: &Studio) -> Self {
        let project = &studio.view().project;
        let (cycle, bar) = (project.cycle, project.time_sig.bar_ticks());
        let (from, end, at) = match cycle.on {
            true => (cycle.start as f64, cycle.end, "cycle"),
            false => (studio.status().tick, scene::last_end(project), "playhead"),
        };
        let start = time::floor(from, bar);
        // Enough to go with what is there already.
        let rest = time::nearest((end - start) as f64, bar) / bar;
        let enough = LENGTHS.into_iter().find(|n| Tick::from(*n) >= rest);
        let enough = enough.or(LENGTHS.last().copied());
        let [close, others] = by_tempo(studio);
        let first = close.first().or(others.first());
        Self {
            groove: first.map_or(String::new(), |g| g.id.clone()),
            start,
            bars: enough.filter(|_| rest > 0).unwrap_or(8),
            at,
            heard: false,
        }
    }
}

/// The patterns whose own tempo is close to that of the song, the closest first, and the others.
fn by_tempo(studio: &Studio) -> [Vec<GrooveInfo>; 2] {
    let tempo = studio.view().project.tempo;
    let away = |g: &GrooveInfo| (g.tempo - tempo).abs();
    let all = studio.catalog().grooves.iter().cloned();
    let (mut close, others): (Vec<_>, Vec<_>) = all.partition(|g| away(g) <= CLOSE);
    close.sort_by(|a, b| away(a).total_cmp(&away(b)));
    [close, others]
}

impl Arrange {
    pub(super) fn sheets(&mut self, ui: &Ui, studio: &mut Studio, state: &mut UiState) {
        self.panels(ui, studio, state);
        self.open = match self.open.take() {
            None => None,
            Some(Open::Sounds(sounds)) => self.sounds(ui, studio, sounds),
            Some(Open::Drummer(drummer)) => self.drummer(ui, studio, state, drummer),
            Some(Open::Menu { track, anchor }) => self.track_menu(ui, studio, state, track, anchor),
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

    /// The sheet stays open, so that one sound after the other can be tried on the guitar. All of that is one step to
    /// undo.
    fn sounds(&mut self, ui: &Ui, studio: &mut Studio, mut open: Sounds) -> Option<Open> {
        let view = studio.view();
        let tracks = &view.project.tracks;
        let track = tracks.iter().find(|t| Some(t.id) == open.track);
        if track.is_none() && !open.adds {
            return None;
        }
        let now = track.map(|t| (t.id, t.name.clone(), t.patch.id.clone()));
        let current = now.as_ref().map(|(_, _, patch)| patch.as_str());
        let full = now.is_none() && tracks.len() >= MAX_TRACKS;
        let (mut picked, mut hear, mut done) = (None, false, false);
        let title = open.title.clone();
        let close = Sheet::new(&title).width(620.0).show(ui.ctx(), |ui| {
            if full {
                return form::note(ui, &song_is_full());
            }
            let kinds = match view.my_sounds.is_empty() {
                true => &KINDS[..KINDS.len() - 1],
                false => &KINDS[..],
            };
            let name = |kind: &Option<Category>| kind.map_or("My sounds", super::heads::category);
            let names: Vec<&str> = kinds.iter().map(name).collect();
            let row = form::row(ui, 52.0);
            let chosen = kinds.iter().position(|k| *k == open.kind);
            if let Some(i) = places(ui, row, "kind", &names, chosen) {
                open.kind = kinds[i];
            }
            let patches: Vec<&Patch> = match open.kind {
                Some(kind) => {
                    let all = studio.catalog().patches.iter();
                    all.filter(|p| p.category == kind).collect()
                }
                None => view.my_sounds.iter().collect(),
            };
            let foot = if now.is_some() { 80.0 } else { 0.0 };
            let shown = KINDS.iter().position(|k| *k == open.kind);
            let foot = list(ui, ("sounds", shown), foot, |ui, opens| {
                for patch in patches {
                    let on = current.map(|id| id == patch.id);
                    let entry = match on {
                        Some(on) => Entry::choice(&patch.name, on),
                        None => Entry::deed(&patch.name),
                    };
                    let entry = entry.about(&patch.blurb).icon(Icon::of(patch.category));
                    let entry = entry.font(theme::text(size::VIEW)).tag(&patch.id);
                    let response = entry.show(ui);
                    if opens && on == Some(true) {
                        to_the_middle(ui, response.rect);
                    }
                    if response.clicked() {
                        picked = Some(patch.id.clone());
                    }
                }
            });
            let Some((_, name, _)) = &now else { return };
            let playing = studio.demo_is_playing();
            let (word, icon) = match playing {
                true => ("Stop", Icon::Stop),
                false => ("Hear it", Icon::Play),
            };
            let button = Button::new(word).icon(icon).icon_size(18.0).left();
            let button = button.known_as("Hear it");
            let wide = Button::new("Hear it").icon(icon).icon_size(18.0).size(ui).x;
            let left = foot.left() - Button::AIR;
            let at = Rect::from_min_size(
                pos2(left, foot.center().y - size::TOUCH / 2.0),
                vec2(wide, size::TOUCH),
            );
            hear = button.at(ui, at).clicked();
            let (answered, rest) = answer(ui, foot, "Done", true);
            done = answered;
            if open.adds {
                let words = format!("{name} is added. Another sound takes its place.");
                said(ui, rest.with_min_x(at.right() + 8.0), &words, "");
            }
        });
        if hear {
            match studio.demo_is_playing() {
                true => studio.stop_demo(),
                false => studio.play_demo(),
            }
        }
        match (picked, now) {
            (Some(preset), Some((track, ..))) => {
                studio.dispatch(Action::SetPreset { track, preset });
            }
            (Some(preset), None) => open.add(studio, preset),
            (None, _) => {}
        }
        if close || done {
            studio.stop_demo();
            studio.dispatch(Action::EndGesture);
            self.give_back(studio);
            return None;
        }
        Some(Open::Sounds(open))
    }

    /// Choosing a pattern lets it be heard. Nothing is in the song before the answer.
    fn drummer(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &mut UiState,
        mut open: Drummer,
    ) -> Option<Open> {
        let view = studio.view();
        let project = &view.project;
        let (sig, tempo) = (project.time_sig, project.tempo);
        let row = pick::drums(project, view.armed);
        let room = row.is_some() || project.tracks.len() < MAX_TRACKS;
        let silent = studio.status().state == TransportState::Stopped && !view.tuner;
        let playing = studio.status().previewing_groove;
        let [near, others] = by_tempo(studio);
        let (mut picked, mut add) = (None, false);
        let close = Sheet::new("Add a drummer").show(ui.ctx(), |ui| {
            let foot = list(ui, "patterns", 136.0, |ui, _| {
                let first = match near.is_empty() {
                    true => format!("None is close to your tempo, {tempo:.0} bpm"),
                    false => format!("Close to your tempo, {tempo:.0} bpm"),
                };
                let groups = [(first.as_str(), &near), ("Other tempos", &others)];
                for (i, (heading, grooves)) in groups.into_iter().enumerate() {
                    if i == 0 || !near.is_empty() {
                        form::heading(ui, heading, i == 0);
                    }
                    for groove in grooves {
                        let on = groove.id == open.groove;
                        let own = format!("{:.0} bpm", groove.tempo);
                        let says = format!("{}, {own}", groove.name);
                        let entry = Entry::choice(&groove.name, on).about(&groove.blurb);
                        let entry = entry.word(&own).says(&says).tag(&groove.id);
                        let entry = match (silent, on && playing) {
                            (false, _) => entry,
                            (true, false) => entry.icon(Icon::Play),
                            (true, true) => entry.icon(Icon::Stop),
                        };
                        if entry.font(theme::text(size::VIEW)).show(ui).clicked() {
                            picked = Some((groove.id.clone(), on && playing));
                        }
                    }
                }
            });
            let (length, foot) = foot.split_top_bottom_at_y(foot.top() + 60.0);
            let at = pos2(length.left(), length.center().y);
            let font = theme::medium(size::LABEL);
            let from = Align2::LEFT_CENTER;
            line(ui.painter(), at, from, "Bars", &font, theme::IVORY, 80.0);
            let labels = LENGTHS.map(|n| n.to_string());
            let labels = labels.each_ref().map(String::as_str);
            let chosen = LENGTHS.iter().position(|n| *n == open.bars);
            let cells = length.with_min_x(length.left() + 80.0);
            if let Some(i) = places(ui, cells, "bars", &labels, chosen) {
                open.bars = LENGTHS[i];
            }
            let (answered, rest) = answer(ui, foot, "Add drummer", room);
            add = answered;
            if !room {
                return said(ui, rest, &song_is_full(), "");
            }
            let len = Tick::from(open.bars) * sig.bar_ticks();
            let bars = words::bars(open.start, len, sig).to_lowercase();
            let landing = row.map(|row| (row, open.start..open.start + len));
            let goes = pick::what_goes(project, landing.as_slice(), &[]);
            let goes = goes.map_or(String::new(), |goes| goes.replacen('r', "R", 1) + ".");
            let plays = format!("Plays {bars}, where the {} is.", open.at);
            said(ui, rest, &plays, &goes);
        });
        if let Some((groove, again)) = picked {
            if silent {
                let groove = (!again).then(|| groove.clone());
                open.heard = groove.is_some();
                studio.dispatch(Action::PreviewGroove { groove });
            }
            open.groove = groove;
        }
        if !close && !add {
            return Some(Open::Drummer(open));
        }
        if open.heard {
            studio.dispatch(Action::PreviewGroove { groove: None });
        }
        if add {
            let next_id = studio.view().project.next_id;
            let (groove, start, bars) = (open.groove, open.start, open.bars);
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
        }
        None
    }

    fn track_menu(
        &mut self,
        ui: &Ui,
        studio: &mut Studio,
        state: &mut UiState,
        track: TrackId,
        anchor: Rect,
    ) -> Option<Open> {
        let project = &studio.view().project;
        let index = scene::track_index(project, track)?;
        let found = &project.tracks[index];
        let room = project.tracks.len() < MAX_TRACKS;
        let items = [
            Item::new("Rename").icon(Icon::Pencil),
            Item::new("Change sound").icon(Icon::of(found.patch.category)),
            Item::new("Write notes at the playhead")
                .icon(Icon::Plus)
                .enabled(studio.view().recording.is_none()),
            Item::new("Move up")
                .icon(Icon::ChevronUp)
                .enabled(index > 0),
            Item::new("Move down")
                .icon(Icon::ChevronDown)
                .enabled(index + 1 < project.tracks.len()),
            // One line too low, and there is a copy instead of a track that is gone.
            Item::new("Duplicate").icon(Icon::Duplicate).enabled(room),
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
                let sounds = Sounds::of(studio, found);
                self.lend(studio, track);
                return Some(Open::Sounds(sounds));
            }
            Choice::Picked(2) => {
                self.write_notes(studio, state, track);
                return None;
            }
            Choice::Picked(3) => shift(-1),
            Choice::Picked(4) => shift(1),
            Choice::Picked(5) => Action::DuplicateTrack { track },
            Choice::Picked(_) => Action::DeleteTrack { track },
        };
        act(studio, action);
        None
    }
}

/// A list that scrolls by itself, from here down to the last `foot` pixels of the sheet, which stay. Returns those.
/// `add` hears when the list has just come, for showing what is chosen.
fn list(ui: &mut Ui, tag: impl Hash + Debug, foot: f32, add: impl FnOnce(&mut Ui, bool)) -> Rect {
    /// What a sheet leaves free above and below everything.
    const AIR: [f32; 2] = [8.0, 36.0];
    let sheet = ui.clip_rect();
    let above = AIR[0] + ui.cursor().top() - ui.min_rect().top();
    let foot = foot.max(AIR[1]);
    // A little less than there is, or a bar for scrolling would say that there is more.
    let high = (sheet.height() - above - foot - 1.0).max(96.0);
    let place = form::row(ui, high + foot - AIR[1]);
    let area = Rect::from_x_y_ranges(sheet.x_range(), place.top()..=place.top() + high);
    let tag = Id::NULL.with(tag);

    let now = ui.ctx().cumulative_frame_nr();
    let before: u64 =
        ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default(tag.with("seen")), now));
    let opens = before + 1 < now;
    let mut part = ui.new_child(UiBuilder::new().max_rect(area).id_salt(tag));
    part.set_clip_rect(area.intersect(sheet));
    let scroll = ScrollArea::vertical().id_salt(tag).auto_shrink(false);
    let scroll = match opens {
        true => scroll.vertical_scroll_offset(0.0),
        false => scroll,
    };
    let out = scroll.show(&mut part, |ui| {
        let margin = Margin {
            left: (place.left() - sheet.left()) as i8,
            right: (sheet.right() - place.right()) as i8,
            top: 6,
            bottom: 12,
        };
        Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.set_width(place.width());
            let ((), has) = among(ui, |ui| add(ui, opens));
            // What the keys lead to comes into sight.
            let (now, last) = (has.map(|(id, _)| id), tag.with("focus"));
            let before = ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default(last), now));
            if let Some((_, rect)) = has.filter(|_| now != before) {
                ui.scroll_to_rect(rect.expand(16.0), None);
            }
        });
    });
    paint::fade_scrolled(ui.painter(), &out);
    if foot > AIR[1] {
        paint::divider(ui.painter(), sheet.x_range(), area.bottom());
    }
    Rect::from_x_y_ranges(place.x_range(), area.bottom()..=area.bottom() + foot)
}

fn song_is_full() -> String {
    format!("A song can hold {MAX_TRACKS} tracks. Delete one to make room.")
}

fn to_the_middle(ui: &Ui, rect: Rect) {
    ui.scroll_to_rect_animation(rect, Some(Align::Center), ScrollAnimation::none());
}

/// The answer at the right of a foot. Returns whether it was given, and the room that is left beside it.
fn answer(ui: &Ui, foot: Rect, word: &str, enabled: bool) -> (bool, Rect) {
    let button = Button::new(word).answer().enabled(enabled);
    let size = button.size(ui);
    let corner = pos2(foot.right() - size.x, foot.center().y - size.y / 2.0);
    let given = button.at(ui, Rect::from_min_size(corner, size)).clicked();
    (given, foot.with_max_x(corner.x - 16.0))
}

/// What an answer will do, or has done, or what comes first. What matters most stands out.
pub(super) fn said(ui: &Ui, rect: Rect, words: &str, loud: &str) {
    let all = match loud {
        "" => words.to_string(),
        _ => format!("{words} {loud}"),
    };
    let inks = [(words, theme::QUIET), (&all[words.len()..], theme::IVORY)];
    let mut job = LayoutJob::default();
    job.wrap.max_width = rect.width();
    for (part, ink) in inks {
        job.append(part, 0.0, TextFormat::simple(theme::text(size::BODY), ink));
    }
    let galley = ui.painter().layout_job(job);
    let corner = pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(corner, galley, theme::QUIET);
    status(ui, rect, "said", &all);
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
