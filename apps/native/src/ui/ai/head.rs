//! The head of every page of the panel: the way back, the title, where the panel stands, and the cross.

use super::{
    parts::{aloud, way, way_width},
    seen::Deed,
};
use crate::{
    files::{AgentMode, AgentPlacement},
    theme::{self, size},
    ui::{
        widgets::{
            icon_button, line, line_width,
            paint::{side_cross, side_margin},
            Button, Icon,
        },
        AskPage,
    },
};
use eframe::egui::{accesskit::Role, pos2, vec2, Align2, Rect, Ui};

pub const HEADER: f32 = 72.0;

/// The letters of a title get smaller before anything of it is cut.
const LETTERS: [f32; 4] = [26.0, 22.0, 19.0, 17.0];

pub struct Head<'a> {
    pub title: &'a str,
    /// There is a page behind this one.
    pub back: bool,
    /// The page that this one leads to.
    pub on: Option<&'a str>,
    /// Where the panel stands.
    pub mode: AgentMode,
}

/// What was tapped there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tap {
    Back,
    On,
    /// The panel should stand here.
    Place(AgentPlacement),
    Close,
}

impl Tap {
    /// What it asks for. `back`: the page behind this one.
    pub fn deed(self, back: Option<AskPage>) -> Option<Deed> {
        match self {
            Self::Back => back.map(Deed::Go),
            Self::On => Some(Deed::Design(None)),
            Self::Place(agent) => Some(Deed::Place(agent)),
            Self::Close => Some(Deed::Close),
        }
    }
}

impl Head<'_> {
    /// Draw it. Returns what was tapped, and where the way on stands when there was no room for it beside the title:
    /// at the end of the line below.
    pub fn show(&self, ui: &Ui, rect: Rect) -> (Option<Tap>, Option<Rect>) {
        let y = rect.center().y;
        let mut tap = None;
        let mut left = rect.left() + side_margin(ui);
        if self.back {
            let at = Rect::from_center_size(pos2(rect.left() + 34.0, y), vec2(48.0, 48.0));
            let button = icon_button(Icon::ChevronLeft, "Back").icon_size(18.0);
            if button.at(ui, at).clicked() {
                tap = Some(Tap::Back);
            }
            left = rect.left() + 58.0;
        }
        let close = side_cross(ui, rect);
        let end = close.left() - 4.0;
        let mut places = self.places(ui, end, y);
        let edge = |places: &[Place]| places.last().map_or(end, |p| p.at.left());
        // On a narrow panel the title needs the room more than the second way to move it.
        while places.len() > 1 && self.letters(ui, edge(&places) - left - size::GAP).is_none() {
            places.pop();
        }
        let edge = edge(&places);
        let room = edge - left - size::GAP;
        let letters = self.letters(ui, room);
        let font = theme::medium(letters.unwrap_or(LETTERS[LETTERS.len() - 1]));
        let (at, middle) = (pos2(left, y), Align2::LEFT_CENTER);
        let title = line(
            ui.painter(),
            at,
            middle,
            self.title,
            &font,
            theme::IVORY,
            room,
        );
        aloud(ui, title, "title", Role::Heading, self.title);

        let mut below = None;
        if let Some(on) = self.on {
            let wide = way_width(ui, on);
            let beside = title.right() + size::GAP + wide <= edge;
            let (right, middle) = match beside {
                true => (edge, y),
                false => (
                    rect.right() - side_margin(ui) + Button::AIR,
                    rect.bottom() + 20.0,
                ),
            };
            let corner = pos2(right - wide, middle - size::TOUCH / 2.0);
            let at = Rect::from_min_size(corner, vec2(wide, size::TOUCH));
            if way(ui, at, on).clicked() {
                tap = Some(Tap::On);
            }
            below = (!beside).then_some(at);
        }
        for place in places.iter().rev() {
            let button = Button::new(place.word).says(place.says).ink(theme::QUIET);
            if button.at(ui, place.at).clicked() {
                tap = Some(Tap::Place(place.leads));
            }
        }
        if icon_button(Icon::Close, "Close").at(ui, close).clicked() {
            tap = Some(Tap::Close);
        }
        (tap, below)
    }

    /// The largest letters in which the title fits.
    fn letters(&self, ui: &Ui, room: f32) -> Option<f32> {
        let fits = |size: &f32| line_width(ui.painter(), self.title, &theme::medium(*size)) <= room;
        LETTERS.into_iter().find(fits)
    }

    /// Where else the panel can stand, from the right.
    fn places(&self, ui: &Ui, mut right: f32, y: f32) -> Vec<Place> {
        let docked = AgentPlacement::default();
        let floating = AgentPlacement {
            mode: AgentMode::Floating,
            pos: None,
            size: Some([420, 620]),
        };
        let window = AgentPlacement {
            mode: AgentMode::Window,
            ..floating
        };
        let words: &[(&str, &str, AgentPlacement)] = match self.mode {
            AgentMode::Docked => &[("Float", "Float Roadie panel", floating)],
            AgentMode::Floating => &[("Dock", "Dock", docked), ("Window", "Window", window)],
            AgentMode::Window => &[("Dock", "Dock", docked)],
        };
        let place = |(word, says, leads): &(&'static str, &'static str, AgentPlacement)| {
            let wide = Button::new(word).size(ui).x;
            let at = Rect::from_center_size(pos2(right - wide / 2.0, y), vec2(wide, size::TOUCH));
            right = at.left() - 2.0;
            Place {
                word,
                says,
                leads: *leads,
                at,
            }
        };
        words.iter().map(place).collect()
    }
}

struct Place {
    word: &'static str,
    says: &'static str,
    leads: AgentPlacement,
    at: Rect,
}
