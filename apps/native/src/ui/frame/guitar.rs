//! MIDI controller status above the playing surface, and the live string strip at the foot of Arrange
//! and Mix.

use super::{
    note_names, whole,
    words::{guitar_words, PLACE},
    Shell,
};
use crate::{
    studio::{guitar::InputState, GuitarLink, Studio},
    theme::{self, size},
    ui::widgets::{
        chevron, focus_ring, line, line_width,
        paint::{lamp, touched},
        Fretboard, Sounding,
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, FontId, Pos2, Rect, Sense, Ui, WidgetInfo,
};
use rh_model::{Track, TransportState, STRINGS};

/// Height of the strip with the strings.
pub const STRIP: f32 = 72.0;

/// Between the state of the guitar and the ends of what can be touched, on each side.
const AIR: f32 = 12.0;
/// The lamp before it, and the chevron after it.
const LAMP: f32 = 13.0;
const OPENS: f32 = 22.0;

impl Shell {
    /// The way to the sheet "Guitar and sound": a lamp, the name of what is connected or else of the sheet, and a chevron.
    /// `at` is where the words begin. While nothing plays, what helps follows, if there is room for all of it. Returns
    /// where that ends.
    pub fn guitar_state(
        &self,
        ui: &Ui,
        at: Pos2,
        room: f32,
        studio: &Studio,
        link: &GuitarLink,
        surface: Surface,
    ) -> f32 {
        let (on, name, help) = guitar_words(link, studio.status(), surface);
        // While a song runs nobody needs to be told how to begin, and a sound that is made of the strings themselves
        // is not played on the screen.
        let resting = studio.status().state == TransportState::Stopped
            && studio.guitar_input().state == InputState::NotNeeded;
        let help = help.filter(|_| resting);
        let painter = ui.painter();
        let fonts = [size::LABEL, size::BODY, size::SMALL].map(theme::label);
        let fits = |font: &FontId| line_width(painter, &name, font) + OPENS <= room;
        let font = fonts.iter().find(|font| fits(font)).unwrap_or(&fonts[2]);
        let wide = line_width(painter, &name, font).min(room - OPENS).max(24.0);
        let sign = at.x + wide + OPENS;
        let after = sign + 14.0;
        let ways = [(size::BODY, 1), (size::SMALL, 1), (size::SMALL, 2)];
        let ways = ways.map(|(size, rows)| (theme::text(size), rows));
        let beside = help
            .as_ref()
            .and_then(|help| whole(ui, help, theme::QUIET, at.x + room - after, &ways));
        let end = beside.as_ref().map_or(sign, |text| after + text.size().x);
        let high = at.y - size::TOUCH / 2.0..=at.y + size::TOUCH / 2.0;
        let rect = Rect::from_x_y_ranges(at.x - LAMP - AIR..=end + AIR, high);
        let response = ui.interact(rect, ui.unique_id().with("Guitar"), Sense::click());
        response.widget_info(|| {
            let says = match &help {
                Some(help) => format!("{PLACE}: {help}"),
                None if name == PLACE => name.clone(),
                None => format!("{PLACE}: {name}"),
            };
            WidgetInfo::labeled(Role::Button, true, says)
        });
        touched(ui, rect, &response);
        if response.has_focus() {
            focus_ring(ui, rect);
        }
        lamp(painter, at - vec2(LAMP, 0.0), on, 1.0);
        let left = Align2::LEFT_CENTER;
        line(painter, at, left, &name, font, theme::IVORY, wide + 1.0);
        chevron(ui, pos2(sign - OPENS / 2.0, at.y), true);
        if let Some(text) = beside {
            let corner = pos2(after, at.y - text.size().y / 2.0);
            painter.galley(corner, text, theme::QUIET);
        }
        if response.clicked() {
            self.guitar.set(true);
        }
        end
    }

    /// How much of a line the same takes from its lamp to its chevron, where there is no room for more than that.
    pub(super) fn guitar_width(ui: &Ui, studio: &Studio, link: &GuitarLink) -> f32 {
        /// Some keyboards have the name of their maker, their own and that of their socket.
        const LONGEST: f32 = 180.0;
        let (_, name, _) = guitar_words(link, studio.status(), Surface::None);
        let wide = line_width(ui.painter(), &name, &theme::label(size::LABEL));
        LAMP + wide.min(LONGEST) + OPENS
    }

    /// The state of the guitar in this part of a line.
    pub(super) fn guitar_within(&self, ui: &Ui, rect: Rect, studio: &Studio, link: &GuitarLink) {
        let at = rect.left_center() + vec2(LAMP, 0.0);
        self.guitar_state(ui, at, rect.width() - LAMP, studio, link, Surface::None);
    }

    /// Which track this is, with a menu of all of them. The words end at `right`, which is the middle of their height.
    /// Returns where they begin.
    pub fn track_menu(
        &self,
        ui: &Ui,
        right: Pos2,
        room: f32,
        studio: &Studio,
        track: &Track,
    ) -> f32 {
        let tracks = &studio.view().project.tracks;
        let number = tracks.iter().position(|t| t.id == track.id).unwrap_or(0) + 1;
        let count = format!("Track {number} of {}", tracks.len());
        // The name of the sound stands beside it already.
        let words = if track.name == track.patch.name {
            count.clone()
        } else {
            format!("{}, {number} of {}", track.name, tracks.len())
        };
        let painter = ui.painter();
        let font = theme::label(size::DENSE);
        let words = if line_width(painter, &words, &font) + 22.0 <= room {
            words
        } else {
            count
        };
        let wide = line_width(painter, &words, &font);
        let left = right.x - 22.0 - wide;
        let high = right.y - size::TOUCH / 2.0..=right.y + size::TOUCH / 2.0;
        let rect = Rect::from_x_y_ranges(left - AIR..=right.x + AIR, high);
        let response = ui.interact(rect, ui.unique_id().with("Track"), Sense::click());
        response.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                true,
                format!("Track: {}, {words}", track.name),
            )
        });
        touched(ui, rect, &response);
        if response.has_focus() {
            focus_ring(ui, rect);
        }
        let at = pos2(left, right.y);
        line(
            painter,
            at,
            Align2::LEFT_CENTER,
            &words,
            &font,
            theme::IVORY,
            wide + 1.0,
        );
        chevron(ui, pos2(right.x - 7.0, right.y), true);
        self.track_words.set(Some(rect));
        if response.clicked() {
            self.tracks.set(true);
        }
        left
    }

    /// The strings as they are played now, on a strip [`STRIP`] pixels high across the whole window: the state of the
    /// guitar and the chord before them, the strings from `nut` on. It is to be looked at; only the state can be tapped.
    pub fn strip(&self, ui: &Ui, rect: Rect, nut: f32, studio: &Studio, link: &GuitarLink) {
        let look = theme::measures(ui.ctx());
        let painter = ui.painter();
        let board = Fretboard::new(rect, nut);
        let tuning = studio.view().input.tuning;
        let strings = studio.status().strings;
        let sounding = strings.map(|live| live.on.then(|| Sounding::of(&live)));
        let mut swings = self.swings.borrow_mut();
        let lit = swings.follow(ui, &sounding, armed_peak(studio));
        let played: Vec<(u8, u8)> = (1u8..)
            .zip(&strings)
            .filter(|(_, live)| live.on)
            .map(|(string, live)| (live.fret, string))
            .collect();
        board.paint_board(painter, &played);
        for string in (1..=STRINGS as u8).rev() {
            let live = strings[string as usize - 1];
            let key = tuning[string as usize - 1].saturating_add(live.fret);
            let lit = lit[string as usize - 1];
            board.paint_lit(ui, string, lit, note_names(key));
        }
        let y = rect.center().y;
        let (chord, fresh) = self.heard.show(ui.ctx());
        let font = theme::sounding(look.chord_low);
        let ink = if fresh { theme::IVORY } else { theme::QUIET };
        let end = pos2(nut - 18.0, y);
        let room = nut - look.left - 60.0;
        let chord = line(painter, end, Align2::RIGHT_CENTER, chord, &font, ink, room);
        let at = pos2(look.left, y);
        let room = chord.left().min(end.x) - look.left - 12.0;
        self.guitar_state(ui, at, room, studio, link, Surface::None);
    }
}

/// How loud the track is on which the guitar plays, for the swing of its strings.
pub fn armed_peak(studio: &Studio) -> f32 {
    let armed = studio.view().armed;
    let mut tracks = studio.status().tracks.iter();
    let track = tracks.find(|t| Some(t.id) == armed);
    track.map_or(0.0, |t| t.peak)
}

/// What can be played on the screen where the state of the guitar stands, for the sentence that helps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Neck,
    Keys,
    /// Nothing: there is only room for a few words.
    None,
}
