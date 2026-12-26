//! What the interface remembers between frames that is not part of the song.

use rh_model::{NoteId, RegionId, SessionView};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Play,
    Arrange,
    Mix,
}

/// A sheet over everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenSheet {
    Songs,
    Guitar,
    /// About the sounds: who recorded them. A page behind the songs.
    Credits,
}

/// What the Roadie panel beside any view shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AskPage {
    /// Local guide and workstation controls.
    #[default]
    Roadie,
    /// Say what you want to hear.
    Ask,
    /// Which service answers.
    Services,
    /// Sign in with Antigravity, Claude, or ChatGPT subscriptions and browser bridge.
    SignIn,
    /// The key, model and address of the one that was chosen.
    Service,
    /// All its models.
    Models,
    /// AI apps that change sounds by themselves.
    Apps,
}

/// A wish about a song that the list behind "Which song?" does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SongWish {
    /// What stands in the field of "Roadie" then, for the player to send or change.
    pub wish: String,
    /// The song. A sound that comes of the wish is kept under this name.
    pub name: String,
}

/// Shared by the frame and all views. Things only one view cares about live in that view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiState {
    pub view: View,
    /// The region selected in Arrange.
    pub selected_region: Option<RegionId>,
    /// Notes selected in the editor; they belong to `open_region`.
    pub selected_notes: Vec<NoteId>,
    /// The region shown in the editor, if it is open.
    pub open_region: Option<RegionId>,
    pub sheet: Option<OpenSheet>,
    /// Play shows the pedalboard instead of the sounds, if there is room. While it does, the keys 1 to 6 are its
    /// footswitches.
    /// The Play view reads and changes this through [`Shell::board`](super::frame::Shell::board).
    pub board: bool,
    /// Whether it is really on the screen: a narrow window, a panel, the search for a song or a count-in may be in
    /// its place. As of the last frame.
    pub board_in_sight: bool,
    /// "Which song?" is on the screen, so everything that is typed is meant for it. As of the last frame.
    pub searching: bool,
    /// The panel beside the current view.
    pub ask: Option<AskPage>,
    /// The next frame puts the cursor into the panel's text field.
    pub type_wish: bool,
    /// The next frame puts these words into it. Views call
    /// [`Shell::ask_for`](super::frame::Shell::ask_for).
    pub wish: Option<SongWish>,
    /// Escape was pressed: the panel goes back a page, or closes when there is none behind.
    pub leave_page: bool,
    /// The panel "Session" at the right of any view. It covers "Roadie", which is there again when
    /// this one closes.
    pub session: bool,
}

impl UiState {
    /// Show a page of the panel "Roadie", from wherever the player is.
    pub fn show_ask(&mut self, page: AskPage) {
        (self.sheet, self.session) = (None, false);
        self.ask = Some(page);
    }

    /// Forget what no longer exists, for example after Undo. Called before every frame is drawn.
    pub fn tidy(&mut self, view: &SessionView) {
        let find = |id: RegionId| {
            let mut regions = view.project.tracks.iter().flat_map(|t| &t.regions);
            regions.find(|r| r.id == id)
        };
        self.selected_region = self.selected_region.filter(|id| find(*id).is_some());
        match self.open_region.and_then(find) {
            Some(_) if self.selected_notes.is_empty() => {}
            Some(region) => {
                let there: HashSet<NoteId> = region.notes.iter().map(|n| n.id).collect();
                self.selected_notes.retain(|id| there.contains(id));
            }
            None => {
                self.open_region = None;
                self.selected_notes.clear();
            }
        }
    }
}
