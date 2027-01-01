//! The neck of a lesson: where its notes lie, and a finger, a name or a degree in each. Every other fret can be heard as well
//! and says what it is.

use super::Topic;
use crate::{
    studio::Studio,
    theme,
    ui::widgets::{focus_ring, line},
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Color32, PointerButton, Pos2, Rect, Response, Sense,
    Stroke, Ui, WidgetInfo,
};
use rh_guitar::harmony::Shape;

/// From the end of the neck to the nut: the name of a string, and its note without a finger.
const NUT: f32 = 78.0;
const OPEN: f32 = 44.0;
/// Beside a neck that stands, for the numbers of the frets.
const NUMBERS: f32 = 32.0;
/// A lesson knows so many places on a string, the first of them without a finger.
const PLACES: usize = 13;
/// So many frets of a neck that stands are there at least, to be recognised as one.
const LEAST: usize = 5;

pub(super) struct Board<'a> {
    pub topic: &'a Topic,
    /// Degrees instead of the names of notes.
    pub degrees: bool,
    pub standing: bool,
    /// What sounds is an example.
    pub playing: bool,
    /// The fret that was tapped last: its string, from 0, and its number.
    pub tapped: Option<(usize, u8)>,
}

/// Distances along the neck and across it, from the first string. Only places and what can be touched turn with the neck;
/// words, notes and the numbers of strings never do.
struct Ground {
    area: Rect,
    left: f32,
    standing: bool,
    /// The first and the last fret that are shown, by their place in the lesson.
    shown: (usize, usize),
    length: f32,
    /// Of a fret, along the neck.
    step: f32,
    /// Of a string, across it.
    row: f32,
}

impl Ground {
    fn point(&self, along: f32, across: f32) -> Pos2 {
        if self.standing {
            pos2(self.area.right() - across, self.area.top() + along)
        } else {
            pos2(
                self.area.left() + self.left + along,
                self.area.top() + across,
            )
        }
    }

    /// The middle of a place on a string.
    fn middle(&self, place: usize) -> f32 {
        match place {
            0 => NUT - OPEN / 2.0,
            _ => NUT + ((place - self.shown.0) as f32 + 0.5) * self.step,
        }
    }

    fn shows(&self, place: usize) -> bool {
        place == 0 || (self.shown.0..=self.shown.1).contains(&place)
    }

    /// How long a place is along the neck.
    fn long(&self, place: usize) -> f32 {
        if place == 0 {
            OPEN
        } else {
            self.step
        }
    }

    /// What can be touched there.
    fn cell(&self, string: usize, place: usize) -> Rect {
        let long = self.long(place);
        let size = if self.standing {
            vec2(self.row, long)
        } else {
            vec2(long, self.row)
        };
        let across = (string as f32 + 0.5) * self.row;
        Rect::from_center_size(self.point(self.middle(place), across), size)
    }
}

impl Board<'_> {
    /// Returns the fret that was tapped.
    pub fn show(&self, ui: &Ui, area: Rect, studio: &Studio) -> Option<(usize, u8)> {
        let look = theme::measures(ui.ctx());
        let data = &self.topic.data;
        let shape = self.topic.shape().map(|(_, shape)| shape);
        let (length, span) = if self.standing {
            (area.height(), area.width() - NUMBERS)
        } else {
            (area.width() - look.left - look.right, area.height())
        };
        let shown = match shape {
            Some(shape) if self.standing => around(shape, &data.frets),
            _ => (1, PLACES - 1),
        };
        let ground = Ground {
            area,
            left: look.left,
            standing: self.standing,
            shown,
            length,
            step: (length - NUT) / (shown.1 + 1 - shown.0) as f32,
            row: span / 6.0,
        };
        let below = match (self.standing, look.wide) {
            (true, _) => 14.0,
            (false, true) => 17.0,
            (false, false) => 8.0,
        };
        self.frets(ui, &ground, span + below);
        let mut tapped = None;
        for string in 0..data.open.len() {
            self.string(ui, &ground, string, shape);
            for (place, &fret) in data.frets.iter().enumerate() {
                if ground.shows(place) && self.fret(ui, &ground, (string, place), shape, studio) {
                    tapped = Some((string, fret));
                }
            }
        }
        tapped
    }

    fn frets(&self, ui: &Ui, ground: &Ground, numbers: f32) {
        let painter = ui.painter();
        let frets = &self.topic.data.frets;
        let (first, last) = ground.shown;
        let span = ground.row * 6.0;
        for place in first - 1..=last {
            let along = NUT + (place + 1 - first) as f32 * ground.step;
            let stroke = if place == 0 && frets[1] == 1 {
                Stroke::new(3.0, theme::QUIET)
            } else {
                Stroke::new(1.0, theme::HAIR)
            };
            painter.line_segment(
                [ground.point(along, 0.0), ground.point(along, span)],
                stroke,
            );
        }
        for place in std::iter::once(0).chain(first..=last) {
            let at = ground.point(ground.middle(place), numbers);
            let room = if self.standing { NUMBERS } else { ground.step };
            let (center, font) = (Align2::CENTER_CENTER, theme::label(15.0));
            let number = frets[place].to_string();
            line(painter, at, center, &number, &font, theme::QUIET, room);
        }
    }

    fn string(&self, ui: &Ui, ground: &Ground, string: usize, shape: Option<&Shape>) {
        let painter = ui.painter();
        let data = &self.topic.data;
        let across = (string as f32 + 0.5) * ground.row;
        let ink = theme::string_color(string as u8 + 1);
        let center = Align2::CENTER_CENTER;
        let name = data.roots[data.open[string] as usize % 12];
        let at = ground.point(15.0, across);
        line(painter, at, center, name, &theme::label(17.0), ink, 30.0);
        painter.line_segment(
            [
                ground.point(NUT, across),
                ground.point(ground.length, across),
            ],
            Stroke::new(1.2 + 0.4 * string as f32, theme::at_rest(ink)),
        );
        if shape.is_some_and(|shape| shape.frets[string].is_none()) {
            let at = ground.point(ground.middle(0), across);
            line(painter, at, center, "×", &theme::label(18.0), ink, 40.0);
        }
    }

    /// Returns whether it is to be heard.
    fn fret(
        &self,
        ui: &Ui,
        ground: &Ground,
        (string, place): (usize, usize),
        shape: Option<&Shape>,
        studio: &Studio,
    ) -> bool {
        let data = &self.topic.data;
        let fret = data.frets[place];
        let key = data.open[string] + fret;
        if key > 127 {
            return false;
        }
        let chord = self.topic.is_chord();
        let belongs = !chord || shape.is_some_and(|shape| shape.frets[string] == Some(fret));
        let tone = data.tones.iter().find(|tone| tone.pitch == key % 12);
        let hit = ground.cell(string, place);
        let at = hit.center();
        let radius = (ground.row.min(ground.long(place)) * 0.42).min(26.0);
        let id = ui.unique_id().with(("hear", string, place));
        let Some(tone) = tone.filter(|_| belongs) else {
            // Nothing to stop at on the way through the notes of the lesson, but a finger finds out what it is.
            let response = ui.interact(hit, id, Sense::CLICK);
            let own = self.tapped == Some((string, fret));
            let own = own && (self.playing || response.is_pointer_button_down_on());
            if own || self.is_played(string, key, studio) {
                let name = data.roots[key as usize % 12];
                let ring = Stroke::new(1.5, theme::IVORY);
                ui.painter().circle(at, radius, theme::GROUND, ring);
                self.write(ui, at, radius, name, theme::IVORY);
            }
            return tapped(ui, &response);
        };
        let response = ui.interact(hit, id, Sense::click());
        let name = format!("String {}, fret {fret}, {}", string + 1, tone.name);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        if response.has_focus() {
            focus_ring(ui, hit);
        }
        let fill = if self.sounds(key, studio) || response.hovered() {
            theme::IVORY
        } else {
            theme::string_color(string as u8 + 1)
        };
        ui.painter().circle_filled(at, radius, fill);
        if tone.degree == "1" {
            let ring = Stroke::new(1.5, theme::IVORY);
            ui.painter().circle_stroke(at, radius + 3.0, ring);
        }
        let finger = shape.map(|shape| shape.fingers[string].to_string());
        let label: &str = match &finger {
            Some(finger) => finger,
            None if self.degrees => tone.degree,
            None => &tone.name,
        };
        self.write(ui, at, radius, label, theme::LOW);
        tapped(ui, &response)
    }

    fn write(&self, ui: &Ui, at: Pos2, radius: f32, words: &str, ink: Color32) {
        let font = theme::sounding((radius * 1.05).clamp(15.0, 22.0));
        let (center, room) = (Align2::CENTER_CENTER, radius * 2.0 + 6.0);
        line(ui.painter(), at, center, words, &font, ink, room);
    }

    /// Whether this key is to be heard, wherever it is played.
    fn sounds(&self, key: u8, studio: &Studio) -> bool {
        // An example is heard as it is; what is played is transposed on its way to the sound.
        let transpose = if self.playing {
            0
        } else {
            i16::from(self.topic.transpose)
        };
        let source = i16::from(key) - transpose;
        (0..128).contains(&source)
            && studio.status().keys[source as usize / 32] >> (source % 32) & 1 == 1
    }

    /// Whether the guitar plays this key on this string.
    fn is_played(&self, string: usize, key: u8, studio: &Studio) -> bool {
        let live = &studio.status().strings[string];
        let sounds = i16::from(live.key) + i16::from(self.topic.transpose);
        !self.playing && live.on && sounds == i16::from(key)
    }
}

/// Sound on press. A complete tap between two frames counts as well, and so does whoever presses it without a pointer.
fn tapped(ui: &Ui, response: &Response) -> bool {
    let pressed = ui.input(|i| i.pointer.primary_pressed());
    (pressed && response.is_pointer_button_down_on())
        || (response.clicked() && (pressed || !response.clicked_by(PointerButton::Primary)))
}

/// The part of the neck that a shape lies in, by places in the lesson: a fret more on both sides of it, or the first ones
/// where it lies near the nut.
fn around(shape: &Shape, frets: &[u8; PLACES]) -> (usize, usize) {
    let fingers = shape.frets.iter().flatten().filter(|fret| **fret > 0);
    let places: Vec<usize> = fingers
        .filter_map(|fret| frets.iter().rposition(|f| f == fret))
        .collect();
    let (Some(&low), Some(&high)) = (places.iter().min(), places.iter().max()) else {
        return (1, LEAST);
    };
    if usize::from(frets[high]) <= LEAST {
        return (1, LEAST);
    }
    let last = (high + 1).max(low + LEAST - 2).min(PLACES - 1);
    let first = (low - 1).clamp(1, last + 1 - LEAST);
    (first, last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_guitar::harmony::{lesson, Selection};

    #[test]
    fn a_neck_that_stands_shows_all_of_a_shape_and_little_more() {
        let standard = [64, 59, 55, 50, 45, 40];
        for root in 0..12 {
            for index in 0..21 {
                for inversion in 0..3 {
                    let study = Selection {
                        root,
                        index,
                        inversion,
                        ..Selection::default()
                    };
                    let all = lesson(study, standard, 0).shapes;
                    for (i, shape) in all.iter().enumerate() {
                        let data = lesson(Selection { shape: i, ..study }, standard, 0);
                        let (first, last) = around(shape, &data.frets);
                        let what = format!("{shape:?}: {first} to {last}");
                        assert!((LEAST..=6).contains(&(last + 1 - first)), "{what}");
                        let shown = &data.frets[first..=last];
                        for fret in shape.frets.iter().flatten().filter(|f| **f > 0) {
                            assert!(shown.contains(fret), "{what}");
                        }
                    }
                }
            }
        }
    }
}
