//! A fretboard to play on, and to watch what the guitar plays.
//!
//! Laid out like tablature: the high e on top, the low E at the bottom, the nut on the left. A finger
//! plays where it lands. Along the string it slides, a little across it bends, and far across it
//! strums: every string it passes sounds at the fret under the finger. Lifting ends the notes.

use crate::{
    studio::Studio,
    theme::{self, Measures},
    ui::{
        frame::{armed_peak, note_names},
        touch::{Finger, Fingers},
        widgets::{Fretboard as Board, Sounding, Swings},
    },
};
use eframe::egui::{lerp, Pos2, Rect, Ui};
use rh_model::STRINGS;
use std::sync::atomic::{AtomicU32, Ordering};

const TAP: u8 = 92;
/// A note that sounds again because the finger above it was lifted.
const PULL_OFF: u8 = 70;
/// Semitones at the end of a bend, just before it becomes a strum.
const FULL_BEND: f32 = 1.0;
/// Faster than this, in pixels per second, a finger strums and does not bend.
const STRUM_SPEED: f32 = 420.0;

/// Six strings in `surface`, whose letters stand on the text edge of the window.
fn board(surface: Rect, look: &Measures) -> Board {
    let nut = if look.wide { 100.0 } else { 84.0 };
    Board::new(surface, surface.left() + nut)
}

#[cfg(test)]
pub fn spot(surface: Rect, look: &Measures, fret: u8, string: u8) -> Pos2 {
    let board = board(surface, look);
    // An open string is played beside the board.
    let x = if fret == 0 {
        board.nut - 20.0
    } else {
        board.spot(fret)
    };
    eframe::egui::pos2(x, board.string_y(string))
}

/// A note one finger is holding.
#[derive(Clone, Copy, Debug)]
struct Voice {
    id: u32,
    string: u8,
    fret: u8,
    /// False while another finger plays the same string.
    sounds: bool,
}

#[derive(Clone, Debug)]
struct Hand {
    finger: u32,
    from: Pos2,
    pos: Pos2,
    at: f64,
    voices: Vec<Voice>,
    /// Slide and bend of the first note.
    semis: f32,
    strumming: bool,
    /// How far the finger got from the string it played last.
    beyond: f32,
}

#[derive(Default)]
pub struct Neck {
    fingers: Fingers,
    hands: Vec<Hand>,
    swings: Swings,
    touched: bool,
}

/// Notes of one finger need several ids. These are far from the ones that `touch` hands out, and below
/// those of previews, which are heard but neither captured nor recorded.
fn next_voice() -> u32 {
    const FIRST: u32 = rh_session::PREVIEW_TOUCH / 2;
    static NEXT: AtomicU32 = AtomicU32::new(0);
    FIRST + NEXT.fetch_add(1, Ordering::Relaxed) % FIRST
}

impl Neck {
    #[cfg(test)]
    pub fn swings(&self) -> &Swings {
        &self.swings
    }

    /// `rect` is six strings high, from one edge of the view to the other. The numbers of the frets stand below it.
    pub fn show(&mut self, ui: &Ui, rect: Rect, studio: &mut Studio) {
        let look = theme::measures(ui.ctx());
        let board = board(rect, look);
        let now = ui.input(|i| i.time);
        for finger in self.fingers.track(ui, board.rect) {
            match finger {
                Finger::Down { id, pos } => self.land(&board, studio, id, pos, now),
                Finger::Move { id, pos } => self.slide(&board, studio, id, pos, now),
                Finger::Up { id, .. } => self.lift(studio, id),
            }
        }
        if ui.is_rect_visible(rect) {
            self.paint(ui, &board, look, studio);
        }
    }

    /// Whether a finger has played on it since the app was started.
    pub fn was_touched(&self) -> bool {
        self.touched
    }

    pub fn release(&mut self, studio: &mut Studio) {
        self.fingers.release_all();
        for hand in std::mem::take(&mut self.hands) {
            hand.voices.iter().for_each(|v| studio.touch_off(v.id));
        }
    }

    // ------------------------------------------------------------ playing

    fn land(&mut self, board: &Board, studio: &mut Studio, finger: u32, pos: Pos2, now: f64) {
        let string = board.string_at(pos.y);
        let voice = self.sound(studio, string, board.fret_at(pos.x), TAP);
        self.touched = true;
        self.hands.push(Hand {
            finger,
            from: pos,
            pos,
            at: now,
            voices: vec![voice],
            semis: 0.0,
            strumming: false,
            beyond: 0.0,
        });
    }

    /// Play a string. It can only sound one note, so whatever else held it falls silent.
    fn sound(&mut self, studio: &mut Studio, string: u8, fret: u8, vel: u8) -> Voice {
        for voice in self.hands.iter_mut().flat_map(|h| &mut h.voices) {
            if voice.string == string && voice.sounds {
                studio.touch_off(voice.id);
                voice.sounds = false;
            }
        }
        let id = next_voice();
        studio.touch_on(
            id,
            open_key(studio, string).saturating_add(fret),
            vel,
            string,
        );
        Voice {
            id,
            string,
            fret,
            sounds: true,
        }
    }

    fn slide(&mut self, board: &Board, studio: &mut Studio, finger: u32, pos: Pos2, now: f64) {
        let Some(i) = self.hands.iter().position(|h| h.finger == finger) else {
            return;
        };
        let last = self.hands[i].pos;
        let seconds = (now - self.hands[i].at).max(1.0 / 240.0) as f32;
        let speed = (pos.y - last.y).abs() / seconds;
        for (string, x) in self.crossed(board, i, pos) {
            let vel = lerp(72.0..=118.0, (speed / 2400.0).clamp(0.0, 1.0)) as u8;
            if !self.hands[i].strumming {
                self.hands[i].strumming = true;
                // Let the first note ring without the bend it picked up on the way.
                self.bend(studio, i, self.hands[i].semis.round());
            }
            let voice = self.sound(studio, string, board.fret_at(x), vel);
            let hand = &mut self.hands[i];
            hand.voices.retain(|v| v.sounds && v.string != string);
            hand.voices.push(voice);
            hand.beyond = 0.0;
        }
        let hand = &mut self.hands[i];
        (hand.pos, hand.at) = (pos, now);
        if let Some(voice) = hand.voices.last() {
            let away = (pos.y - board.string_y(voice.string)).abs();
            hand.beyond = hand.beyond.max(away);
        }
        if hand.strumming {
            return;
        }
        let Some(first) = hand.voices.first().copied() else {
            return;
        };
        let fret = board.fret_at(pos.x);
        // A fretted note slides down to the first fret; letting go of the string is not a slide.
        let fret = if first.fret == 0 { fret } else { fret.max(1) };
        let steps = fret as f32 - first.fret as f32;
        let across = ((pos.y - hand.from.y).abs() / board.row() - 0.16) / 0.7;
        let bend = across.clamp(0.0, 1.0) * FULL_BEND;
        let bent = hand.semis - hand.semis.round();
        let bend = if speed > STRUM_SPEED {
            bent.max(0.0)
        } else {
            bend
        };
        self.bend(studio, i, steps + bend);
    }

    fn bend(&mut self, studio: &mut Studio, hand: usize, semis: f32) {
        let hand = &mut self.hands[hand];
        if (hand.semis - semis).abs() < 1e-3 {
            return;
        }
        hand.semis = semis;
        if let Some(first) = hand.voices.first().filter(|v| v.sounds) {
            studio.touch_bend(first.id, semis);
        }
    }

    /// The strings a finger passes on its way to `to`, with where along them, in order.
    fn crossed(&self, board: &Board, hand: usize, to: Pos2) -> Vec<(u8, f32)> {
        let hand = &self.hands[hand];
        let from = hand.pos;
        if (from.y - to.y).abs() < 1e-3 {
            return vec![];
        }
        // Landing at the edge of a string must not make a small bend into a strum.
        if !hand.strumming && (to.y - hand.from.y).abs() < board.row() * 0.6 {
            return vec![];
        }
        let start = if hand.strumming { from } else { hand.from };
        let latest = hand.voices.last().map(|v| v.string);
        let down = to.y > start.y;
        let passed = |s: &u8| {
            let y = board.string_y(*s);
            if down {
                start.y < y && y <= to.y
            } else {
                to.y <= y && y < start.y
            }
        };
        let again =
            |s: &u8| Some(*s) != latest || (hand.strumming && hand.beyond > board.row() * 0.4);
        let mut strings: Vec<u8> = (1..=STRINGS as u8).filter(passed).filter(again).collect();
        if !down {
            strings.reverse();
        }
        let along = |s: u8| {
            let share = (board.string_y(s) - start.y) / (to.y - start.y);
            (s, lerp(start.x..=to.x, share.clamp(0.0, 1.0)))
        };
        strings.into_iter().map(along).collect()
    }

    fn lift(&mut self, studio: &mut Studio, finger: u32) {
        let Some(i) = self.hands.iter().position(|h| h.finger == finger) else {
            return;
        };
        let hand = self.hands.remove(i);
        for voice in hand.voices.iter().filter(|v| v.sounds) {
            studio.touch_off(voice.id);
            self.pull_off(studio, voice.string);
        }
    }

    /// A lower finger that still rests on the string takes over.
    fn pull_off(&mut self, studio: &mut Studio, string: u8) {
        let resting = |v: &&mut Voice| v.string == string && !v.sounds;
        let hands = self.hands.iter_mut().rev().filter(|h| !h.strumming);
        let mut voices = hands.flat_map(|h| &mut h.voices);
        let Some(voice) = voices.find(resting) else {
            return;
        };
        voice.sounds = true;
        voice.id = next_voice();
        let key = open_key(studio, string).saturating_add(voice.fret);
        studio.touch_on(voice.id, key, PULL_OFF, string);
    }

    // ------------------------------------------------------------ drawing

    fn paint(&mut self, ui: &Ui, board: &Board, look: &Measures, studio: &Studio) {
        let tuning = studio.view().input.tuning;
        let status = studio.status();
        let sounding: [Option<Sounding>; STRINGS] = std::array::from_fn(|i| {
            let string = i as u8 + 1;
            let live = status.strings[i];
            // Under a finger, the finger knows better than the engine where the note is.
            let mine = self.hands.iter().find_map(|h| {
                let voice = h.voices.iter().find(|v| v.string == string && v.sounds)?;
                let own = h.voices.first().is_some_and(|f| f.id == voice.id);
                Some((voice.fret, if own { h.semis } else { 0.0 }))
            });
            let note = Sounding::of(&live);
            match mine {
                Some((fret, bend)) => Some(Sounding {
                    fret,
                    bend,
                    // The engine has not heard of it yet in the first frame.
                    loudness: if live.on { note.loudness } else { 0.5 },
                }),
                None => live.on.then_some(note),
            }
        });
        let lit = self.swings.follow(ui, &sounding, armed_peak(studio));
        let played: Vec<(u8, u8)> = (1u8..)
            .zip(&lit)
            .filter_map(|(string, lit)| Some((board.finger(string, (*lit)?.note).0, string)))
            .collect();
        let painter = ui.painter();
        board.paint_board(painter, &played);
        // In the middle of the line that `Layout` keeps for them.
        let below = if look.wide { 17.0 } else { 8.5 };
        board.paint_numbers(painter, board.rect.bottom() + below);
        let letters = tuning.map(note_names);
        board.paint_letters(painter, board.rect.left() + look.left + 2.0, letters);
        for string in (1..=STRINGS as u8).rev() {
            let lit = lit[string as usize - 1];
            let fret = lit.map_or(0, |lit| board.finger(string, lit.note).0);
            let key = tuning[string as usize - 1].saturating_add(fret);
            board.paint_lit(ui, string, lit, note_names(key));
        }
    }
}

fn open_key(studio: &Studio, string: u8) -> u8 {
    studio.view().input.tuning[string as usize - 1]
}
