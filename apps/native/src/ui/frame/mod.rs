//! What surrounds the views and never moves: the line with the transport, and the one under it that says where you are.
//!
//! | file | |
//! |---|---|
//! | `top.rs` | the first line |
//! | `second.rs` | the second one: the views, what belongs to the view, messages, Tuner and Session |
//! | `guitar.rs` | the way to "Guitar and sound", and the strip with the strings at the foot of a view |
//! | `pick.rs` | what Roadie looks like |
//! | `overlay.rs` | the count-in, and waiting for the first note |
//! | `popups.rs` | the small panels that open from here |

#[cfg(test)]
pub(in crate::ui) mod by_eye;
mod guitar;
mod heard;
mod knock;
mod meter;
mod notices;
mod overlay;
mod pick;
mod popups;
mod second;
#[cfg(test)]
mod tests;
mod top;
mod words;

pub use guitar::{armed_peak, Surface, STRIP};
pub use heard::{note_name, note_names, Heard};
pub use meter::{loudness, Meter};
pub use notices::Notices;
pub(in crate::ui) use pick::pick;
pub use popups::{
    add_track, caption, first_track, limits, no_track, option, repeats, Popup, CAPTION,
};
pub use top::tempo_words;
pub use words::{mode_name, Pretend};

use knock::Knock;

use super::{
    jam::{Door, News},
    state::SongWish,
    widgets::Swings,
};
use crate::{studio::Studio, theme};
use eframe::egui::{accesskit::Live, text::LayoutJob, Color32, FontId, Galley, Rect, Response, Ui};
use rh_model::Action;
use std::{
    cell::{Cell, RefCell},
    sync::Arc,
};

/// How the record button starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecordHow {
    /// A bar of clicks first.
    #[default]
    CountIn,
    /// With the first note.
    FirstNote,
}

impl RecordHow {
    /// What the player chose, now or in an earlier session.
    pub fn of(studio: &Studio) -> Self {
        if studio.record_on_first_note() {
            Self::FirstNote
        } else {
            Self::CountIn
        }
    }

    pub fn action(self) -> Action {
        match self {
            Self::CountIn => Action::ToggleRecord,
            Self::FirstNote => Action::RecordOnFirstNote,
        }
    }
}

/// The frame's own memory. Views see it as `&Shell` and ask it for things that it does after they are drawn.
#[derive(Default)]
pub struct Shell {
    pub notices: Notices,
    pub(super) layout: super::layout::Editor,
    pub heard: Heard,
    /// Whether Play shows the pedalboard instead of the sounds. The words in the second line set it.
    pub board: Cell<bool>,
    pub learning: bool,
    /// A song that is not in the list, to prefill in Sound design.
    wish: Cell<Option<SongWish>>,
    /// A view was tapped where it shows the state of the guitar.
    guitar: Cell<bool>,
    /// A view was tapped where it says which track this is, and where that is.
    tracks: Cell<bool>,
    track_words: Cell<Option<Rect>>,
    knock: Knock,
    /// Whether people who want to join are announced in the second line, rather than on an open page.
    pub(super) at_the_door: bool,
    door: Door,
    /// Who came and went in a session, and what guests did to the song.
    news: News,
    /// When the words in the middle of the second line were last away, because somebody at the door needed their room.
    made_room: Option<f64>,
    /// The free part of the second line could not hold what there was to say in this frame: something else than messages
    /// was there, or the message is too long.
    taken: bool,
    /// Of the strings on the strip at the foot of Arrange and Mix.
    swings: RefCell<Swings>,
    master: Meter,
    /// The main volume, and when it was moved last.
    main: Option<(f32, f64)>,
    before: Before,
    /// It was said that a recording is not coming. Once is enough, because the way out is the same for all of them.
    stand_in_told: bool,
    tempo: popups::TempoPad,
    /// Where the open popup belongs, from this frame's layout.
    anchors: Anchors,
}

/// How the song stood at the end of the last frame, to say what Undo has taken back.
#[derive(Default)]
struct Before {
    revision: u32,
    /// What Undo would have taken back.
    label: String,
}

#[derive(Clone, Copy)]
struct Anchors {
    record: Rect,
    click: Rect,
    tempo: Rect,
}

impl Default for Anchors {
    fn default() -> Self {
        let nowhere = Rect::ZERO;
        Self {
            record: nowhere,
            click: nowhere,
            tempo: nowhere,
        }
    }
}

impl Shell {
    /// Open Sound design for a song that is not in the list: `wish` stands in the field, for example "The sound of
    /// Some Song by Somebody", and what comes of it is kept as `name`, the title of the song. When no service
    /// is set up yet, the panel starts with that and the words wait.
    pub fn ask_for(&self, wish: &str, name: &str) {
        let (wish, name) = (wish.into(), name.into());
        self.wish.set(Some(SongWish { wish, name }));
    }

    /// What [`Shell::ask_for`] was called with since last time.
    pub(super) fn wants_words(&self) -> Option<SongWish> {
        self.wish.take()
    }

    /// Whether the guitar sheet was asked for since last time.
    pub(super) fn wants_the_guitar(&self) -> bool {
        self.guitar.take()
    }

    /// Whether the menu of the tracks was asked for since last time. It opens where the words are.
    pub(super) fn wants_the_tracks(&self) -> bool {
        self.tracks.take()
    }

    /// Whether messages need another place than the second line, because somebody is at the door, for example, or because
    /// they are too long for it.
    pub(super) fn row_is_taken(&self) -> bool {
        self.taken
    }

    /// Whether a message that has to be read now is about to be shown above the neck, in place of the chord.
    pub fn talks_above_the_neck(&self) -> bool {
        self.taken && !self.notices.is_empty()
    }
}

/// What stands here is read out as soon as it is there or changes: `at_once`, or when the screen reader has finished.
pub(in crate::ui) fn aloud(ui: &Ui, response: &Response, at_once: bool) {
    let live = if at_once {
        Live::Assertive
    } else {
        Live::Polite
    };
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_live(live));
}

/// These words in so many lines at most, with dots for what has no room.
fn laid(ui: &Ui, words: &str, font: FontId, ink: Color32, room: f32, rows: usize) -> Arc<Galley> {
    let mut job = LayoutJob::simple(words.into(), font, ink, room.max(0.0));
    job.wrap.max_rows = rows;
    ui.painter().layout_job(job)
}

/// These words in the first of these ways in which they are whole: a font, and in how many lines at most.
fn whole(
    ui: &Ui,
    words: &str,
    ink: Color32,
    room: f32,
    ways: &[(FontId, usize)],
) -> Option<Arc<Galley>> {
    let mut texts = ways
        .iter()
        .map(|(font, rows)| laid(ui, words, font.clone(), ink, room, *rows));
    texts.find(|text| !text.elided && text.size().x <= room)
}

/// 0 to 1 and back, about once a second. Steady when animations are off.
pub fn pulse(ui: &Ui) -> f32 {
    if !theme::motion() {
        return 1.0;
    }
    theme::keep_moving(ui.ctx());
    let time = ui.input(|i| i.time);
    (time * std::f64::consts::TAU * 0.9).cos() as f32 * 0.5 + 0.5
}
