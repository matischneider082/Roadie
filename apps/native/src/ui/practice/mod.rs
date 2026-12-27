//! The practice screen owns a separate score. Nothing here loads a project into
//! the session, moves its transport or introduces an edit into its undo history.
mod input;
mod stage;

use super::widgets::{form, line, Button, Entry, Fader, Icon};
use crate::{files, host::practice::Clock, studio::Studio, theme};
use eframe::egui::{pos2, vec2, Align2, Key, Rect, ScrollArea, Ui, UiBuilder};
use rh_practice::{Chart, Judge, Progress, Settings, Song};
use std::{
    path::PathBuf,
    sync::{
        atomic::Ordering,
        mpsc::{self, Receiver},
        Arc,
    },
    time::Duration,
};

const LEVELS: [&str; 4] = ["Rhythm", "Notes", "Groove", "Full part"];
const TITLES: [&str; 3] = ["Blinding Lights", "Uptown Funk", "Seven Nation Army"];

#[derive(Default)]
pub(super) struct Practice {
    song: Option<Song>,
    artist: String,
    settings: Settings,
    loading: Option<Receiver<Result<Prepared, String>>>,
    message: String,
    input: input::Input,
    run: Option<Run>,
    result: Option<(Progress, (u8, u32))>,
    loop_bars: bool,
    correction: usize,
    original: Option<Song>,
}

struct Run {
    clock: Arc<Clock>,
    rate: u32,
    judge: Judge,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.clock.stop.store(true, Ordering::Release);
    }
}

enum Prepared {
    Song(Song, String),
    Guide(Chart, Vec<f32>, u32),
    Cancelled,
}

#[derive(PartialEq)]
enum Move {
    Stay,
    Back,
    Start,
    Setup,
    Songs,
    Finish,
}

impl Practice {
    pub(super) fn show(&mut self, ui: &mut Ui, studio: &mut Studio) -> bool {
        let window = ui.max_rect();
        ui.painter().rect_filled(window, 0, theme::LOW);
        let rect = window.shrink2(vec2(28.0, 16.0));
        let mut ui = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("practice"));
        let ui = &mut ui;
        self.poll(studio);
        let back = ui.input(|i| i.key_pressed(Key::Escape));
        let what = if back {
            Move::Back
        } else if self.loading.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
            centred(
                ui,
                rect.center().y - 36.0,
                if self.song.is_some() {
                    "Preparing the count-in…"
                } else {
                    "Opening on this computer…"
                },
                30.0,
            );
            let at = Rect::from_center_size(rect.center() + vec2(0.0, 40.0), vec2(180.0, 52.0));
            if Button::new("Cancel").second().at(ui, at).clicked() {
                Move::Back
            } else {
                Move::Stay
            }
        } else if let Some(mut song) = self.song.take() {
            let next = if let Some(run) = &mut self.run {
                if studio.practice_rate() != Some(run.rate)
                    || studio.jam().is_live()
                    || studio.tuner_is_open()
                    || studio.clip_remaining().is_some()
                    || (self.input.microphone && input::monitoring(studio))
                    || studio.status().state != rh_model::TransportState::Stopped
                {
                    self.message =
                        "The audio device or transport changed. Stop the song and try again."
                            .into();
                    Move::Setup
                } else {
                    stage::play(
                        ui,
                        studio,
                        &song,
                        &self.artist,
                        &self.settings,
                        run,
                        &mut self.input,
                    )
                }
            } else if let Some((score, best)) = &self.result {
                result(
                    ui,
                    &song,
                    &mut self.settings,
                    score,
                    *best,
                    &mut self.loop_bars,
                )
            } else {
                self.setup(ui, studio, &mut song)
            };
            self.song = Some(song);
            next
        } else {
            self.choose(ui, studio)
        };
        if what != Move::Stay {
            ui.ctx().request_repaint();
        }
        match what {
            Move::Stay => (),
            Move::Back if self.loading.is_some() => self.loading = None,
            Move::Back if self.song.is_none() => return true,
            Move::Setup | Move::Back if self.run.is_some() => {
                self.input.release(studio);
                self.run = None;
            }
            Move::Back | Move::Songs => {
                self.remember(studio);
                self.input.release(studio);
                *self = Self::default();
            }
            Move::Setup => self.result = None,
            Move::Start => self.start(studio),
            Move::Finish => {
                self.input.release(studio);
                if let (Some(mut run), Some(song)) = (self.run.take(), &self.song) {
                    let score = run.judge.advance(run.judge.chart.duration + 1.0);
                    let s = &self.settings;
                    let id = format!(
                        "{}:{}:{}:{}:{}:{}:{}:{}",
                        song.id, s.part, s.level, s.speed, s.first, s.last, song.bpm, song.offset
                    );
                    let best = studio.practice_best(&id, score.accuracy, score.best);
                    if self.loop_bars {
                        run.clock.rewind();
                        run.judge = Judge::new(run.judge.chart.clone());
                        self.input.begin();
                        self.run = Some(run);
                    } else {
                        self.result = Some((score, best));
                    }
                }
            }
        }
        false
    }

    fn worker(&mut self, f: impl FnOnce() -> Result<Prepared, String> + Send + 'static) {
        let (send, receive) = mpsc::channel();
        self.message.clear();
        match std::thread::Builder::new()
            .name("practice".into())
            .spawn(move || {
                let _ = send.send(f());
            }) {
            Ok(_) => self.loading = Some(receive),
            Err(_) => self.message = "Could not start preparing the song. Try again.".into(),
        }
    }

    fn poll(&mut self, studio: &mut Studio) {
        let Some(job) = &self.loading else { return };
        let ready = match job.try_recv() {
            Ok(done) => done,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Could not prepare this song. Try another file.".into()),
        };
        self.loading = None;
        match ready {
            Err(message) => self.message = message,
            Ok(Prepared::Cancelled) => (),
            Ok(Prepared::Song(mut song, artist)) => {
                if song.estimated {
                    self.original = Some(song.clone());
                    if let Some(edits) = studio.practice_edits(&song.id) {
                        restore_edits(&mut song, edits);
                    }
                }
                self.settings = Settings::default();
                self.song = Some(song);
                self.artist = artist;
            }
            Ok(Prepared::Guide(chart, pcm, rate)) => {
                if studio.practice_rate() == Some(rate) {
                    if let Some(clock) = studio.practice_player().start(pcm, rate) {
                        self.input.begin();
                        self.input.bottom = chart
                            .cues
                            .iter()
                            .find_map(|c| c.keys.first())
                            .map_or(60, |k| (*k / 12 * 12).min(115));
                        self.run = Some(Run {
                            clock,
                            rate,
                            judge: Judge::new(chart),
                        });
                        return;
                    }
                }
                self.message = "The audio output changed. Try again.".into();
            }
        }
    }

    fn remember(&self, studio: &mut Studio) {
        let (Some(song), Some(original)) = (&self.song, &self.original) else {
            return;
        };
        let notes: Vec<_> = song.parts[0]
            .notes
            .iter()
            .zip(&original.parts[0].notes)
            .enumerate()
            .filter(|(_, (now, old))| now != old)
            .map(|(i, (cue, _))| (i, cue.time, cue.keys.first().copied()))
            .take(4096)
            .collect();
        let changed =
            song.bpm != original.bpm || song.offset != original.offset || !notes.is_empty();
        studio.save_practice_edits(
            &song.id,
            changed.then(|| files::Corrections {
                id: song.id.clone(),
                bpm: song.bpm,
                offset: song.offset,
                notes,
            }),
        );
    }

    fn start(&mut self, studio: &mut Studio) {
        self.remember(studio);
        self.result = None;
        let Some(mut song) = self.song.clone() else {
            return;
        };
        let Some(rate) = studio.practice_rate() else {
            self.message = "Connect an audio output, then try again.".into();
            return;
        };
        let settings = self.settings;
        self.worker(move || {
            if song.estimated {
                if let Some(part) = song.parts.first_mut() {
                    part.notes.retain(|cue| !cue.keys.is_empty());
                    part.notes.sort_by(|a, b| a.time.total_cmp(&b.time));
                }
            }
            let chart = song.chart(&settings)?;
            let samples = song.render(&settings, rate)?;
            Ok(Prepared::Guide(chart, samples, rate))
        });
    }

    fn open(&mut self, studio: &Studio, path: Option<PathBuf>, hit: Option<(String, String)>) {
        let dialog = studio.practice_dialog();
        self.worker(move || {
            let path = path.or_else(|| {
                dialog
                    .set_title("Play a song")
                    .add_filter(
                        "Roadie, MIDI, MP3 or WAV",
                        &["json", "mid", "midi", "mp3", "wav"],
                    )
                    .pick_file()
            });
            let Some(path) = path else {
                return Ok(Prepared::Cancelled);
            };
            let bytes = files::read_up_to(&path, rh_practice::MAX_BYTES).map_err(|e| {
                if e.kind() == std::io::ErrorKind::FileTooLarge {
                    "Choose a file up to 96 MiB."
                } else {
                    "Could not read this file. Check its location and try again."
                }
            })?;
            let mut song = Song::open(
                &path.file_name().unwrap_or_default().to_string_lossy(),
                &bytes,
            )?;
            let mut artist = String::new();
            if let Some((title, by)) = hit {
                if matches_title(&song.name, &title) {
                    song.name = title;
                    artist = by;
                }
            }
            Ok(Prepared::Song(song, artist))
        });
    }

    fn choose(&mut self, ui: &mut Ui, studio: &Studio) -> Move {
        if header(ui, "Play a song", "Back") {
            return Move::Back;
        }
        let area = body(ui);
        let [left, right] = halves(area);
        column(ui, left, "music", |ui| {
            heading(ui, "Your music");
            if Entry::deed("Current song")
                .icon(Icon::Play)
                .about(&studio.view().project.name)
                .show(ui)
                .clicked()
            {
                let project = studio.view().project.clone();
                self.worker(move || {
                    Ok(Prepared::Song(Song::from_project(&project)?, String::new()))
                });
            }
            if Entry::deed("Open a file")
                .icon(Icon::Folder)
                .about("Roadie, MIDI, MP3 or WAV")
                .show(ui)
                .clicked()
            {
                self.open(studio, None, None);
            }
            if !studio.recent_songs().is_empty() {
                form::heading(ui, "Saved songs", false);
            }
            for song in studio.recent_songs() {
                if Entry::deed(&song.title).tag(&song.path).show(ui).clicked() {
                    self.open(studio, Some(song.path.clone()), None);
                }
            }
        });
        column(ui, right, "hits", |ui| {
            heading(ui, "Try a hit");
            form::note(
                ui,
                "Choose your own file to play. Your music stays on this computer.",
            );
            ui.add_space(16.0);
            for title in TITLES {
                if let Some(hit) = studio.catalog().songs.iter().find(|s| s.title == title) {
                    if Entry::deed(&hit.title)
                        .font(theme::medium(22.0))
                        .about(&hit.artist)
                        .icon(Icon::Folder)
                        .show(ui)
                        .clicked()
                    {
                        self.open(studio, None, Some((hit.title.clone(), hit.artist.clone())));
                    }
                }
            }
        });
        footer(ui, &self.message);
        Move::Stay
    }

    fn setup(&mut self, ui: &mut Ui, studio: &Studio, song: &mut Song) -> Move {
        if header(ui, &song.name, "Songs") {
            return Move::Songs;
        }
        let [left, right] = halves(body(ui));
        let s = &mut self.settings;
        column(ui, left, "setup", |ui| {
            heading(ui, "Choose a part");
            if !song.parts.is_empty() {
                let index = s.part.min(song.parts.len() - 1);
                let row = form::row(ui, 50.0);
                let step = form::stepper(
                    ui,
                    row,
                    "Part",
                    &song.parts[index].name,
                    index > 0,
                    index + 1 < song.parts.len(),
                );
                s.part = index.saturating_add_signed(step as isize);
            }
            let pulse_only = song.estimated
                && song
                    .parts
                    .first()
                    .is_none_or(|part| part.notes.iter().all(|cue| cue.keys.is_empty()));
            if pulse_only {
                s.level = 0;
            }
            let cells = form::cells::<4>(form::row(ui, 52.0));
            for (i, r) in cells.into_iter().enumerate() {
                if Button::new(LEVELS[i])
                    .enabled((!pulse_only || i == 0) && (!self.input.microphone || i < 2))
                    .open(s.level as usize == i)
                    .at(ui, r)
                    .clicked()
                {
                    s.level = i as u8;
                }
            }
            form::note(
                ui,
                if pulse_only {
                    "No clear notes here. Tap any note to play the beat."
                } else {
                    [
                        "Tap the pulse with any note.",
                        "Follow the notes one at a time.",
                        "Play the rhythm of the part.",
                        "Play every note, including chords.",
                    ][s.level as usize]
                },
            );
            adjust(
                ui,
                "Speed",
                &format!("{}%", s.speed),
                s.speed > 50,
                s.speed < 110,
                |by| s.speed = (s.speed as i32 + by * 5) as u8,
            );
            let volume = (s.guide * 100.0).round() as i32;
            adjust(
                ui,
                "Guide volume",
                &format!("{volume}%"),
                volume > 0,
                volume < 100,
                |by| s.guide = (volume + by * 10).clamp(0, 100) as f32 / 100.0,
            );
            let bars = song.bars().max(1);
            let last = if s.last == 0 { bars } else { s.last.min(bars) };
            s.first = s.first.clamp(1, last);
            adjust(
                ui,
                "First bar",
                &s.first.to_string(),
                s.first > 1,
                s.first < last,
                |by| s.first = s.first.saturating_add_signed(by),
            );
            adjust(
                ui,
                "Last bar",
                &last.to_string(),
                last > s.first,
                last < bars,
                |by| s.last = last.saturating_add_signed(by),
            );
            let [a, b] = form::cells(form::row(ui, 48.0));
            if Button::new("Loop bars")
                .lamp(self.loop_bars)
                .at(ui, a)
                .clicked()
            {
                self.loop_bars = !self.loop_bars;
            }
            if Button::new("Whole song").at(ui, b).clicked() {
                s.first = 1;
                s.last = 0;
                self.loop_bars = false;
            }
        });
        column(ui, right, "listen", |ui| {
            heading(ui, "How to play");
            self.input.setup(ui, studio);
            if song.estimated {
                if let Some(original) = &self.original {
                    corrections(ui, song, original, &mut self.correction);
                    if Button::new("Reset estimates").show(ui).clicked() {
                        *song = original.clone();
                    }
                }
            }
        });
        if self.input.microphone && s.level > 1 {
            s.level = 1;
        }
        if s.last > song.bars() {
            s.last = 0;
        }
        let rect = ui.max_rect();
        let row = rect.with_min_y(rect.bottom() - 64.0);
        let button = row.with_min_x(row.right() - 210.0);
        let message = if self.message.is_empty() {
            "One bar to count you in. Your original song stays as it is."
        } else {
            &self.message
        };
        line(
            ui.painter(),
            row.left_center(),
            Align2::LEFT_CENTER,
            message,
            &theme::text(18.0),
            theme::CHOICE,
            row.width() - 224.0,
        );
        if Button::new("Start")
            .answer()
            .icon(Icon::Play)
            .at(ui, button)
            .clicked()
        {
            return Move::Start;
        }
        Move::Stay
    }
}

fn matches_title(name: &str, title: &str) -> bool {
    let normalise = |text: &str| {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    normalise(name).contains(&normalise(title))
}

fn restore_edits(song: &mut Song, edits: &files::Corrections) {
    if (30.0..=300.0).contains(&edits.bpm) && (0.0..song.duration).contains(&edits.offset) {
        song.bpm = edits.bpm;
        song.offset = edits.offset;
    }
    let duration = song.duration;
    let Some(part) = song.parts.first_mut() else {
        return;
    };
    for &(i, time, key) in edits.notes.iter().take(4096) {
        if key.is_none_or(|k| k < 128) && (0.0..duration).contains(&time) {
            if let Some(note) = part.notes.get_mut(i) {
                note.time = time;
                note.keys = key.into_iter().collect();
            }
        }
    }
    part.notes.sort_by(|a, b| a.time.total_cmp(&b.time));
}

fn corrections(ui: &mut Ui, song: &mut Song, original: &Song, index: &mut usize) {
    form::heading(ui, "Estimated from the recording", false);
    form::note(
        ui,
        "Check the beat grid and single notes. Corrections stay on this computer.",
    );
    adjust(
        ui,
        "Tempo",
        &format!("{:.1} bpm", song.bpm),
        song.bpm > 30.0,
        song.bpm < 300.0,
        |by| song.bpm = (song.bpm + by as f32).clamp(30.0, 300.0),
    );
    adjust(
        ui,
        "First beat",
        &format!("{:.2} s", song.offset),
        song.offset > 0.0,
        song.offset + 0.02 < song.duration,
        |by| song.offset = (song.offset + 0.02 * f64::from(by)).max(0.0),
    );
    let duration = song.duration;
    let Some(part) = song.parts.first_mut() else {
        return;
    };
    let n = part.notes.len();
    if n == 0 {
        return;
    }
    *index = (*index).min(n - 1);
    adjust(
        ui,
        "Note",
        &format!("{} of {n}", *index + 1),
        *index > 0,
        *index + 1 < n,
        |by| *index = index.saturating_add_signed(by as isize),
    );
    if n > 12 {
        let row = form::row(ui, 48.0);
        let mut position = *index as f32;
        if Fader::horizontal("Jump to note")
            .range(0.0..=(n - 1) as f32)
            .at(ui, row, &mut position)
            .changed
        {
            *index = (position.round() as usize).min(n - 1);
        }
    }
    let before = index
        .checked_sub(1)
        .map_or(0.0, |i| part.notes[i].time + 0.001);
    let after = part
        .notes
        .get(*index + 1)
        .map_or(duration, |cue| cue.time - 0.001);
    let cue = &mut part.notes[*index];
    if cue.keys.is_empty() {
        if Button::new("Restore this note").show(ui).clicked() {
            cue.keys.clone_from(&original.parts[0].notes[*index].keys);
        }
        return;
    }
    if let Some(key) = cue.keys.first_mut() {
        adjust(
            ui,
            "Pitch",
            &super::frame::note_name(*key),
            *key > 0,
            *key < 127,
            |by| *key = key.saturating_add_signed(by as i8),
        );
    }
    adjust(
        ui,
        "Time",
        &format!("{:.2} s", cue.time),
        cue.time - 0.02 >= before,
        cue.time + 0.02 <= after,
        |by| cue.time += f64::from(by) * 0.02,
    );
    if Button::new("Remove this note")
        .icon(Icon::Trash)
        .show(ui)
        .clicked()
    {
        cue.keys.clear();
    }
}

fn adjust(ui: &mut Ui, name: &str, value: &str, less: bool, more: bool, change: impl FnOnce(i32)) {
    let row = form::row(ui, 48.0);
    line(
        ui.painter(),
        row.left_center(),
        Align2::LEFT_CENTER,
        name,
        &theme::text(19.0),
        theme::CHOICE,
        row.width() * 0.40,
    );
    let step = form::stepper(
        ui,
        row.with_min_x(row.left() + row.width() * 0.4),
        name,
        value,
        less,
        more,
    );
    if step != 0 {
        change(step);
    }
}

fn column(ui: &mut Ui, rect: Rect, id: &str, show: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(id));
    child.set_clip_rect(rect);
    ScrollArea::vertical()
        .auto_shrink(false)
        .show(&mut child, |ui| {
            ui.set_width(rect.width() - 28.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            show(ui);
        });
}

fn header(ui: &Ui, title: &str, back: &str) -> bool {
    let rect = ui.max_rect();
    let row = rect.with_max_y(rect.top() + 60.0);
    line(
        ui.painter(),
        row.center(),
        Align2::CENTER_CENTER,
        title,
        &theme::medium(36.0),
        theme::IVORY,
        row.width() - 320.0,
    );
    Button::new(back)
        .icon(Icon::ChevronLeft)
        .at(ui, row.with_max_x(row.left() + 130.0))
        .clicked()
}

fn body(ui: &Ui) -> Rect {
    let rect = ui.max_rect();
    rect.with_min_y(rect.top() + 90.0)
        .with_max_y(rect.bottom() - 76.0)
        .shrink2(vec2(rect.width() * 0.05, 0.0))
}

fn halves(rect: Rect) -> [Rect; 2] {
    [
        rect.with_max_x(rect.center().x - 30.0),
        rect.with_min_x(rect.center().x + 30.0),
    ]
}

fn heading(ui: &mut Ui, title: &str) {
    let row = form::row(ui, 42.0);
    line(
        ui.painter(),
        row.left_center(),
        Align2::LEFT_CENTER,
        title,
        &theme::medium(29.0),
        theme::IVORY,
        row.width(),
    );
}

fn centred(ui: &Ui, y: f32, text: &str, size: f32) {
    let rect = ui.max_rect();
    line(
        ui.painter(),
        pos2(rect.center().x, y),
        Align2::CENTER_CENTER,
        text,
        &theme::medium(size),
        theme::IVORY,
        rect.width(),
    );
}

fn footer(ui: &Ui, message: &str) {
    centred(ui, ui.max_rect().bottom() - 32.0, message, 19.0);
}

fn result(
    ui: &Ui,
    song: &Song,
    s: &mut Settings,
    score: &Progress,
    best: (u8, u32),
    loop_bars: &mut bool,
) -> Move {
    if header(ui, &song.name, "Songs") {
        return Move::Songs;
    }
    let rect = ui.max_rect();
    let mid = rect.center();
    centred(
        ui,
        rect.top() + 86.0,
        &format!("{}   ·   {}% speed", LEVELS[s.level as usize], s.speed),
        20.0,
    );
    centred(ui, mid.y - 110.0, &format!("{}%", score.accuracy), 92.0);
    centred(
        ui,
        mid.y - 45.0,
        &format!("accuracy   ·   {} of {} notes", score.hits, score.total),
        23.0,
    );
    centred(ui, mid.y + 14.0, &format!("{} in a row", score.best), 30.0);
    centred(
        ui,
        mid.y + 60.0,
        &format!(
            "Personal best   {}%   ·   {} in a row",
            best.0.max(score.accuracy),
            best.1.max(score.best)
        ),
        20.0,
    );
    let first = score.weak.max(1);
    let last = (first + 3).min(if s.last == 0 { song.bars() } else { s.last });
    let retry = Rect::from_center_size(mid + vec2(0.0, 124.0), vec2(360.0, 56.0));
    if Button::new(&format!("Practise bars {first}–{last}"))
        .icon(Icon::Loop)
        .at(ui, retry)
        .clicked()
    {
        s.first = first;
        s.last = last;
        *loop_bars = false;
        return Move::Start;
    }
    let row = Rect::from_center_size(pos2(mid.x, rect.bottom() - 36.0), vec2(660.0, 64.0));
    let [next, settings, again] = form::cells(row);
    if Button::new("Next song").second().at(ui, next).clicked() {
        return Move::Songs;
    }
    if Button::new("Settings").at(ui, settings).clicked() {
        return Move::Setup;
    }
    if Button::new("Play again").answer().at(ui, again).clicked() {
        return Move::Start;
    }
    Move::Stay
}

impl super::Ui {
    /// Detached screenshot scene, using the same score and screens as a run.
    pub(crate) fn picture_practice(&mut self, studio: &mut Studio, state: &str) {
        let game = self.practice.insert(Practice::default());
        if state == "chooser" {
            return;
        }
        let Ok(song) = Song::from_project(&studio.view().project) else {
            return;
        };
        game.settings.part = 1.min(song.parts.len().saturating_sub(1));
        game.settings.level = 1;
        game.settings.speed = 80;
        if let Ok(chart) = song.chart(&game.settings) {
            let mut judge = Judge::new(chart);
            if state == "playing" {
                if let Some(rate) = studio.practice_rate() {
                    if let Some(clock) = studio.practice_player().start(Vec::new(), rate) {
                        game.run = Some(Run { clock, rate, judge });
                    }
                }
            } else if state == "results" {
                let score = judge.advance(judge.chart.duration);
                game.result = Some((score, (0, 0)));
            }
        }
        game.song = Some(song);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{tests::Stage, OpenSheet};
    use eframe::egui::{accesskit::Role, Modifiers};
    use rh_model::{Template, TransportState};

    fn wait_for_job(stage: &mut Stage) {
        let start = std::time::Instant::now();
        while stage
            .ui
            .practice
            .as_ref()
            .is_some_and(|p| p.loading.is_some())
        {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "worker took too long"
            );
            std::thread::sleep(Duration::from_millis(10));
            stage.rest(1);
        }
        stage.rest(2);
    }

    #[test]
    fn a_suggestion_only_labels_a_matching_song() {
        assert!(matches_title("02. BLINDING_lights (my mix)", TITLES[0]));
        assert!(!matches_title("An unrelated recording", TITLES[0]));
        assert!(!matches_title(TITLES[2], TITLES[1]));
    }

    #[test]
    fn practice_leaves_the_song_and_capture_alone() {
        let mut stage = Stage::new("practice");
        stage.screen = vec2(1140.0, 660.0);
        stage.studio().new_song(Template::SlowSoul);
        let original = stage.studio().view().project.clone();
        let revision = stage.studio().view().revision;
        stage.ui.state.sheet = Some(OpenSheet::Songs);
        stage.rest(4);
        stage.tap(Role::Button, "Play a song");
        for title in TITLES {
            assert!(stage.has(title), "{title}");
        }
        stage.tap(Role::Button, "Current song");
        wait_for_job(&mut stage);
        stage.ui.practice.as_mut().unwrap().settings.last = 1;
        stage.tap(Role::Button, "Start");
        wait_for_job(&mut stage);
        stage.tap(Role::Button, "Pause");
        stage.key(Modifiers::NONE, Key::R);
        assert_eq!(stage.state(), TransportState::Stopped);
        stage.tap(Role::Button, "Resume");
        stage.tap(Role::Button, "Keys");
        let mut left = [0.0; 4096];
        let mut right = left;
        let run = stage.ui.practice.as_ref().unwrap().run.as_ref().unwrap();
        let downbeat = run.judge.chart.count_in;
        for _ in 0..50 {
            if run.clock.seconds(run.rate) >= downbeat {
                break;
            }
            stage.end.render(&mut stage.rig, &mut left, &mut right);
        }
        stage.key(Modifiers::NONE, Key::Space);
        assert_eq!(stage.state(), TransportState::Stopped);
        for _ in 0..45 {
            stage.end.render(&mut stage.rig, &mut left, &mut right);
        }
        stage.rest(4);
        let score = &stage
            .ui
            .practice
            .as_ref()
            .unwrap()
            .result
            .as_ref()
            .unwrap()
            .0;
        assert_eq!(score.total, 4);
        assert_eq!(score.hits, 1);
        stage.tap(Role::Button, "Next song");
        stage.tap(Role::Button, "Back");
        assert!(stage.ui.practice.is_none());
        assert_eq!(stage.studio().view().project, original);
        assert_eq!(stage.studio().view().revision, revision);
        assert!(!stage.studio().view().can_capture);
    }
}
