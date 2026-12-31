//! The songs sheet: name, save, open, start new, export. Behind it, who made the sounds.

mod credits;

pub use credits::{show as show_credits, Leave};

use super::{
    keys,
    widgets::{
        ask, focus_ring, form, line,
        paint::{lamp, progress, touched},
        square, text_field, Button, Entry, Icon, Sheet, Side,
    },
};
use crate::{
    files::{ExportKind, RecentSong},
    studio::{
        held_back::{OPEN_ANYWAY, START_EMPTY},
        Exporting, Studio,
    },
    theme::{self, size},
};
use eframe::egui::{accesskit::Role, pos2, vec2, Align2, Context, Id, Rect, Sense, Ui, WidgetInfo};
use rh_model::{Action, Template};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

/// What replaces the current song.
#[derive(Clone, Debug, PartialEq)]
enum Next {
    New(Template),
    /// Ask Windows which file.
    Browse,
    Open(PathBuf),
    /// The one that was not opened by itself, see [`Studio::held_back`].
    HeldBack,
}

#[derive(Default)]
pub struct Songs {
    /// The name while it is typed.
    name: Option<String>,
    /// Waits for the answer about unsaved work.
    question: Option<Next>,
    /// Waits for the current song to be saved.
    after_saving: Option<(Next, Instant)>,
    was_open: bool,
    /// The question about the song that was held back was put off. It waits in the sheet.
    later: bool,
    /// The player wants to know who made the sounds.
    wants_credits: bool,
    pub(super) practice: bool,
    /// The export that is old news: only what was made since the sheet opened is mentioned.
    old_export: Option<PathBuf>,
    /// The sheet closed during an export, so what came of it is still news.
    left_exporting: bool,
}

/// Of the sheet.
pub const WIDTH: f32 = 600.0;

const TEMPLATES: [(Template, &str, &str); 3] = [
    (Template::JustPlay, "Just play", "One track with warm keys"),
    (Template::SlowSoul, "Slow soul", "Keys, bass, pad and drums"),
    (Template::Empty, "Empty", "Nothing in it yet"),
];

impl Songs {
    /// Start a new song, after asking when that would lose something.
    pub fn ask_for(&mut self, template: Template) {
        self.question = Some(Next::New(template));
    }

    /// Open a song that was chosen outside the app, after asking when that would lose something.
    pub fn ask_to_open(&mut self, path: PathBuf) {
        self.question = Some(Next::Open(path));
    }

    /// Whether to turn to the page about the sounds now.
    pub fn wants_credits(&mut self) -> bool {
        std::mem::take(&mut self.wants_credits)
    }

    /// Show the sheet if it is open. Returns true when it should close.
    pub fn show(&mut self, ctx: &Context, studio: &mut Studio, open: bool) -> bool {
        if open && !self.was_open {
            studio.refresh_recent_songs();
            if !self.left_exporting {
                self.old_export = studio.exported_file().map(Path::to_path_buf);
            }
        }
        if self.was_open {
            self.left_exporting = studio.exporting().is_some();
        }
        self.was_open = open;
        let mut close = self.continue_after_saving(studio);
        if open {
            let sheet = Sheet::new("Songs").side(Side::Left).width(WIDTH);
            close |= sheet.show(ctx, |ui| self.content(ui, studio));
            close |= self.practice;
            if close {
                self.finish_name(studio);
            }
        }
        if self.question.is_none() && self.after_saving.is_none() {
            self.question = studio.take_late_song().map(Next::Open);
        }
        if let Some(next) = self.question.clone() {
            close |= self.ask(ctx, studio, next);
        } else if !self.later && !open && self.after_saving.is_none() {
            self.ask_about_held_back(ctx, studio);
        }
        close
    }

    /// The last song took the app down while it opened, so it stayed closed. At the start the player decides.
    fn ask_about_held_back(&mut self, ctx: &Context, studio: &mut Studio) {
        let Some(held) = studio.held_back() else {
            return;
        };
        let body = format!("{} {}", held.text, held.advice);
        let answers = ["Not now", OPEN_ANYWAY, START_EMPTY];
        match ask(ctx, "Your last song stayed closed", &body, &answers) {
            None => {}
            Some(1) => self.question = Some(Next::HeldBack),
            Some(2) => studio.start_empty(),
            Some(_) => self.later = true,
        }
    }

    fn content(&mut self, ui: &mut Ui, studio: &mut Studio) {
        self.this_song(ui, studio);
        let ready = studio.status().state == rh_model::TransportState::Stopped
            && !studio.tuner_is_open()
            && !studio.jam().is_live()
            && studio.clip_remaining().is_none();
        let row = form::row(ui, size::TOUCH);
        self.practice = Button::new("Play a song")
            .icon(Icon::Play)
            .left()
            .enabled(ready)
            .at(ui, row)
            .clicked();
        if !ready {
            form::note(
                ui,
                "Stop playback or recording, end any session and close the tuner to practise.",
            );
        }
        self.held_back(ui, studio);
        form::heading(ui, "New song", false);
        let row = form::row(ui, 80.0);
        for (rect, (template, name, detail)) in columns::<3>(row).into_iter().zip(TEMPLATES) {
            if card(ui, rect, name, detail) {
                self.want(studio, Next::New(template));
            }
        }
        form::heading(ui, "Export", false);
        self.export(ui, studio);
        form::heading(ui, "Open", false);
        ui.scope(|ui| self.recent(ui, studio));
        form::heading(ui, "Keyboard shortcuts", false);
        ui.scope(|ui| credits::shortcuts(ui, &keys::LIST));
        ui.add_space(size::GAP);
        form::note(ui, keys::HANDS_FREE);
        form::heading(ui, "About the sounds", false);
        let row = form::row(ui, 52.0);
        let button = Button::new("Who made them");
        let at = row.min - vec2(Button::AIR, 0.0);
        let at = Rect::from_min_size(at, vec2(button.size(ui).x, row.height()));
        self.wants_credits |= button.at(ui, at).clicked();
    }

    fn this_song(&mut self, ui: &mut Ui, studio: &mut Studio) {
        let row = form::row(ui, 60.0);
        let id = Id::unique("song name");
        let current = &studio.view().project.name;
        let mut name = self.name.clone().unwrap_or_else(|| current.clone());
        let field = text_field(ui, row, id, &mut name, theme::medium(24.0));
        if field.has_focus() {
            self.name = Some(name.chars().take(80).collect());
        } else {
            self.finish_name(studio);
        }
        ui.add_space(4.0);
        ui.add_space(8.0);
        let row = form::row(ui, size::TOUCH);
        let dirty = studio.has_unsaved_changes() || studio.song_path().is_none();
        // It keeps its width when there is nothing to save, so that nothing moves.
        let button = Button::new("Save");
        let button = if dirty {
            button.answer()
        } else {
            button.second()
        };
        let save = Rect::from_min_size(row.min, vec2(button.size(ui).x + 12.0, row.height()));
        if button.at(ui, save).clicked() {
            studio.save();
        }
        let button = Button::new("Save as");
        let at = pos2(save.right() + size::GAP, row.top());
        let save_as = Rect::from_min_size(at, vec2(button.size(ui).x, row.height()));
        if button.at(ui, save_as).clicked() {
            studio.save_as();
        }
        let words = where_it_is(studio.song_path(), dirty, studio.keeps_unsaved_song());
        form::note(ui, &words);
    }

    /// The song that was held back at the start, for as long as nobody has decided.
    fn held_back(&mut self, ui: &mut Ui, studio: &mut Studio) {
        let Some(held) = studio.held_back().cloned() else {
            return;
        };
        form::heading(ui, "Your last song stayed closed", false);
        form::note(ui, &format!("{} {}", held.text, held.advice));
        ui.add_space(12.0);
        let row = form::row(ui, size::TOUCH);
        let empty = Button::new(START_EMPTY).second();
        let place = Rect::from_min_size(row.min, vec2(empty.size(ui).x, row.height()));
        if empty.at(ui, place).clicked() {
            studio.start_empty();
        }
        let open = Button::new(OPEN_ANYWAY);
        let corner = pos2(place.right() + size::GAP, row.top());
        let place = Rect::from_min_size(corner, vec2(open.size(ui).x, row.height()));
        if open.at(ui, place).clicked() {
            self.want(studio, Next::HeldBack);
        }
    }

    /// Take over the typed name, if there is one.
    fn finish_name(&mut self, studio: &mut Studio) {
        let Some(name) = self.name.take() else {
            return;
        };
        let name = name.trim().to_string();
        if !name.is_empty() && name != studio.view().project.name {
            studio.dispatch(Action::RenameProject { name });
            studio.dispatch(Action::EndGesture);
        }
    }

    fn export(&mut self, ui: &mut Ui, studio: &mut Studio) {
        let row = form::row(ui, 80.0);
        let exporting = studio.exporting().cloned();
        let kinds = [
            (ExportKind::Wav, "Audio (WAV)", "To listen to and share"),
            (ExportKind::Midi, "Notes (MIDI)", "For other music programs"),
            (
                ExportKind::Tracks,
                "Separate tracks",
                "One audio file for each track",
            ),
        ];
        for (rect, (kind, name, detail)) in columns::<3>(row).into_iter().zip(kinds) {
            if card(ui, rect, name, detail) && exporting.is_none() {
                self.old_export = studio.exported_file().map(Path::to_path_buf);
                match kind {
                    ExportKind::Wav => studio.export_wav(),
                    ExportKind::Tracks => studio.export_tracks(),
                    ExportKind::Midi => studio.export_midi(),
                }
            }
        }
        if let Some(exporting) = exporting {
            let row = form::row(ui, size::TOUCH);
            match exporting.kind {
                ExportKind::Wav => busy_line(ui, row, "Making the audio file"),
                ExportKind::Midi => busy_line(ui, row, "Making the MIDI file"),
                ExportKind::Tracks => making_tracks(ui, row, studio, &exporting),
            }
            return;
        }
        let made = studio.exported_file().map(Path::to_path_buf);
        if let Some(file) = made.filter(|f| self.old_export.as_ref() != Some(f)) {
            exported(ui, studio, &file);
            if let Some(about) = studio.about_exported() {
                form::note(ui, about);
            }
        }
    }

    fn recent(&mut self, ui: &mut Ui, studio: &mut Studio) {
        let row = form::row(ui, 52.0);
        let browse = Button::new("Browse for a song").icon(Icon::Folder);
        let wide = browse.size(ui).x;
        let rect = Rect::from_min_size(row.min - vec2(Button::AIR, 0.0), vec2(wide, row.height()));
        if browse.at(ui, rect).clicked() {
            self.want(studio, Next::Browse);
        }
        let songs = studio.recent_songs().to_vec();
        if songs.is_empty() {
            form::note(ui, "Songs you save appear here.");
            return;
        }
        let now = SystemTime::now();
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, song) in songs.iter().enumerate() {
            let row = form::row(ui, 52.0);
            let here = studio.song_path() == Some(song.path.as_path());
            if recent_row(ui, row, i, song, here, now) && !here {
                self.want(studio, Next::Open(song.path.clone()));
            }
        }
    }

    // ------------------------------------------------------------ leaving the current song

    fn want(&mut self, studio: &mut Studio, next: Next) {
        self.finish_name(studio);
        self.question = Some(next);
    }

    /// Returns true when the sheet has done its work.
    fn ask(&mut self, ctx: &Context, studio: &mut Studio, next: Next) -> bool {
        // Before any question, because no answer to it would lead to the other song.
        if studio.must_finish_recording() {
            self.question = None;
            return false;
        }
        if !studio.has_unsaved_changes() {
            self.question = None;
            return go(studio, next);
        }
        let name = &studio.view().project.name;
        let body = format!(
            "\"{name}\" has changes that are not saved. They are lost if you go on without saving."
        );
        let answers = ["Cancel", "Don't save", "Save first"];
        let Some(answer) = ask(ctx, "Save this song first?", &body, &answers) else {
            return false;
        };
        self.question = None;
        match answer {
            1 => go(studio, next),
            2 => {
                studio.save();
                self.after_saving = Some((next, Instant::now()));
                false
            }
            _ => false,
        }
    }

    /// Go on only once the song is safely on disk. When saving fails, a notice says so and
    /// everything stays as it is.
    fn continue_after_saving(&mut self, studio: &mut Studio) -> bool {
        let Some((next, since)) = self.after_saving.take() else {
            return false;
        };
        if !studio.has_unsaved_changes() {
            return go(studio, next);
        }
        if since.elapsed() < Duration::from_secs(5) {
            self.after_saving = Some((next, since));
        }
        false
    }
}

/// Returns true when the sheet has done its work.
fn go(studio: &mut Studio, next: Next) -> bool {
    // It may have begun while the song was being saved.
    if studio.must_finish_recording() {
        return false;
    }
    match next {
        Next::New(template) => studio.new_song(template),
        Next::Open(path) => studio.open_path(&path),
        Next::Browse => studio.open(),
        Next::HeldBack => studio.open_held_back(),
    }
    true
}

fn folder_words(path: &Path) -> String {
    let folder = path.parent().and_then(Path::file_name);
    match folder {
        Some(name) => format!("your \"{}\" folder", name.to_string_lossy()),
        None => path.display().to_string(),
    }
}

/// Equal columns, so far apart that what can be touched in one never reaches into the next.
fn columns<const N: usize>(row: Rect) -> [Rect; N] {
    const APART: f32 = 28.0;
    let step = (row.width() + APART) / N as f32;
    std::array::from_fn(|i| {
        let corner = pos2(row.left() + step * i as f32, row.top());
        Rect::from_min_size(corner, vec2(step - APART, row.height()))
    })
}

/// Something to do, with a line of explanation.
fn card(ui: &Ui, rect: Rect, name: &str, detail: &str) -> bool {
    Entry::deed(name).about(detail).at(ui, rect).clicked()
}

/// Which track it is making, and the way out.
fn making_tracks(ui: &mut Ui, row: Rect, studio: &mut Studio, exporting: &Exporting) {
    let button = Button::new("Cancel").enabled(!exporting.stopping);
    let end = row.right() + Button::AIR;
    let left = end - button.size(ui).x;
    let place = Rect::from_min_max(pos2(left, row.top()), pos2(end, row.bottom()));
    if button.at(ui, place).clicked() {
        studio.cancel_export();
    }
    let track = exporting.track.as_ref().filter(|_| !exporting.stopping);
    let words = match track {
        Some(track) => track.words.as_str(),
        None if exporting.stopping => "Clearing up",
        None => "Getting ready",
    };
    busy_line(ui, row.with_max_x(place.left() - 12.0), words);
    if let Some(note) = track.and_then(|t| t.note) {
        form::note(ui, note);
    }
}

/// Something is happening, and nobody knows for how long.
fn busy_line(ui: &Ui, rect: Rect, words: &str) {
    let response = ui.interact(rect, ui.unique_id().with("busy"), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, words));
    progress(ui, rect.x_range(), rect.bottom() - 6.0);
    let painter = ui.painter();
    let at = rect.left_center() - vec2(0.0, 6.0);
    let font = theme::text(size::DENSE);
    let room = rect.width();
    line(
        painter,
        at,
        Align2::LEFT_CENTER,
        words,
        &font,
        theme::IVORY,
        room,
    );
}

/// The finished file, and the way to it.
fn exported(ui: &mut Ui, studio: &mut Studio, file: &Path) {
    let row = form::row(ui, size::TOUCH);
    let button = Button::new("Show in folder").icon(Icon::Folder);
    let wide = button.size(ui).x;
    let end = row.right() + Button::AIR;
    let at = Rect::from_min_max(pos2(end - wide, row.top()), pos2(end, row.bottom()));
    if button.at(ui, at).clicked() {
        studio.show_in_folder(file);
    }
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let tick = square(row.left_center() + vec2(11.0, 0.0), 20.0);
    Icon::Check.paint(ui.painter(), tick, theme::IVORY);
    let font = theme::medium(size::LABEL);
    let from = row.left_center() + vec2(32.0, 0.0);
    let room = at.left() - from.x - 12.0;
    line(
        ui.painter(),
        from,
        Align2::LEFT_CENTER,
        &name,
        &font,
        theme::IVORY,
        room,
    );
}

fn recent_row(
    ui: &Ui,
    rect: Rect,
    i: usize,
    song: &RecentSong,
    here: bool,
    now: SystemTime,
) -> bool {
    let response = ui.interact(rect, ui.unique_id().with(("recent", i)), Sense::click());
    response
        .widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Open {}", song.title)));
    let painter = ui.painter();
    let outer = rect.expand2(vec2(14.0, 0.0));
    if here {
        lamp(painter, rect.left_center() - vec2(14.0, 0.0), true, 1.0);
    } else {
        touched(ui, outer, &response);
    }
    if response.has_focus() {
        focus_ring(ui, outer);
    }
    let when = if here {
        "Open now".into()
    } else {
        ago(now.duration_since(song.changed).unwrap_or_default())
    };
    let small = theme::text(size::SMALL);
    let at = rect.right_center();
    let right = line(
        painter,
        at,
        Align2::RIGHT_CENTER,
        &when,
        &small,
        theme::QUIET,
        160.0,
    );
    let font = theme::text(size::VIEW);
    let room = right.left() - rect.left() - 16.0;
    let at = rect.left_center();
    line(
        painter,
        at,
        Align2::LEFT_CENTER,
        &song.title,
        &font,
        theme::IVORY,
        room,
    );
    response.clicked()
}

/// How long ago, in words.
pub fn ago(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    let (n, unit) = match minutes {
        0 | 1 => return "Just now".into(),
        2..=59 => (minutes, "minute"),
        60..=1439 => (minutes / 60, "hour"),
        1440..=20159 => (minutes / 1440, "day"),
        20160..=86399 => (minutes / 10080, "week"),
        86400..=525599 => (minutes / 43200, "month"),
        _ => (minutes / 525_600, "year"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// Whether the open song is safe, in words. `kept`: it comes back after closing without being saved.
fn where_it_is(path: Option<&Path>, dirty: bool, kept: bool) -> String {
    match path {
        None if kept => "Not saved yet. Your work is kept safe until you save it.".into(),
        None => {
            "Not saved yet. Changes are not kept by themselves right now, so save your song.".into()
        }
        Some(_) if dirty => "Has changes that are not saved.".into(),
        Some(path) => format!("Saved in {}.", folder_words(path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{tests::Stage, OpenSheet};

    #[test]
    fn a_recording_that_begins_during_the_save_is_not_lost() {
        let mut s = Stage::new("recording during save");
        s.studio().dispatch(Action::RecordOnFirstNote);
        s.rest(4);
        s.studio().touch_on(1, 60, 100, 0);
        s.until("the recording", |s| s.view().recording.is_some());
        s.ui.state.sheet = Some(OpenSheet::Songs);
        // The answer was "Save first", and now the song is saved.
        s.ui.songs.after_saving = Some((Next::New(Template::SlowSoul), Instant::now()));
        s.rest(3);
        assert!(s.ui.songs.after_saving.is_none());
        assert!(s.says("Finish recording first."));
        assert_eq!(s.ui.state.sheet, Some(OpenSheet::Songs));
        assert!(s.studio().view().recording.is_some());
    }

    #[test]
    fn a_song_is_only_called_safe_while_it_is_kept() {
        assert!(where_it_is(None, true, true).contains("kept safe"));
        let not_kept = where_it_is(None, true, false);
        assert!(!not_kept.contains("safe") && not_kept.contains("save your song"));
    }

    #[test]
    fn time_is_told_in_words() {
        let words = |minutes: u64| ago(Duration::from_secs(minutes * 60));
        assert_eq!(words(0), "Just now");
        assert_eq!(words(5), "5 minutes ago");
        assert_eq!(words(60), "1 hour ago");
        assert_eq!(words(60 * 30), "1 day ago");
        assert_eq!(words(60 * 24 * 15), "2 weeks ago");
        assert_eq!(words(60 * 24 * 70), "2 months ago");
        assert_eq!(words(60 * 24 * 800), "2 years ago");
    }
}
