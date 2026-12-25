//! What surrounds the views and never moves: the line with the transport, and the one under it that says where you are.
//!
//! | file | |
//! |---|---|
//! | `top.rs` | the first line |
//! | `second.rs` | the second one: the views, what belongs to the view, messages, Tuner and Session |
//! | `guitar.rs` | the guitar's state, and the strip with the strings at the foot of a view |
//! | `overlay.rs` | the count-in, and waiting for the first note |
//! | `popups.rs` | the small panels that open from here |

mod guitar;
mod heard;
mod knock;
mod meter;
mod notices;
mod overlay;
mod popups;
mod second;
mod top;
mod words;

pub use guitar::{armed_peak, Surface, STRIP};
pub use heard::{note_name, note_names, Heard};
pub use meter::{loudness, Meter};
pub use notices::Notices;
pub use popups::{add_track, no_track, option, repeats, Popup};
pub use top::tempo_words;
pub use words::{mode_name, Pretend};

use knock::Knock;

use super::{jam::Door, state::SongWish, widgets::Swings};
use crate::{studio::Studio, theme};
use eframe::egui::{Rect, Ui};
use rh_model::Action;
use std::cell::{Cell, RefCell};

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
    pub heard: Heard,
    /// Whether Play shows the pedalboard instead of the sounds. The words in the second line set it.
    pub board: Cell<bool>,
    pub learning: bool,
    /// A view asked for the panel "Ask for a sound" during this frame, perhaps with words for its field.
    ask: Cell<bool>,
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
    /// Something else than messages was in the free part of the second line in this frame.
    taken: bool,
    /// Of the strings on the strip at the foot of Arrange and Mix.
    swings: RefCell<Swings>,
    master: Meter,
    tempo: popups::TempoPad,
    /// Where the open popup belongs, from this frame's layout.
    anchors: Anchors,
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
    /// Open the panel "Ask for a sound" and put the cursor into its field. For views, which only
    /// have the shell to look at.
    pub fn ask_for_a_sound(&self) {
        self.ask.set(true);
    }

    /// The same for a song that is not in the list: `wish` stands in the field, for example "The sound of
    /// Some Song by Somebody", and what comes of it is kept as `name`, the title of the song. When no service
    /// is set up yet, the panel starts with that and the words wait.
    pub fn ask_for(&self, wish: &str, name: &str) {
        let (wish, name) = (wish.into(), name.into());
        self.wish.set(Some(SongWish { wish, name }));
        self.ask.set(true);
    }

    /// Whether [`Shell::ask_for_a_sound`] was called since last time.
    pub(super) fn wants_to_ask(&self) -> bool {
        self.ask.take()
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

    /// Whether messages need another place than the second line, because somebody is at the door, for example.
    pub(super) fn row_is_taken(&self) -> bool {
        self.taken
    }

    /// Whether a message is about to be shown above the neck, in place of the chord.
    pub fn talks_above_the_neck(&self) -> bool {
        self.taken && !self.notices.is_empty()
    }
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
