//! What the interface remembers between frames that is not part of the song.

use rh_model::{Chosen, NoteId, RegionId, SectionId, SessionView};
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

/// What is selected in Arrange: some regions, or one section, and never both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection(Chosen);

impl Default for Selection {
    fn default() -> Self {
        Self(Chosen::Regions { ids: vec![] })
    }
}

impl From<Chosen> for Selection {
    fn from(what: Chosen) -> Self {
        Self(what)
    }
}

impl From<Vec<RegionId>> for Selection {
    fn from(ids: Vec<RegionId>) -> Self {
        Self(Chosen::Regions { ids })
    }
}

impl Selection {
    pub fn of(region: RegionId) -> Self {
        vec![region].into()
    }

    /// As the core wants to be told.
    pub fn what(&self) -> &Chosen {
        &self.0
    }

    /// The one that was added last stands at the end. There are none while a section is selected.
    pub fn regions(&self) -> &[RegionId] {
        match &self.0 {
            Chosen::Regions { ids } => ids,
            Chosen::Section { .. } => &[],
        }
    }

    /// The region, if there is just one.
    pub fn only(&self) -> Option<RegionId> {
        match self.regions() {
            [id] => Some(*id),
            _ => None,
        }
    }

    pub fn section(&self) -> Option<SectionId> {
        match self.0 {
            Chosen::Section { id } => Some(id),
            Chosen::Regions { .. } => None,
        }
    }

    pub fn has(&self, region: RegionId) -> bool {
        self.regions().contains(&region)
    }

    pub fn is_empty(&self) -> bool {
        self.regions().is_empty() && self.section().is_none()
    }

    /// Add a region, or take it away if it is there. A section is let go of.
    pub fn toggle(&mut self, region: RegionId) {
        let mut ids = self.regions().to_vec();
        match ids.iter().position(|id| *id == region) {
            Some(i) => drop(ids.remove(i)),
            None => ids.push(region),
        }
        *self = ids.into();
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// What moves when this region is moved: all of them if it is one of them, otherwise only itself.
    pub fn along_with(&self, region: RegionId) -> Vec<RegionId> {
        if self.has(region) {
            self.regions().to_vec()
        } else {
            vec![region]
        }
    }

    fn tidy(&mut self, view: &SessionView) {
        match &mut self.0 {
            Chosen::Regions { ids } if ids.is_empty() => {}
            Chosen::Regions { ids } => {
                let regions = view.project.tracks.iter().flat_map(|t| &t.regions);
                let there: HashSet<RegionId> = regions.map(|r| r.id).collect();
                ids.retain(|id| there.contains(id));
            }
            Chosen::Section { id } => {
                if !view.sections.iter().any(|s| s.id == *id) {
                    self.clear();
                }
            }
        }
    }
}

/// Shared by the frame and all views. Things only one view cares about live in that view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiState {
    /// Which song the rest is about, as [`Studio::songs_opened`](crate::studio::Studio::songs_opened) counts them.
    pub song: Option<u32>,
    pub view: View,
    /// What is selected in Arrange.
    pub selected: Selection,
    /// `Select` is on in Arrange: a tap adds a region or takes it away, and a drag draws a box around some.
    pub selecting: bool,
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

    /// Forget what no longer exists, for example after Undo, and everything about the last song when `song` is another
    /// one. Called before every frame is drawn.
    pub fn tidy(&mut self, view: &SessionView, song: u32) {
        if self.song.replace(song).is_some_and(|last| last != song) {
            // Every song counts from low numbers, so the same ids now belong to something else.
            self.selected.clear();
            (self.selecting, self.open_region) = (false, None);
        }
        let find = |id: RegionId| {
            let mut regions = view.project.tracks.iter().flat_map(|t| &t.regions);
            regions.find(|r| r.id == id)
        };
        self.selected.tidy(view);
        // Nobody should come back to a switch they no longer remember. The notes have one of their own.
        self.selecting &= self.view == View::Arrange && self.open_region.is_none();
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

#[cfg(test)]
mod tests {
    use super::*;
    use rh_model::{SectionSpan, Template};
    use rh_session::Session;

    #[test]
    fn a_selection_is_some_regions_or_one_section() {
        let mut selected = Selection::from(Chosen::Section { id: 7 });
        assert_eq!((selected.section(), selected.only()), (Some(7), None));
        assert!(selected.regions().is_empty() && !selected.is_empty());
        selected.toggle(3);
        assert_eq!((selected.section(), selected.only()), (None, Some(3)));
        selected.toggle(5);
        assert_eq!((selected.regions(), selected.only()), (&[3, 5][..], None));
        assert_eq!(selected.along_with(3), [3, 5]);
        assert_eq!(selected.along_with(4), [4], "it is none of them");
        selected.toggle(3);
        selected.toggle(5);
        assert!(selected.is_empty());
    }

    #[test]
    fn what_is_gone_leaves_the_selection_and_the_rest_stays() {
        let mut session = Session::new();
        let template = Template::SlowSoul;
        session.dispatch(rh_model::Action::NewProject { template });
        let mut view = session.view().clone();
        let id = view.project.tracks[1].regions[0].id;
        let mut state = UiState {
            view: View::Arrange,
            selected: vec![id, 9999].into(),
            selecting: true,
            ..UiState::default()
        };
        state.tidy(&view, 1);
        assert_eq!(state.selected.only(), Some(id));
        assert!(state.selecting);

        let name = "Chorus".into();
        (view.sections, state.selected) = (
            vec![SectionSpan {
                id: 4,
                name,
                start: 0,
                end: 3840,
            }],
            Chosen::Section { id: 4 }.into(),
        );
        state.tidy(&view, 1);
        assert_eq!(state.selected.section(), Some(4));
        view.sections.clear();
        state.tidy(&view, 1);
        assert!(state.selected.is_empty());

        state.view = View::Mix;
        state.tidy(&view, 1);
        assert!(!state.selecting, "it goes off with the view");
    }
}
