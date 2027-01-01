//! A lesson on the piano keys, for everybody who plays Roadie with a keyboard.

use super::Topic;
use crate::{
    studio::Studio,
    theme,
    ui::{
        frame::note_name,
        widgets::{focus_ring, line},
    },
};
use eframe::egui::{
    accesskit::Role, pos2, Align2, PointerButton, Rect, Sense, Stroke, Ui, WidgetInfo,
};
use rh_guitar::harmony::{lesson, Kind, Lesson, Selection};

/// What one hand plays, as it sounds. Where strings have no shape for a chord, the crate builds it note by note from the
/// lowest one, as a hand on the keys does; six strings that are all tuned to a note outside of it never have one.
pub(super) fn grip(study: Selection, data: &Lesson) -> Vec<u8> {
    let outside = (48..60).find(|key| data.tones.iter().all(|tone| tone.pitch != key % 12));
    match outside.filter(|_| study.kind == Kind::Chord) {
        Some(key) => lesson(study, [key; 6], 0).preview,
        None => data.preview.clone(),
    }
}

/// The keys to press for it, moved by whole octaves to where the lowest and the highest key in sight are.
pub(super) fn in_sight(topic: &Topic, (first, last): (u8, u8)) -> Vec<u8> {
    let keys = topic.grip.iter();
    let keys = keys.map(|key| i16::from(*key) - i16::from(topic.transpose));
    let keys: Vec<i16> = keys.collect();
    let (Some(&low), Some(&high)) = (keys.iter().min(), keys.iter().max()) else {
        return vec![];
    };
    let fits = |by: &i16| low + by >= i16::from(first) && high + by <= i16::from(last);
    let octaves = (-10..=10).map(|octave: i16| octave * 12);
    let by = octaves.filter(fits).min_by_key(|by| by.abs()).unwrap_or(0);
    let moved = keys.into_iter().map(|key| (key + by).clamp(0, 127) as u8);
    moved.collect()
}

pub(super) struct Marks<'a> {
    pub topic: &'a Topic,
    /// Degrees instead of the names of notes.
    pub degrees: bool,
    /// The keys for one hand.
    pub bright: Vec<u8>,
    /// How much higher than the keys an example sounds.
    pub shift: i8,
}

impl Marks<'_> {
    /// Mark every key that belongs to the lesson. Returns the one that somebody without a pointer wants to hear, as it
    /// sounds.
    pub fn show(&self, ui: &Ui, keys: &[(u8, Rect)], studio: &Studio) -> Option<u8> {
        let mut play = None;
        let down = studio.status().keys;
        for &(key, rect) in keys {
            let sounds = i16::from(key) + i16::from(self.topic.transpose);
            let mut tones = self.topic.data.tones.iter();
            let tone = tones.find(|tone| i16::from(tone.pitch) == sounds.rem_euclid(12));
            let Some(tone) = tone.filter(|_| (0..128).contains(&sounds)) else {
                continue;
            };
            let id = ui.unique_id().with(("lesson key", key));
            let response = ui.interact(rect, id, Sense::click());
            let own = note_name(key);
            let letters = own.trim_end_matches(|c: char| c == '-' || c.is_ascii_digit());
            let name = if letters == tone.name {
                format!("Key {own}")
            } else {
                format!("Key {own}, {}", tone.name)
            };
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
            // A finger plays the key itself.
            if response.clicked() && !response.clicked_by(PointerButton::Primary) {
                play = Some(sounds as u8);
            }
            if response.has_focus() {
                focus_ring(ui, rect);
            }

            let black = matches!(key % 12, 1 | 3 | 6 | 8 | 10);
            // On a white key between the black ones and the name of the C.
            let (radius, up) = if black {
                ((rect.width() * 0.42).min(15.0), 9.0)
            } else {
                let room = (rect.height() - 36.0) / 2.0;
                (room.clamp(12.0, 15.0).min(rect.width() * 0.42), 33.0)
            };
            let at = pos2(rect.center().x, rect.bottom() - up - radius);
            let source = i16::from(key) + i16::from(self.shift);
            let lit =
                (0..128).contains(&source) && down[source as usize / 32] >> (source % 32) & 1 == 1;
            let (fill, ink) = match (lit, self.bright.contains(&key)) {
                (true, _) => (theme::LOW, theme::IVORY),
                (false, true) => (theme::IVORY, theme::LOW),
                (false, false) => (theme::mix(theme::GROUND, theme::IVORY, 0.35), theme::IVORY),
            };
            let painter = ui.painter();
            painter.circle_filled(at, radius, fill);
            if tone.degree == "1" {
                let ring = if lit { theme::LOW } else { theme::IVORY };
                painter.circle_stroke(at, radius + 3.0, Stroke::new(1.5, ring));
            }
            let label: &str = if self.degrees {
                tone.degree
            } else {
                &tone.name
            };
            let (center, font) = (Align2::CENTER_CENTER, theme::sounding(15.0));
            line(painter, at, center, label, &font, ink, radius * 2.0 + 6.0);
        }
        play
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_guitar::harmony::Selection;

    const STANDARD: [u8; 6] = [64, 59, 55, 50, 45, 40];

    #[test]
    fn one_hand_plays_a_chord_from_its_lowest_note() {
        for root in 0..12 {
            for index in 0..21 {
                for inversion in 0..3 {
                    let study = Selection {
                        root,
                        index,
                        inversion,
                        ..Selection::default()
                    };
                    let topic = Topic::new((study, STANDARD, 0));
                    let (keys, tones) = (&topic.grip, &topic.data.tones);
                    let what = format!("{}: {keys:?}", topic.data.title);
                    assert_eq!(keys.len(), tones.len(), "{what}");
                    let (low, high) = (keys.iter().min().unwrap(), keys.iter().max().unwrap());
                    assert!(high - low < 12, "{what}");
                    let bass = tones.get(inversion).unwrap_or(&tones[0]);
                    assert_eq!(low % 12, bass.pitch, "{what}");
                }
            }
        }
    }

    #[test]
    fn a_lesson_comes_to_the_keys_that_are_in_sight() {
        let topic = |transpose| Topic::new((Selection::default(), STANDARD, transpose));
        assert_eq!(in_sight(&topic(0), (48, 72)), [48, 52, 55]);
        assert_eq!(in_sight(&topic(0), (72, 96)), [72, 76, 79]);
        assert_eq!(in_sight(&topic(0), (24, 48)), [36, 40, 43]);
        // To be heard as a C, it is the key two half steps lower.
        assert_eq!(in_sight(&topic(2), (48, 72)), [58, 62, 65]);
    }
}
