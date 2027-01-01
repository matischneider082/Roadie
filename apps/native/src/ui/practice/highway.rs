//! The notes on their way to the play line: on the strings and frets they lie on, or at their height as on the keys.

use super::run::{Fate, Run};
use crate::{
    theme::{self, size},
    ui::{
        frame::{note_name, note_names},
        widgets::{line, paint},
    },
};
use eframe::egui::{pos2, vec2, Align2, CornerRadius, Rect, Shape, Stroke, StrokeKind, Ui};
use rh_practice::{Chart, Cue};

/// The strings as they are tuned, and how many frets can be reached.
#[derive(Clone, Copy)]
pub(super) struct Neck {
    pub open: [u8; 6],
    pub frets: u8,
}

/// One note of the run, or in Rhythm one beat, whose key is 0.
pub(super) struct Note {
    pub cue: usize,
    pub key: u8,
    pub time: f64,
    /// The string and the fret, when it lies on one.
    pub place: Option<(u8, u8)>,
    label: String,
    /// Seconds to the next one beside it.
    room: f64,
}

/// Where the notes of a run lie. It stays the same until something else is played on.
pub(super) struct Lanes {
    pub notes: Vec<Note>,
    neck: Option<Neck>,
    /// The lowest and the highest key that are drawn, an octave apart at least, so that there is a C to go by.
    range: [u8; 2],
    is_rhythm: bool,
}

/// Where on the neck one looks for a note: first where a hand usually is, then from the nut up.
const HANDS: [u8; 5] = [5, 0, 2, 9, 12];
/// So long the ring around a note shows that it was hit.
const FLASH: f64 = 0.25;

impl Lanes {
    /// Lower than this, and the names of strings and the numbers of frets run into each other.
    const LOWEST: f32 = 24.0;
    /// Of the way, what lies behind the play line.
    const BEHIND: f32 = 0.21;

    pub fn new(chart: &Chart, neck: Option<Neck>) -> Self {
        let is_rhythm = chart.level == 0;
        let neck = neck.filter(|_| !is_rhythm);
        let mut notes = Vec::new();
        // The last ones of each row, which are several where a chord stands on the keys.
        let mut rows: [Vec<usize>; 7] = Default::default();
        for (index, cue) in chart.cues.iter().enumerate() {
            let keys = if is_rhythm { &[0][..] } else { &cue.keys };
            let places = neck.map(|neck| on_strings(keys, neck)).unwrap_or_default();
            for (i, &key) in keys.iter().enumerate() {
                let place = places.get(i).copied().flatten();
                let row = &mut rows[place.map_or(0, |(string, _)| usize::from(string))];
                let room = match row.first() {
                    None => f64::INFINITY,
                    Some(&beside) => {
                        let beside: &Note = &notes[beside];
                        if beside.time == cue.time {
                            beside.room
                        } else {
                            cue.time - beside.time
                        }
                    }
                };
                if row.first().is_some_and(|&last| notes[last].time < cue.time) {
                    for last in row.drain(..) {
                        notes[last].room = notes[last].room.min(room);
                    }
                }
                row.push(notes.len());
                notes.push(Note {
                    cue: index,
                    key,
                    time: cue.time,
                    place,
                    label: match place {
                        _ if is_rhythm => String::new(),
                        Some((_, fret)) => fret.to_string(),
                        None => note_name(key),
                    },
                    room,
                });
            }
        }
        let range = pitch_range(&chart.cues);
        Self {
            notes,
            neck,
            range,
            is_rhythm,
        }
    }

    fn field(rect: Rect) -> Rect {
        Rect::from_min_max(
            pos2(rect.left() + 50.0, rect.top() + 22.0),
            pos2(rect.right(), rect.bottom() - 9.0),
        )
    }

    /// Where a note is due.
    pub fn play_line(rect: Rect) -> f32 {
        let field = Self::field(rect);
        field.left() + field.width() * Self::BEHIND
    }

    /// The strings that have a row of their own here: all of them, or those that are played where six are too many.
    fn strings(&self, high: f32) -> Vec<u8> {
        (1..=6)
            .filter(|string| {
                let plays = |note: &Note| note.place.is_some_and(|(on, _)| on == *string);
                high / 6.0 >= Self::LOWEST || self.notes.iter().any(plays)
            })
            .collect()
    }

    pub fn draw(&self, ui: &Ui, rect: Rect, run: &Run, time: f64) {
        let painter = ui.painter();
        let field = Self::field(rect);
        let play_line = Self::play_line(rect);
        let beat = run.beat().max(0.08);
        let wide = (field.width() / 16.0).max(60.0);
        let scale = wide / beat as f32;
        let now = if theme::motion() {
            time
        } else {
            (time / beat).floor() * beat
        };
        let x = |at: f64| play_line + (at - now) as f32 * scale;
        let from = now - f64::from((play_line - field.left()) / scale);
        let to = now + f64::from((field.right() - play_line) / scale);

        let strings = if self.neck.is_some() {
            self.strings(field.height())
        } else {
            Vec::new()
        };
        let semitone = field.height() / (f32::from(self.range[1] - self.range[0]) + 2.0);
        // On the keys a third of it: two notes of a chord still stand clear of each other.
        let lane = if self.neck.is_some() {
            field.height() / strings.len().max(1) as f32
        } else if self.is_rhythm {
            field.height()
        } else {
            semitone * 3.0
        };
        let height = |key: u8| {
            let above = f32::from(self.range[1]) + 1.0 - f32::from(key);
            field.top() + above * semitone
        };
        let row = |string: u8| {
            strings
                .iter()
                .position(|one| *one == string)
                .map(|i| field.top() + (i as f32 + 0.5) * lane)
        };
        let y = |note: &Note| match note.place.and_then(|(string, _)| row(string)) {
            Some(y) => y,
            None if self.is_rhythm => field.center().y,
            None if self.neck.is_some() => field.top() + 9.0,
            None => height(note.key),
        };

        let mut lines = paint::Lines::new(painter);
        let count_in = run.judge.chart.count_in;
        let mut i = ((from - count_in) / beat).ceil() as i64;
        while count_in + i as f64 * beat <= to {
            let is_bar = i % i64::from(run.beats()) == 0;
            let ink = if is_bar { theme::ENGRAVED } else { theme::HAIR };
            lines.down(x(count_in + i as f64 * beat), field.y_range(), 1.0, ink);
            i += 1;
        }
        let name_size = (lane * 0.8).clamp(size::SMALL, 21.0);
        let mut names = Vec::new();
        if self.is_rhythm {
            lines.across(field.x_range(), field.center().y, 1.0, theme::ENGRAVED);
        } else if let Some(neck) = &self.neck {
            for string in &strings {
                let (Some(y), ink) = (row(*string), theme::string_color(*string)) else {
                    continue;
                };
                lines.across(field.x_range(), y, 1.5, ink);
                names.push((
                    y,
                    note_names(neck.open[usize::from(*string) - 1]).into(),
                    ink,
                ));
            }
        } else {
            for key in (self.range[0].div_ceil(12) * 12..=self.range[1]).step_by(12) {
                lines.across(field.x_range(), height(key), 1.0, theme::ENGRAVED);
                names.push((height(key), note_name(key), theme::QUIET));
            }
        }
        lines.down(
            play_line,
            field.top() - 3.0..=field.bottom() + 3.0,
            2.5,
            theme::IVORY,
        );
        lines.paint(painter);
        for (y, name, ink) in names {
            let at = pos2(rect.left(), y);
            let font = theme::label(name_size);
            line(painter, at, Align2::LEFT_CENTER, &name, &font, ink, 44.0);
        }
        let tip = pos2(play_line, field.top() - 7.0);
        painter.add(Shape::convex_polygon(
            vec![tip + vec2(-8.0, -10.0), tip + vec2(8.0, -10.0), tip],
            theme::IVORY,
            Stroke::NONE,
        ));

        let painter = painter.with_clip_rect(rect.with_min_x(field.left()));
        let longest = (wide * 0.9).min(59.0);
        let margin = f64::from(longest / scale);
        let first = self.notes.partition_point(|note| note.time < from - margin);
        let is_counting = time < run.sets_in();
        for note in &self.notes[first..] {
            if note.time > to + margin {
                break;
            }
            // While it counts in, only what is still to come, which leaves the room for the number.
            if is_counting && note.time < run.sets_in() - 1e-6 {
                continue;
            }
            let ink = match note.place {
                _ if self.is_rhythm => theme::IVORY,
                None => theme::CHOICE,
                Some((string, _)) => theme::string_color(string),
            };
            let high = (lane * 0.75).clamp(18.0, 31.0);
            let long = (note.room.min(9.0) as f32 * scale - 3.0).clamp(18.0, longest);
            let pill = Rect::from_center_size(pos2(x(note.time), y(note)), vec2(long, high));
            let fate = run.fate(note.cue, note.key);
            let round = high / 2.0;
            // What was hit keeps its colour, and what was missed is an empty shell.
            let ink_on_it = if fate == Fate::Missed {
                let ground = paint::ground_at(&painter, pill.center().y);
                theme::moving_rect(&painter, pill, round, ink);
                theme::moving_rect(&painter, pill.shrink(1.5), round - 1.5, ground);
                ink
            } else {
                theme::moving_rect(&painter, pill, round, ink);
                theme::LOW
            };
            if let Fate::Struck(at) = fate {
                if (0.0..FLASH).contains(&run.since(at)) {
                    painter.rect_stroke(
                        pill.expand(4.0),
                        CornerRadius::same((round + 4.0) as u8),
                        Stroke::new(2.5, theme::IVORY),
                        StrokeKind::Middle,
                    );
                }
            }
            if self.is_rhythm {
                painter.circle_filled(pill.center(), 3.0, ink_on_it);
                continue;
            }
            let letters = note.label.chars().count() as f32;
            let most = (high * 0.83).clamp(size::SMALL, 24.0);
            let font = theme::label(((long - 8.0) / (0.54 * letters)).clamp(size::SMALL, most));
            let (at, middle) = (pill.center(), Align2::CENTER_CENTER);
            line(&painter, at, middle, &note.label, &font, ink_on_it, 200.0);
        }
    }
}

/// A string sounds one note at a time, so those of a chord share none where that is possible.
pub(super) fn on_strings(keys: &[u8], neck: Neck) -> Vec<Option<(u8, u8)>> {
    let mut taken = Vec::new();
    keys.iter()
        .map(|&key| {
            let known: Vec<(u8, u8)> = HANDS
                .into_iter()
                .filter_map(|near| rh_guitar::place_on_neck(key, &neck.open, near))
                .filter(|(_, fret)| *fret <= neck.frets)
                .collect();
            let is_free = |(string, _): &&(u8, u8)| !taken.contains(string);
            let place = known.iter().find(is_free).or(known.first()).copied()?;
            taken.push(place.0);
            Some(place)
        })
        .collect()
}

fn pitch_range(cues: &[Cue]) -> [u8; 2] {
    let keys = || cues.iter().flat_map(|cue| cue.keys.iter().copied());
    let (Some(low), Some(high)) = (keys().min(), keys().max()) else {
        return [48, 60];
    };
    let missing = 12_u8.saturating_sub(high - low);
    let low = low.saturating_sub(missing / 2);
    [low, high.max(low + 12).min(127)]
}
