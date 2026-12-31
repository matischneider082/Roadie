//! Which song: one that is in Roadie already, a file of one's own, or one's own copy of a song everybody knows.

use super::{bars, column, foot, head, said, Frame, Move, Practice, Ready, TITLES};
use crate::{
    files,
    studio::Studio,
    theme,
    ui::{
        songs::ago,
        widgets::{Button, Entry, Icon},
    },
};
use eframe::egui::{accesskit::Role, Context, Ui};
use rh_model::{Action, Template};
use rh_practice::Song;
use std::{path::PathBuf, sync::OnceLock};

#[derive(Default)]
pub(super) struct Choice {
    /// The row that was tapped last. What came of it stands right under it.
    asked: String,
    /// What is open in Arrange, as of this revision.
    current: Option<(u32, Result<Song, String>)>,
    /// All saved songs are listed.
    all: bool,
}

/// The song that Roadie brings along.
fn example() -> Option<&'static Song> {
    static SONG: OnceLock<Option<Song>> = OnceLock::new();
    let make = || {
        let mut session = rh_session::Session::new();
        session.dispatch(Action::NewProject {
            template: Template::SlowSoul,
        });
        Song::from_project(&session.view().project).ok()
    };
    SONG.get_or_init(make).as_ref()
}

/// A line of the page: its name, what it is, and by what it is told apart.
struct Offer<'a> {
    name: &'a str,
    about: &'a str,
    tag: &'a str,
    /// Something of one's own has to be chosen first.
    asks: bool,
    enabled: bool,
}

impl Practice {
    pub(super) fn choose(&mut self, ui: &mut Ui, studio: &Studio) -> Move {
        let frame = Frame::of(ui);
        let mut wish = Move::Stay;
        if head(ui, frame.head, "Back", "Play a song", "") {
            wish = Move::Leave;
        }
        let [left, right] = Frame::halves(frame.body);
        column(ui, left, "ready", |ui| self.ready(ui, studio, &mut wish));
        column(ui, right, "own", |ui| self.own(ui, studio, &mut wish));
        foot(ui, frame.foot, "Your music stays on this computer.", "");
        wish
    }

    /// One line, and under it what came of a tap on it.
    fn offer(&mut self, ui: &mut Ui, wish: &mut Move, offer: &Offer) -> bool {
        let entry = Entry::deed(offer.name).about(offer.about).tag(offer.tag);
        let entry = entry.enabled(offer.enabled && self.loading.is_none());
        let response = if offer.asks {
            entry.icon(Icon::Folder).word("Choose a file").show(ui)
        } else {
            let font = theme::medium(20.0);
            entry.icon(Icon::Play).font(font).show(ui)
        };
        let asks = if offer.asks { ". Choose a file" } else { "" };
        said::describe(ui, &response, &format!("{}{asks}", offer.about));
        if offer.enabled {
            self.hands.greet(&response);
        }
        if response.clicked() {
            offer.tag.clone_into(&mut self.choice.asked);
        }
        self.answer(ui, offer.tag, wish);
        response.clicked()
    }

    fn answer(&self, ui: &mut Ui, tag: &str, wish: &mut Move) {
        if self.choice.asked != tag {
            return;
        }
        let (words, cancel) = if self.loading.is_some() && self.working.is_none() {
            ("Choose your file in the window that has opened.", "Cancel")
        } else if self.is_slow() {
            ("Reading your song on this computer…", "Cancel import")
        } else if self.message.is_empty() {
            return;
        } else {
            return said::news(ui, Role::Alert, &self.message);
        };
        said::news(ui, Role::Status, words);
        if Button::new(cancel).icon(Icon::Close).under(ui).clicked() {
            *wish = Move::Cancel;
        }
    }

    /// Everything that needs no file to be found: the song in Arrange, one that is always there, and what was saved.
    fn ready(&mut self, ui: &mut Ui, studio: &Studio, wish: &mut Move) {
        said::heading(ui, "Ready to play", true);
        let project = &studio.view().project;
        let revision = studio.view().revision;
        let known = self.choice.current.take();
        let (_, current) = known
            .filter(|known| known.0 == revision)
            .unwrap_or_else(|| (revision, Song::from_project(project)));
        let is_empty = project.tracks.iter().all(|track| track.regions.is_empty());
        let mut chosen = None;
        if current.is_ok() || !is_empty {
            // One that cannot be played for another reason says so once it is tapped.
            let about = current.as_ref().map_or_else(
                |_| "Current song".into(),
                |song| format!("Current song · {}", bars::count(song.bars())),
            );
            if self.offer(ui, wish, &Offer::of(&project.name, &about, "current")) {
                chosen = Some(current.clone());
            }
        }
        if let Some(song) = example().filter(|song| is_empty || song.name != project.name) {
            let about = format!("Roadie’s example · {}", bars::count(song.bars()));
            if self.offer(ui, wish, &Offer::of(&song.name, &about, "example")) {
                chosen = Some(Ok(song.clone()));
            }
        }
        if is_empty {
            let offer = Offer::of(&project.name, "Current song · no notes yet", "empty");
            let enabled = false;
            self.offer(ui, wish, &Offer { enabled, ..offer });
        }
        self.choice.current = Some((revision, current));
        match chosen {
            Some(Ok(song)) => self.take_up(song, String::new(), ui.ctx(), studio),
            Some(Err(why)) => self.message = why,
            None => {}
        }
        self.saved(ui, studio, wish);
    }

    fn saved(&mut self, ui: &mut Ui, studio: &Studio, wish: &mut Move) {
        /// So many are listed at once.
        const FEW: usize = 3;
        let is_other = |song: &&files::RecentSong| Some(song.path.as_path()) != studio.song_path();
        let saved: Vec<_> = studio.recent_songs().iter().filter(is_other).collect();
        if saved.is_empty() {
            return;
        }
        said::heading(ui, "Saved songs", false);
        let is_short = self.choice.all || saved.len() == FEW + 1;
        let few = if is_short { saved.len() } else { FEW };
        for song in saved.iter().take(few) {
            let when = song.changed.elapsed().map(ago).unwrap_or_default();
            let tag = song.path.to_string_lossy();
            if self.offer(ui, wish, &Offer::of(&song.title, &when, &tag)) {
                self.open(ui.ctx(), studio, Some(song.path.clone()), None);
            }
        }
        if saved.len() > few {
            let more = format!("{} more saved songs", saved.len() - few);
            self.choice.all = Button::new(&more).opens().under(ui).clicked();
        }
    }

    fn own(&mut self, ui: &mut Ui, studio: &Studio, wish: &mut Move) {
        let asks = |name, about| Offer {
            asks: true,
            ..Offer::of(name, about, name)
        };
        said::heading(ui, "Your own file", true);
        if self.offer(ui, wish, &asks("Open a file", "Roadie, MIDI, MP3 or WAV")) {
            self.open(ui.ctx(), studio, None, None);
        }
        said::heading(ui, "Bring your own copy", false);
        said::note(
            ui,
            "Roadie has no recording of these songs. Choose your own file to play along with it.",
        );
        for title in TITLES {
            let songs = &studio.catalog().songs;
            let Some(song) = songs.iter().find(|song| song.title == title) else {
                continue;
            };
            if self.offer(ui, wish, &asks(&song.title, &song.artist)) {
                let names = (song.title.clone(), song.artist.clone());
                self.open(ui.ctx(), studio, None, Some(names));
            }
        }
    }

    /// Read a file, or let the player find one first. The names of a well-known song go to a file that is called like
    /// it.
    fn open(
        &mut self,
        ctx: &Context,
        studio: &Studio,
        path: Option<PathBuf>,
        names: Option<(String, String)>,
    ) {
        let dialog = studio.practice_dialog();
        let has_path = path.is_some();
        self.work(ctx, move |say| {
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
                return Ok(Ready::Cancelled);
            };
            let _ = say.send(Ok(Ready::Chosen));
            let bytes = files::read_up_to(&path, rh_practice::MAX_BYTES).map_err(|e| {
                if e.kind() == std::io::ErrorKind::FileTooLarge {
                    "Choose a file up to 96 MB."
                } else {
                    "Could not read this file. Check its location and try again."
                }
            })?;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let mut song = Song::open(&name, &bytes)?;
            let mut artist = String::new();
            if let Some((title, by)) = names {
                if matches_title(&song.name, &title) {
                    (song.name, artist) = (title, by);
                }
            }
            Ok(Ready::Song(Box::new(song), artist))
        });
        if !has_path {
            // From here on it waits for the player.
            self.working = None;
        }
    }
}

impl<'a> Offer<'a> {
    fn of(name: &'a str, about: &'a str, tag: &'a str) -> Self {
        Self {
            name,
            about,
            tag,
            asks: false,
            enabled: true,
        }
    }
}

pub(super) fn matches_title(name: &str, title: &str) -> bool {
    let normalise = |text: &str| {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    normalise(name).contains(&normalise(title))
}
