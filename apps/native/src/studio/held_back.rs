//! A song the app did not survive opening.
//!
//! The last song comes back by itself at every start. If one ever takes the app down, by its size or by a fault of
//! ours, it would do so again and again, and nobody could get at anything any more. So a marker stands beside the
//! recovery file until the restored song has been on the screen for a moment. When the next start finds one, the
//! song stays on disk and the player decides, see [`Studio::held_back`].

use super::Studio;
use crate::files::{self, Marker, Recovery};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Shown until the player has pressed one of the two buttons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldBack {
    /// Of the song.
    pub title: String,
    /// What happened, in one sentence.
    pub text: String,
    /// What the buttons do.
    pub advice: &'static str,
}

/// Words for the buttons.
pub const OPEN_ANYWAY: &str = "Open it anyway";
pub const START_EMPTY: &str = "Start empty";

const ADVICE: &str =
    "Nothing of it is lost. If you start empty, the song stays on this computer, and you can \
    try it again later.";

/// How long a restored song has to be there without taking the app down, and how many pictures of it.
const LONG_ENOUGH: Duration = Duration::from_secs(4);
const PICTURES: u32 = 10;

/// A song that was opened by itself and has to prove itself.
#[derive(Default)]
pub(super) struct Trial {
    held_back: Option<HeldBack>,
    marker: Option<Marker>,
    /// The song on trial is the one that was held back.
    second_try: bool,
    /// Since the first picture.
    since: Option<Instant>,
    pictures: u32,
}

impl Studio {
    /// The song that was not opened again because the app had closed unexpectedly while it did. Show it with two
    /// buttons: [`Studio::open_held_back`] and [`Studio::start_empty`]. Everything else works meanwhile; without
    /// an answer the question comes back at the next start.
    pub fn held_back(&self) -> Option<&HeldBack> {
        self.trial.held_back.as_ref()
    }

    /// "Open it anyway". It takes the place of the song that is open now, so ask first when that
    /// [`Studio::has_unsaved_changes`]. Should it take the app down once more, the next start asks again.
    pub fn open_held_back(&mut self) {
        // A song that is refused because of a recording is not a damaged one.
        if self.trial.held_back.is_none() || self.must_finish_recording() {
            return;
        }
        self.trial.held_back = None;
        self.begin_trial(true);
        let opened = match Recovery::held_back(&self.disk.places) {
            // Only a picture of the question.
            Ok(None) => true,
            Ok(Some(recovery)) => self.recover(recovery),
            Err(_) => false,
        };
        if !opened {
            self.trial.second_try = false;
            self.end_trial();
            self.leave_behind();
        }
    }

    /// "Start empty": go on with the song that is open now. The other one goes among the songs when there is no
    /// saved file of it, and a notice says so.
    pub fn start_empty(&mut self) {
        if self.trial.held_back.take().is_some() {
            self.leave_behind();
        }
    }

    /// Ask the question without anything having happened, for pictures and tests of the interface.
    pub fn pretend_held_back(&mut self, title: &str) {
        self.trial.held_back = Some(HeldBack::new(title.into()));
        self.ctx.request_repaint();
    }

    fn leave_behind(&mut self) {
        let title = match Recovery::held_back(&self.disk.places) {
            Ok(Some(recovery)) => Some(recovery.title()),
            _ => None,
        };
        if let Some(kept) = Recovery::leave_behind(&self.disk.places) {
            // What nobody can read is no song, and the list under Songs would only promise one.
            match title.and_then(|title| self.put_under_songs(&kept, &title)) {
                Some(listed) => self.disk.exported = Some(listed),
                None => self.say_where(&kept),
            }
        }
        self.ctx.request_repaint();
    }

    pub(super) fn say_where(&mut self, kept: &Path) {
        self.notify(format!("The song is kept here: {}", kept.display()));
        self.disk.exported = Some(kept.into());
    }

    /// Next to the recovery file nobody would look for it. When it cannot be written among the songs, `None`, and it
    /// stays where it is.
    fn put_under_songs(&mut self, kept: &Path, title: &str) -> Option<PathBuf> {
        /// As many letters of the title as leave room for the rest in a file's name.
        const TITLE: usize = 60;
        let short: String = title.chars().take(TITLE).collect();
        let stem = files::file_stem(&format!("{}, left behind", short.trim()));
        let place = files::free_path(&self.disk.places.songs, &stem, files::SONG_EXTENSION);
        let song = fs::read(kept).ok()?;
        files::write_atomic(&place, &song).ok()?;
        let _ = fs::remove_file(kept);
        let name = files::song_title(&place);
        self.notify(format!("\"{title}\" is kept under Songs, as \"{name}\"."));
        Some(place)
    }

    /// At the start: did the last one get past opening the song?
    pub(super) fn look_for_held_back(&mut self) {
        let places = &self.disk.places;
        if Marker::is_left_over(places) {
            Recovery::hold_back(places);
        }
        let title = match Recovery::held_back(places) {
            Ok(None) => return,
            Ok(Some(recovery)) => recovery.title(),
            Err(_) => "Untitled".into(),
        };
        self.trial.held_back = Some(HeldBack::new(title));
    }

    /// The song that is about to be opened has to prove itself.
    pub(super) fn begin_trial(&mut self, second_try: bool) {
        self.trial.marker = Some(Marker::put(&self.disk.places, second_try));
        self.trial.second_try = second_try;
        (self.trial.since, self.trial.pictures) = (None, 0);
    }

    /// Once a frame.
    pub(super) fn outlast_the_song(&mut self) {
        if self.trial.marker.is_none() {
            return;
        }
        let since = *self.trial.since.get_or_insert_with(Instant::now);
        self.trial.pictures += 1;
        let left = LONG_ENOUGH.saturating_sub(since.elapsed());
        if left.is_zero() && self.trial.pictures >= PICTURES {
            self.end_trial();
        } else {
            let soon = Duration::from_millis(50);
            self.ctx.request_repaint_after(left.max(soon));
        }
    }

    /// The song has been open for a while, or the app is closed properly.
    pub(super) fn end_trial(&mut self) {
        let Some(marker) = self.trial.marker.take() else {
            return;
        };
        if std::mem::take(&mut self.trial.second_try) {
            // From here on it is the last song like any other.
            self.write_everything();
            // Unless there was no writing it: then it is asked about again.
            if self.disk.recovery_writable {
                let held = Recovery::held_back_file(&self.disk.places);
                self.disk.clerk.throw_away(&held);
            }
        }
        marker.take_away();
    }
}

impl HeldBack {
    fn new(title: String) -> Self {
        Self {
            text: format!(
                "Roadie closed unexpectedly while it was opening \"{title}\", so it has not opened it again."
            ),
            title,
            advice: ADVICE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{files, studio::tests::Bench};
    use rh_model::Action;
    use std::path::PathBuf;

    fn name(b: &mut Bench) -> String {
        b.studio().view().project.name.clone()
    }

    fn rename(b: &mut Bench, name: &str) {
        let name = name.into();
        b.studio().dispatch(Action::RenameProject { name });
    }

    fn marker(b: &Bench) -> PathBuf {
        b.folder.join("opening")
    }

    /// As if the app had been ended from outside in the first moments with the last song.
    fn crash(b: &mut Bench) {
        assert!(marker(b).exists(), "it is being watched");
        let what = std::fs::read(marker(b)).unwrap();
        b.close();
        assert!(!marker(b).exists(), "closed properly");
        std::fs::write(marker(b), what).unwrap();
    }

    #[test]
    fn a_song_that_took_the_app_down_waits_for_a_decision() {
        let mut b = Bench::new("crash");
        assert!(!marker(&b).exists(), "there was nothing to restore");
        rename(&mut b, "Heavy \"one\"");
        b.restart();
        assert_eq!(b.studio().held_back(), None);
        crash(&mut b);
        b.restart();
        assert_eq!(name(&mut b), "Untitled", "something to play on");
        let held = b.studio().held_back().unwrap().clone();
        assert_eq!(held.title, "Heavy \"one\"");
        assert!(held.text.contains("Heavy") && held.text.ends_with('.'));

        // No answer, and another song in the meantime.
        rename(&mut b, "Something else");
        b.restart();
        assert_eq!(name(&mut b), "Something else");
        assert!(b.studio().held_back().is_some(), "it asks again");

        b.studio().open_held_back();
        assert_eq!(name(&mut b), "Heavy \"one\"");
        assert_eq!(b.studio().held_back(), None);
        assert!(b.studio().has_unsaved_changes());
        // It does it again.
        crash_while_opening(&mut b);
        assert!(b.studio().held_back().is_some());
        b.studio().open_held_back();
        // This time it goes well, and from then on it is the last song like any other.
        b.restart();
        assert_eq!(b.studio().held_back(), None);
        assert_eq!(name(&mut b), "Heavy \"one\"");
    }

    /// The app ends before anything of the second try has been written.
    fn crash_while_opening(b: &mut Bench) {
        let held = Recovery::held_back_file(&files::Places::under(&b.folder));
        let (song, what) = (
            std::fs::read(&held).unwrap(),
            std::fs::read(marker(b)).unwrap(),
        );
        b.close();
        std::fs::write(&held, song).unwrap();
        std::fs::write(marker(b), what).unwrap();
        b.restart();
    }

    #[test]
    fn starting_empty_keeps_what_was_never_saved() {
        let mut b = Bench::new("crash-empty");
        rename(&mut b, "Heavy");
        b.restart();
        crash(&mut b);
        b.restart();
        b.studio().start_empty();
        let said = b.studio().take_notice().unwrap();
        assert!(said.contains("\"Heavy, left behind\""), "{said}");
        let kept = b.studio().exported_file().unwrap().to_path_buf();
        b.studio().open_path(&kept);
        b.until("the song", |s| s.view().project.name == "Heavy");
        b.restart();
        assert_eq!(b.studio().held_back(), None);
    }

    /// "You can try it again later" is only true of a song that is found again.
    #[test]
    fn what_was_left_behind_stands_under_songs() {
        let mut b = Bench::new("crash-listed");
        rename(&mut b, "Heavy");
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        let saved = b.folder.join("songs/Heavy.roadie.json");
        let before = std::fs::read(&saved).unwrap();
        // A change that never got into its file.
        b.studio().dispatch(Action::SetTempo { bpm: 97.0 });
        b.run(2);
        b.restart();
        crash(&mut b);
        b.restart();
        b.studio().start_empty();
        b.studio().refresh_recent_songs();
        b.until("the list", |s| s.recent_songs().len() == 2);
        let songs = b.studio().recent_songs().to_vec();
        assert_eq!(songs[0].title, "Heavy, left behind", "the latest is first");
        assert_eq!(songs[1].title, "Heavy");
        assert_eq!(std::fs::read(&saved).unwrap(), before);
        let beside = std::fs::read_dir(&b.folder).unwrap().flatten();
        let mut names = beside.map(|entry| entry.file_name().to_string_lossy().into_owned());
        assert!(!names.any(|name| name.contains("left behind")), "only once");

        // Saved again it stays what it is, and the other song as well.
        b.studio().open_path(&songs[0].path);
        b.until("the song", |s| s.view().project.tempo == 97.0);
        assert_eq!(name(&mut b), "Heavy");
        b.studio().dispatch(Action::SetTempo { bpm: 98.0 });
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        assert_eq!(b.studio().recent_songs().len(), 2);
        assert_eq!(std::fs::read(&saved).unwrap(), before);
    }

    #[test]
    fn a_song_that_cannot_go_there_stays_where_it_is() {
        let mut b = Bench::new("crash-no-songs");
        rename(&mut b, "Heavy");
        b.restart();
        crash(&mut b);
        // Nothing can be written into a folder that is none.
        let songs = b.folder.join("songs");
        let _ = std::fs::remove_dir_all(&songs);
        std::fs::write(&songs, "in the way").unwrap();
        b.restart();
        b.studio().start_empty();
        let said = b.studio().take_notice().unwrap();
        let kept = b.studio().exported_file().unwrap().to_path_buf();
        assert!(said.contains(&*kept.to_string_lossy()), "{said}");
        let song = std::fs::read_to_string(&kept).unwrap();
        assert!(song.contains("\"Heavy\""));
    }

    #[test]
    fn starting_empty_leaves_a_saved_song_where_it_is() {
        let mut b = Bench::new("crash-saved");
        rename(&mut b, "Heavy");
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        b.run(2);
        b.restart();
        crash(&mut b);
        b.restart();
        assert_eq!(b.studio().held_back().unwrap().title, "Heavy");
        b.studio().start_empty();
        assert_eq!(b.studio().take_notice(), None, "it is in its file");
        assert!(b.folder.join("songs/Heavy.roadie.json").exists());
        b.restart();
        assert_eq!(b.studio().held_back(), None);
    }

    /// Both buttons stand for a window that has to go on.
    #[cfg(unix)]
    #[test]
    fn a_slow_drive_does_not_hold_up_the_answer() {
        for anyway in [true, false] {
            let mut b = Bench::new(&format!("crash-slow-{anyway}"));
            rename(&mut b, "Heavy");
            b.studio().save();
            b.until("the save", |s| !s.has_unsaved_changes());
            let file = b.studio().song_path().unwrap().to_path_buf();
            b.run(2);
            b.restart();
            crash(&mut b);
            crate::studio::tests::make_slow(&file);
            b.restart();
            while b.studio().take_notice().is_some() {}
            let since = Instant::now();
            if anyway {
                b.studio().open_held_back();
            } else {
                b.studio().start_empty();
            }
            let took = since.elapsed();
            assert!(took < Duration::from_secs(2), "{anyway}: {took:?}");
            if anyway {
                assert_eq!(name(&mut b), "Heavy");
                assert!(b.studio().has_unsaved_changes());
            } else {
                // Nobody knows whether it is in its file, so it is kept.
                let said = b.studio().take_notice().unwrap();
                assert!(said.contains("\"Heavy, left behind\""), "{said}");
            }
        }
    }

    /// The player opens the song from the list instead, goes on with it and saves. Then the question comes back.
    #[test]
    fn an_old_copy_that_was_held_back_does_not_take_the_place_of_newer_work() {
        let mut b = Bench::new("crash-older");
        rename(&mut b, "Heavy");
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        let file = b.studio().song_path().unwrap().to_path_buf();
        b.run(2);
        b.restart();
        crash(&mut b);
        b.restart();
        b.studio().open_path(&file);
        b.until("the song", |s| s.view().project.name == "Heavy");
        b.studio().dispatch(Action::SetTempo { bpm: 91.0 });
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        let newer = std::fs::read(&file).unwrap();
        b.restart();
        while b.studio().take_notice().is_some() {}
        b.studio().open_held_back();
        assert_ne!(b.studio().view().project.tempo, 91.0, "the old one");
        assert_eq!(b.studio().song_path(), None);
        assert!(b.studio().has_unsaved_changes());
        assert!(b
            .studio()
            .take_notice()
            .is_some_and(|n| n.contains("has changed in the meantime")));
        b.studio().save();
        b.until("the save", |s| !s.has_unsaved_changes());
        assert!(b.studio().song_path().is_some_and(|p| p != file));
        assert_eq!(std::fs::read(&file).unwrap(), newer);
    }

    /// The core refuses it then, which does not mean that something is wrong with it.
    #[test]
    fn a_song_that_was_held_back_waits_for_the_end_of_a_recording() {
        let mut b = Bench::new("crash-recording");
        rename(&mut b, "Heavy");
        b.restart();
        crash(&mut b);
        b.restart();
        b.studio().dispatch(Action::RecordOnFirstNote);
        b.run(4);
        b.studio().touch_on(1, 60, 100, 0);
        b.until("the recording", |s| s.view().recording.is_some());
        while b.studio().take_notice().is_some() {}
        b.studio().open_held_back();
        assert!(b.studio().held_back().is_some());
        let said = b.studio().take_notice().unwrap();
        assert!(said.starts_with("Finish recording first."), "{said}");
        assert_eq!(b.studio().take_notice(), None);
        b.studio().dispatch(Action::PlayStop);
        b.until("the end", |s| s.view().recording.is_none());
        b.studio().open_held_back();
        assert_eq!(name(&mut b), "Heavy");
    }

    #[test]
    fn a_song_that_has_been_open_for_a_while_is_trusted() {
        let mut b = Bench::new("trusted");
        rename(&mut b, "Fine");
        b.restart();
        assert!(marker(&b).exists());
        b.run(20);
        assert!(marker(&b).exists(), "too early to tell");
        b.studio().trial.since = Some(Instant::now() - LONG_ENOUGH);
        b.run(1);
        assert!(!marker(&b).exists());
    }

    /// A panic closes the window as well, but that is no proper way to go.
    #[test]
    fn a_panic_leaves_the_marker_behind() {
        let mut b = Bench::new("panic");
        rename(&mut b, "Heavy");
        b.restart();
        let folder = b.folder.clone();
        let studio = b.take_studio();
        let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _studio = studio;
            std::panic::resume_unwind(Box::new("on purpose"));
        }));
        assert!(crashed.is_err() && folder.join("opening").exists());
        b.restart();
        assert_eq!(b.studio().held_back().unwrap().title, "Heavy");
    }

    #[test]
    fn a_picture_of_the_question_touches_nothing() {
        let mut b = Bench::new("pretend-held");
        rename(&mut b, "Mine");
        b.studio().pretend_held_back("Night drive");
        assert_eq!(b.studio().held_back().unwrap().title, "Night drive");
        b.studio().open_held_back();
        assert_eq!(name(&mut b), "Mine");
        b.studio().pretend_held_back("Night drive");
        b.studio().start_empty();
        assert_eq!(b.studio().held_back(), None);
        assert_eq!(b.studio().take_notice(), None);
    }
}
