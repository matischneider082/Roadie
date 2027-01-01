//! What can be done with notes, in the row at the foot, and how they are shown, in the column at the left.

use super::{page, roll::Roll, select_all, Editor, Layout, LEAST_ABOVE};
use crate::{
    studio::Studio,
    ui::{
        arrange::{
            actions::{deed, Row, Shown},
            time::LEAD,
        },
        state::UiState,
        widgets::{icon_button, menu, Button, Choice, Icon, Item},
    },
};
use eframe::egui::{pos2, vec2, Rangef, Rect, Ui};
use rh_model::{Action, RegionId, Tick, PPQ};

const GRIDS: [(&str, Tick); 6] = [
    ("1/4", PPQ),
    ("1/8", PPQ / 2),
    ("1/8 triplet", PPQ / 3),
    ("1/16", PPQ / 4),
    ("1/16 triplet", PPQ / 6),
    ("1/32", PPQ / 8),
];

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    All,
    Lower,
    Higher,
    Tidy,
    Delete,
}

const TOOLS: [Tool; 5] = [
    Tool::All,
    Tool::Lower,
    Tool::Higher,
    Tool::Tidy,
    Tool::Delete,
];

/// The key that does the same.
fn key(tool: Tool) -> Option<&'static str> {
    match tool {
        Tool::All => Some("Ctrl + A"),
        Tool::Lower => Some("Shift + Down"),
        Tool::Higher => Some("Shift + Up"),
        Tool::Tidy => None,
        Tool::Delete => Some("Delete"),
    }
}

impl Editor {
    /// Returns true when the user is done.
    pub(super) fn tools(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        state: &mut UiState,
        id: RegionId,
        at: &Layout,
        roll: &mut Roll,
    ) -> bool {
        let Some(found) = page(studio, id) else {
            return true;
        };
        let (region, bar, drums) = (found.region, found.sig.bar_ticks(), found.drums);
        let empty = region.notes.is_empty();
        let tidied = region.quantize.grid > 0;
        let playhead = studio.status().tick as Tick;
        let fitted = Roll::fit(region, drums, at.grid, bar, playhead);

        self.side(ui, at, roll, fitted);
        let finished = self.leave(ui, at);

        let any = !state.selected_notes.is_empty();
        let make = |i: usize, shown: Shown| {
            let octave = |icon, word| {
                let button = match shown {
                    Shown::Full => Button::new(word).icon(icon).icon_size(20.0),
                    _ => icon_button(icon, word).icon_size(22.0),
                };
                button.enabled(any && !drums)
            };
            match TOOLS[i] {
                Tool::All => Button::new("Select all").enabled(!empty),
                Tool::Lower => octave(Icon::ChevronDown, "Octave down"),
                Tool::Higher => octave(Icon::ChevronUp, "Octave up"),
                Tool::Tidy if shown == Shown::Glyph => {
                    deed(shown, "Tidy timing", "Tidy", Icon::Clock).lamp(tidied)
                }
                // The lamp says that it is on; a glyph beside it would be one sign too many.
                Tool::Tidy => {
                    let words = if shown == Shown::Full {
                        "Tidy timing"
                    } else {
                        "Tidy"
                    };
                    let button = Button::new(words).says("Tidy timing");
                    button.lamp(tidied).opens()
                }
                Tool::Delete => deed(shown, "Delete", "Delete", Icon::Trash).enabled(any),
            }
        };
        let row = Row {
            ends: Rangef::new(at.grid.left() + LEAD, at.text.max),
            y: at.foot.center().y,
            ways: &[Shown::Full, Shown::Short, Shown::Words, Shown::Glyph],
        };
        let (shown, places) = row.place(ui, 0.0, TOOLS.len(), make);
        let mut picked = None;
        for (i, rect) in places.into_iter().enumerate() {
            if make(i, shown).key(key(TOOLS[i])).at(ui, rect).clicked() {
                picked = Some((TOOLS[i], rect));
            }
        }
        match picked {
            None => {}
            Some((Tool::Tidy, rect)) => self.wants_tidy = Some(rect),
            Some((Tool::All, _)) => select_all(studio, state, id),
            Some((Tool::Delete, _)) => self.delete(studio, state, id),
            Some((tool, _)) => {
                let up = if tool == Tool::Higher { 12 } else { -12 };
                self.shift(ui, studio, state, id, 0, up);
                studio.dispatch(Action::EndGesture);
            }
        }
        self.choose_grid(ui);
        finished
    }

    /// The answer the editor waits for, and beside it how much of the window it takes. Returns true when the user is
    /// done.
    fn leave(&mut self, ui: &Ui, at: &Layout) -> bool {
        let y = at.foot.center().y;
        let done = Button::new("Done").answer();
        let size = done.size(ui);
        let rect = Rect::from_min_size(pos2(at.text.min, y - size.y / 2.0), size);
        let finished = done.at(ui, rect).clicked();
        let (words, icon) = if self.full {
            ("Show tracks", Icon::ChevronDown)
        } else {
            ("Full height", Icon::ChevronUp)
        };
        let start = rect.right() + 4.0;
        // As far as the first deed.
        let room = at.grid.left() + LEAD - Button::AIR - start;
        let height = Button::new(words).icon(icon).icon_size(20.0);
        let height = if height.size(ui).x <= room {
            height
        } else {
            Button::new(words)
        };
        let size = vec2(height.size(ui).x.min(room), 52.0);
        let rect = Rect::from_min_size(pos2(start, y - 26.0), size);
        if height.at(ui, rect).clicked() {
            self.share = if self.full {
                // On a low window even the first of them has to be asked for.
                let low = 1.0 - (LEAST_ABOVE + 4.0) / self.whole.height().max(1.0);
                self.usual.or((self.above < LEAST_ABOVE).then_some(low))
            } else {
                Some(1.0)
            };
        }
        finished
    }

    /// Under the name of the region: what a finger does, and on which lines notes land.
    fn side(&mut self, ui: &Ui, at: &Layout, roll: &mut Roll, fitted: Roll) {
        let mut y = at.side.top() + 6.0;
        let mut next = |button: &Button| {
            let size = vec2(button.size(ui).x, 48.0);
            let rect = Rect::from_min_size(pos2(at.text.min - Button::AIR, y), size);
            y += 48.0;
            rect
        };
        let select = Button::new("Select").lamp(self.selecting).left();
        // Its lamp hangs in the margin, so that the words stand under each other.
        let rect = next(&select).translate(vec2(-13.0, 0.0));
        if select.at(ui, rect).clicked() {
            self.selecting = !self.selecting;
        }
        let current = GRIDS.iter().find(|(_, g)| *g == self.grid);
        let current = current.map_or("1/16", |(name, _)| name);
        let caption = format!("Grid {current}");
        let grid = Button::new(&caption).opens().left();
        let rect = next(&grid);
        if grid.at(ui, rect).clicked() {
            self.grid_menu = Some(rect);
        }
        if self.full {
            // With the tracks in sight there is one above their names, which means the notes too.
            let all = Button::new("Show all").left().tag("editor");
            let rect = next(&all);
            if all.at(ui, rect).clicked() {
                *roll = fitted;
                self.moved = false;
            }
        }
    }

    /// Open the menu with the grids, for a picture.
    pub fn pretend_menu(&mut self) {
        let at = self.whole.left_bottom() + vec2(34.0, -360.0);
        self.grid_menu = Some(Rect::from_min_size(at, vec2(110.0, 48.0)));
    }

    fn choose_grid(&mut self, ui: &Ui) {
        let Some(anchor) = self.grid_menu else { return };
        let items = GRIDS.map(|(name, grid)| Item::new(name).checked(grid == self.grid));
        match menu(ui.ctx(), "editor grid", anchor, &items) {
            Choice::Open => {}
            Choice::Closed => self.grid_menu = None,
            Choice::Picked(i) => {
                self.grid = GRIDS[i].1;
                self.len = self.len.max(self.grid.min(PPQ));
                self.grid_menu = None;
            }
        }
    }
}
