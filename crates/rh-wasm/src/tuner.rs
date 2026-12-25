//! The guitar tuner, in two halves.
//!
//! * A **finder** ([`rh_finder_new`]) runs in an AudioWorklet and turns the microphone's sound into
//!   pitches. Apart from the audio engine: it has an instance of its own, only while it listens.
//! * A **tuner** ([`rh_tuner_new`]) runs on the page, takes in those pitches or what the guitar says
//!   about its strings, and works out what to draw.
//!
//! Both answer with a flat block of `f64`s at an address that never changes, so nothing is
//! converted or allocated 60 times a second. `apps/web/src/core/ear.ts` reads the same layouts, and
//! a test keeps them in step. Times are seconds on the page's own clock.
//!
//! What the finder heard, 50 times a second:
//!
//! | index | value                                                        |
//! |-------|--------------------------------------------------------------|
//! | 0     | level 0..=1                                                  |
//! | 1     | pluck: goes up with every pluck                              |
//! | 2     | pitch in hertz, 0 when there is none                         |
//! | 3     | clarity 0..=1                                                |
//!
//! What to draw:
//!
//! | index  | value                                                                      |
//! |--------|----------------------------------------------------------------------------|
//! | 0      | source: 0 guitar, 1 microphone                                             |
//! | 1      | state: 0 waiting, 1 off, 2 close, 3 in tune                                |
//! | 2      | string 1..=6, or 0                                                         |
//! | 3..6   | note: letter as its character code, accidental (0, 1 sharp, 2 flat), octave |
//! | 6, 7   | hertz: measured, target                                                    |
//! | 8      | cents                                                                      |
//! | 9      | strobe 0..1                                                                |
//! | 10     | turn: 0 nothing, 1 tighten, 2 loosen                                       |
//! | 11     | hold 0..=1                                                                 |
//! | 12     | level 0..=1                                                                |
//! | 13     | age in seconds                                                             |
//! | 14, 15 | hint and its number, 0 when there is none; see [`rh_tuner_hint`]            |
//! | 16     | all in tune: 0 or 1                                                        |
//! | 17..59 | 6 strings: letter, accidental, octave, known, live, in tune, cents         |

use crate::engine::read_status;
use crate::io::{json_input, reply, text, with_input, BAD_HANDLE};
use crate::Slab;
use rh_tuner::*;
use serde::Serialize;
use std::cell::RefCell;

/// Longest block one [`rh_finder_feed`] call takes.
const MAX_FRAMES: usize = 1024;
const HEARD_LEN: usize = 4;
const STRINGS_AT: usize = 17;
const STRING_LEN: usize = 7;
/// How many `f64`s [`rh_tuner_reading`] points to.
pub const READING_LEN: usize = STRINGS_AT + 6 * STRING_LEN;

struct FinderHost {
    finder: PitchFinder,
    input: Box<[f32]>,
    heard: Box<[f64; HEARD_LEN]>,
}

struct TunerHost {
    tuner: Tuner,
    hint: Hint,
    reading: Box<[f64; READING_LEN]>,
}

thread_local! {
    static FINDERS: RefCell<Slab<FinderHost>> = const { RefCell::new(Slab::new()) };
    static TUNERS: RefCell<Slab<TunerHost>> = const { RefCell::new(Slab::new()) };
}

fn with_finder<R>(handle: u32, f: impl FnOnce(&mut FinderHost) -> R) -> Option<R> {
    FINDERS.with_borrow_mut(|finders| finders.get(handle).map(f))
}

fn with_tuner<R>(handle: u32, f: impl FnOnce(&mut TunerHost) -> R) -> Option<R> {
    TUNERS.with_borrow_mut(|tuners| tuners.get(handle).map(f))
}

// ---------------------------------------------------------------- in the worklet

/// Returns a handle.
#[no_mangle]
pub extern "C" fn rh_finder_new(sample_rate: f32) -> u32 {
    let host = FinderHost {
        finder: PitchFinder::new(sample_rate),
        input: vec![0.0; MAX_FRAMES].into(),
        heard: Box::new([0.0; HEARD_LEN]),
    };
    FINDERS.with_borrow_mut(|finders| finders.insert(host))
}
#[no_mangle]
pub extern "C" fn rh_finder_free(handle: u32) {
    FINDERS.with_borrow_mut(|finders| finders.remove(handle));
}

/// Only look for pitches between these, in hertz; see [`rh_tuner_lowest`].
#[no_mangle]
pub extern "C" fn rh_finder_range(handle: u32, lowest: f32, highest: f32) {
    with_finder(handle, |host| host.finder.set_range(lowest, highest));
}

/// Where to write up to 1024 mono samples; the address never changes for the life of the finder.
#[no_mangle]
pub extern "C" fn rh_finder_input(handle: u32) -> *mut f32 {
    with_finder(handle, |host| host.input.as_mut_ptr()).unwrap_or(std::ptr::null_mut())
}

/// Listen to the first `frames` samples written there. Returns 1 when there is news in
/// [`rh_finder_heard`], which happens 50 times a second.
#[no_mangle]
pub extern "C" fn rh_finder_feed(handle: u32, frames: usize) -> u32 {
    with_finder(handle, |host| {
        let FinderHost {
            finder,
            input,
            heard,
        } = host;
        let mut news = 0;
        finder.feed(&input[..frames.min(MAX_FRAMES)], |now| {
            **heard = [
                f64::from(now.level),
                f64::from(now.pluck),
                f64::from(now.hz),
                f64::from(now.clarity),
            ];
            news = 1;
        });
        news
    })
    .unwrap_or(0)
}
#[no_mangle]
pub extern "C" fn rh_finder_heard(handle: u32) -> *const f64 {
    with_finder(handle, |host| host.heard.as_ptr()).unwrap_or(std::ptr::null())
}

// ---------------------------------------------------------------- on the page

/// Returns a handle.
#[no_mangle]
pub extern "C" fn rh_tuner_new() -> u32 {
    let host = TunerHost {
        tuner: Tuner::default(),
        hint: Hint::None,
        reading: Box::new([0.0; READING_LEN]),
    };
    TUNERS.with_borrow_mut(|tuners| tuners.insert(host))
}
#[no_mangle]
pub extern "C" fn rh_tuner_free(handle: u32) {
    TUNERS.with_borrow_mut(|tuners| tuners.remove(handle));
}

/// Input: JSON `TunerConfig`. Missing fields take their defaults. What is known about the strings
/// is kept.
#[no_mangle]
pub extern "C" fn rh_tuner_configure(handle: u32, len: usize) -> i32 {
    reply(|_| {
        let config: TunerConfig = json_input(len)?;
        with_tuner(handle, |host| host.tuner.configure(config)).ok_or(BAD_HANDLE)?;
        Ok(())
    })
}

/// Forget what is known about the strings.
#[no_mangle]
pub extern "C" fn rh_tuner_forget(handle: u32) {
    with_tuner(handle, |host| host.tuner.forget());
}

/// Input: a status block, as written by `rh_engine_status`.
#[no_mangle]
pub extern "C" fn rh_tuner_hear_guitar(handle: u32, len: usize, now: f64) -> i32 {
    reply(|_| {
        let status = with_input(len, read_status).ok_or("not a status block")?;
        with_tuner(handle, |host| host.tuner.hear_guitar(&status, now)).ok_or(BAD_HANDLE)?;
        Ok(())
    })
}

/// The four numbers of [`rh_finder_heard`].
#[no_mangle]
pub extern "C" fn rh_tuner_hear_sound(
    handle: u32,
    level: f32,
    pluck: u32,
    hz: f32,
    clarity: f32,
    now: f64,
) {
    let heard = Heard {
        level,
        pluck,
        hz,
        clarity,
    };
    with_tuner(handle, |host| host.tuner.hear_sound(&heard, now));
}

/// Work out what to draw at this moment and return the address of the block. Call it once per
/// frame; the address never changes for the life of the tuner.
#[no_mangle]
pub extern "C" fn rh_tuner_reading(handle: u32, now: f64) -> *const f64 {
    with_tuner(handle, |host| {
        let reading = host.tuner.reading(now);
        host.hint = reading.hint;
        encode(&reading, &mut host.reading);
        host.reading.as_ptr()
    })
    .unwrap_or(std::ptr::null())
}
#[no_mangle]
pub extern "C" fn rh_tuner_reading_len() -> usize {
    READING_LEN
}

/// The lowest and highest pitch worth listening for with the present targets, in hertz.
#[no_mangle]
pub extern "C" fn rh_tuner_lowest(handle: u32) -> f32 {
    with_tuner(handle, |host| host.tuner.range().0).unwrap_or(LOWEST_HZ)
}
#[no_mangle]
pub extern "C" fn rh_tuner_highest(handle: u32) -> f32 {
    with_tuner(handle, |host| host.tuner.range().1).unwrap_or(HIGHEST_HZ)
}

/// Output: JSON with everything about tuning that does not change, so that both apps say the same.
#[no_mangle]
pub extern "C" fn rh_tuner_facts() -> i32 {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Facts {
        /// By turn number.
        turns: [&'static str; 3],
        /// Lowest and highest reference pitch on offer.
        reference: [f32; 2],
        sweetened: [f32; 6],
    }
    let facts = Facts {
        turns: Turn::ALL.map(Turn::word),
        reference: [*REFERENCE_RANGE.start(), *REFERENCE_RANGE.end()],
        sweetened: SWEETENED,
    };
    reply(|out| serde_json::to_writer(out, &facts).map_err(text))
}

/// Output: a sentence for the player about the hint of the last reading, or nothing. Only needed when
/// the hint's two numbers have changed.
#[no_mangle]
pub extern "C" fn rh_tuner_hint(handle: u32) -> i32 {
    reply(|out| {
        let hint = with_tuner(handle, |host| host.hint).ok_or(BAD_HANDLE)?;
        out.extend_from_slice(hint.text().as_bytes());
        Ok(())
    })
}

/// Two numbers that differ whenever the text does.
fn hint_numbers(hint: Hint) -> (f64, f64) {
    match hint {
        Hint::None => (0.0, 0.0),
        Hint::Fretted(fret) => (1.0, f64::from(fret)),
        Hint::OtherString(string) => (2.0, f64::from(string)),
        Hint::UseSwitchTwo => (3.0, 0.0),
        Hint::NoPitch => (4.0, 0.0),
        Hint::Unheard => (5.0, 0.0),
        Hint::AllShifted(by) => (6.0, f64::from(by)),
    }
}

fn encode(reading: &Reading, block: &mut [f64; READING_LEN]) {
    let (hint, number) = hint_numbers(reading.hint);
    let [letter, accidental, octave] = name(reading.note);
    let fixed: [f64; STRINGS_AT] = [
        reading.source as u8 as f64,
        reading.state as u8 as f64,
        f64::from(reading.string),
        letter,
        accidental,
        octave,
        f64::from(reading.hz),
        f64::from(reading.target_hz),
        f64::from(reading.cents),
        f64::from(reading.strobe),
        reading.turn as u8 as f64,
        f64::from(reading.hold),
        f64::from(reading.level),
        f64::from(reading.age),
        hint,
        number,
        reading.all_in_tune as u8 as f64,
    ];
    block[..STRINGS_AT].copy_from_slice(&fixed);
    let (strings, _) = block[STRINGS_AT..].as_chunks_mut::<STRING_LEN>();
    for (slot, string) in strings.iter_mut().zip(&reading.strings) {
        let [letter, accidental, octave] = name(string.note);
        *slot = [
            letter,
            accidental,
            octave,
            string.known as u8 as f64,
            string.live as u8 as f64,
            string.in_tune as u8 as f64,
            f64::from(string.cents),
        ];
    }
}

fn name(note: NoteName) -> [f64; 3] {
    [
        f64::from(u32::from(note.letter)),
        note.accidental as u8 as f64,
        f64::from(note.octave),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_mean_what_the_table_says() {
        assert_eq!(Source::Microphone as u8, 1);
        let states = [State::Waiting, State::Off, State::Close, State::InTune];
        assert_eq!(states.map(|s| s as u8), [0, 1, 2, 3]);
        assert_eq!(Turn::ALL.map(|t| t as u8), [0, 1, 2]);
        assert_eq!(Accidental::Sharp as u8, 1);
        assert_eq!(Accidental::Flat as u8, 2);
    }

    #[test]
    fn a_tone_travels_from_the_finder_to_the_screen() {
        const RATE: f32 = 48_000.0;
        let (finder, tuner) = (rh_finder_new(RATE), rh_tuner_new());
        rh_finder_range(finder, rh_tuner_lowest(tuner), rh_tuner_highest(tuner));
        let mut now = 0.0;
        for block in 0..375 {
            with_finder(finder, |host| {
                for (i, x) in host.input[..128].iter_mut().enumerate() {
                    let t = (block * 128 + i) as f32 / RATE;
                    *x = 0.1 * (std::f32::consts::TAU * (110.0 * t).fract()).sin();
                }
            });
            now += 128.0 / f64::from(RATE);
            if rh_finder_feed(finder, 128) == 1 {
                let [level, pluck, hz, clarity] = with_finder(finder, |h| *h.heard).unwrap();
                rh_tuner_hear_sound(
                    tuner,
                    level as f32,
                    pluck as u32,
                    hz as f32,
                    clarity as f32,
                    now,
                );
            }
            rh_tuner_reading(tuner, now);
        }
        let block = with_tuner(tuner, |host| *host.reading).unwrap();
        assert_eq!(&block[..6], &[1.0, 3.0, 5.0, 65.0, 0.0, 2.0]);
        assert!((block[6] - 110.0).abs() < 0.02 && block[8].abs() < 0.3);
        // String 5: A2, known, live and in tune.
        let a = STRINGS_AT + 4 * STRING_LEN;
        assert_eq!(&block[a..a + 6], &[65.0, 0.0, 2.0, 1.0, 1.0, 1.0]);
        rh_finder_free(finder);
        rh_tuner_free(tuner);
        assert!(rh_tuner_reading(tuner, 0.0).is_null());
    }
}
