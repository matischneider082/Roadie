//! A guitar tuner with two ears.
//!
//! * The Jamstik measures every string and sends its true pitch as note plus pitch bend, so it can be
//!   tuned silently ([`Tuner::hear_guitar`]).
//! * Any other guitar can be tuned through a microphone or audio input ([`PitchFinder`] and
//!   [`Tuner::hear_sound`]).
//!
//! Measured on made-up strings whose pitch is known (`cargo test -p rh-tuner -- --nocapture` prints
//! the tables), the finder is within 0.3 cents on steady tones and within 1 cent on dying ones, for
//! every string from the low B of a bass to the high E, in a noisy room, with a missing fundamental,
//! and with the other strings left ringing. The first reading comes 20 to 120 ms after the pluck,
//! later for low strings and for one of many that ring.
//!
//! Either way [`Tuner::reading`] says what to draw. Give it the time of every frame:
//!
//! ```
//! # use rh_tuner::*;
//! let mut finder = PitchFinder::new(48_000.0);
//! let mut tuner = Tuner::new(TunerConfig::default());
//! let sound: Vec<f32> = (0..48_000).map(|i| (i as f32 * 110.4 / 48_000.0 * 6.2832).sin()).collect();
//! let mut now = 0.0;
//! for block in sound.chunks(480) {
//!     now += 0.01;
//!     finder.feed(block, |heard| tuner.hear_sound(&heard, now));
//! }
//! let reading = tuner.reading(now);
//! assert_eq!((reading.string, reading.turn), (5, Turn::Loosen));
//! ```

mod config;
mod finder;
mod needle;
mod notes;
mod reading;
mod track;
mod tuner;

pub use config::{Choice, TunerConfig, REFERENCE_RANGE, SWEETENED};
pub use finder::{Heard, PitchFinder, HIGHEST_HZ, LOWEST_HZ};
pub use notes::{hz_of, pitch_of, Accidental, NoteName};
pub use reading::{Hint, Reading, Source, State, StringState, Turn};
pub use tuner::Tuner;
