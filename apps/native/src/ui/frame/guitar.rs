//! The guitar where a guitarist looks: its state above the neck, and the strings on a strip at the foot of the views
//! that have none.

use super::{note_names, words::guitar_words, Shell};
use crate::{
    studio::{guitar::InputState, GuitarLink, Studio},
    theme::{self, size},
    ui::widgets::{
        chevron, focus_ring, line, line_width,
        paint::{lamp, touched},
        Fretboard, Sounding,
    },
};
use eframe::egui::{accesskit::Role, pos2, Align2, Pos2, Rangef, Rect, Sense, Ui, WidgetInfo};
use rh_model::{Track, TransportState, STRINGS};

/// Height of the strip with the strings.
pub const STRIP: f32 = 72.0;

impl Shell {
    /// The state of the guitar: a lamp, and "Jamstik, mode III" or the plain sentence that helps. A tap opens the guitar
    /// sheet. The lamp hangs left of `at`, which is the left end of the words and the middle of their height. Returns
    /// where they end.
    pub fn guitar_state(
        &self,
        ui: &Ui,
        at: Pos2,
        room: f32,
        studio: &Studio,
        link: &GuitarLink,
        surface: Surface,
    ) -> f32 {
        const AIR: f32 = 12.0;
        let (on, short, help) = guitar_words(link, studio.status(), surface);
        // While a song runs nobody needs to be told how to begin, and a sound that is made of the strings themselves
        // is not played on the screen.
        let resting = studio.status().state == TransportState::Stopped
            && studio.guitar_input().state == InputState::NotNeeded;
        let help = help.filter(|_| resting);
        let painter = ui.painter();
        let (font, ink) = match &help {
            Some(_) => (theme::text(size::LABEL), theme::QUIET),
            None => (theme::label(size::LABEL), theme::IVORY),
        };
        let words = help.as_ref().unwrap_or(&short);
        let fits = |s: &f32| line_width(painter, words, &theme::text(*s)) <= room;
        let font = if help.is_some() {
            theme::text(
                [font.size, size::BODY]
                    .into_iter()
                    .find(fits)
                    .unwrap_or(size::SMALL),
            )
        } else {
            font
        };
        let wide = line_width(painter, words, &font).min(room);
        let across = Rangef::new(at.x - 13.0 - AIR, (at.x + wide + AIR).max(at.x + 24.0));
        let high = at.y - size::TOUCH / 2.0..=at.y + size::TOUCH / 2.0;
        let rect = Rect::from_x_y_ranges(across, high);
        let response = ui.interact(rect, ui.unique_id().with("Guitar"), Sense::click());
        response
            .widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Guitar: {words}")));
        touched(ui, rect, &response);
        if response.has_focus() {
            focus_ring(ui, rect);
        }
        lamp(painter, at - eframe::egui::vec2(13.0, 0.0), on, 1.0);
        line(painter, at, Align2::LEFT_CENTER, words, &font, ink, room);
        if response.clicked() {
            self.guitar.set(true);
        }
        rect.right() - AIR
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
        const AIR: f32 = 12.0;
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
