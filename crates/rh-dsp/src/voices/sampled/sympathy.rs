//! One low octave of strings picks up matching partials from all the notes of a recorded instrument.

use crate::{
    bank::Body,
    body::{quirk, Halo, Tuned},
    samples::SampleSet,
};
use rh_model::Category;

/// Start at C2 so the partials of these twelve strings cover the higher octaves too.
const LOWEST: usize = 36;
/// Use a fixed quirk for stereo position so the same string always answers from the same place.
const SPREAD: u32 = 33;

/// How the sympathetic strings respond to the instrument and its dampers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strings {
    /// Seconds to lose 60 dB with every damper lifted by the pedal.
    open: f32,
    /// Seconds to lose 60 dB when only keys of this pitch class are held.
    held: f32,
    /// Harp strings stay open even when the player lets go.
    free: bool,
    /// Fraction of the resonant sound to blend into the recording.
    along: f32,
    /// Low-pass corner in hertz to soften the upper partials on each pass.
    dull_hz: f32,
    /// Limit the pan of each string to fit the width of the instrument.
    spread: f32,
}

/// A grand's long strings carry a wide, sustained response under the pedal.
const GRAND: Strings = Strings {
    open: 7.0,
    held: 1.2,
    free: false,
    along: 0.10,
    dull_hz: 9_000.0,
    spread: 0.6,
};

/// The smaller upright gives a shorter, narrower response.
const UPRIGHT: Strings = Strings {
    open: 4.5,
    held: 0.9,
    free: false,
    along: 0.08,
    dull_hz: 6_500.0,
    spread: 0.35,
};

/// Keep the harp's always-open strings soft enough to hear each pluck.
const HARP: Strings = Strings {
    open: 3.0,
    held: 3.0,
    free: true,
    along: 0.05,
    dull_hz: 5_000.0,
    spread: 0.5,
};

/// Reserve the extra strings for pianos with an undamped register and for harps.
pub fn of(set: &SampleSet) -> Option<Strings> {
    // Read the pack identifier only at construction so the audio thread needs no string matching.
    let id = &set.info.id;
    match set.info.category {
        Category::Keys if set.habits.undamped_from.is_some() => Some(if id.contains("upright") {
            UPRIGHT
        } else {
            GRAND
        }),
        Category::Guitar if id.contains("harp") => Some(HARP),
        _ => None,
    }
}

/// Shared strings hear the whole instrument, including releases after the last note ends.
pub struct Sympathy {
    /// Reuse the tuned delay lines so resonance follows the actual recorded partials.
    halo: Halo,
    /// Keep the instrument's decay and mix settings ready for pedal and note events.
    strings: Strings,
    /// Count keys by pitch class so lifting one octave leaves another held octave open.
    held: [u8; 12],
    /// The sustain pedal lifts all dampers together.
    pedal: bool,
    /// Keep processing after the last voice ends until the strings have settled.
    ringing: bool,
}

impl Sympathy {
    /// Prepare all twelve strings off the audio thread and set their resting dampers.
    pub fn new(strings: Strings, sample_rate: f32) -> Self {
        // Spread the strings across the instrument without changing their tuning.
        let tuned = (0..12).map(|i| Tuned {
            key: (LOWEST + i) as f32,
            pan: strings.spread * quirk(i as f32, SPREAD),
        });
        // Close the inputs before the first frame so a damped piano adds no echo.
        let mut it = Self {
            halo: Halo::new(sample_rate, strings.dull_hz, tuned).quiet_when_damped(),
            strings,
            held: [0; 12],
            pedal: false,
            ringing: false,
        };
        it.move_dampers();
        it
    }

    /// Let each string follow the pedal or the fingers that still hold its pitch class.
    fn move_dampers(&mut self) {
        // A harp has no dampers, so it always uses the open decay.
        let s = self.strings;
        for (i, held) in self.held.iter().enumerate() {
            // A closed damper stops the string taking in new sound.
            let secs = if s.free || self.pedal {
                s.open
            } else if *held > 0 {
                s.held
            } else {
                0.0
            };
            self.halo.let_ring(i, secs);
        }
    }

    /// Fold any transposed key into the low octave, including pitches below MIDI zero.
    fn name(key: f32) -> usize {
        (key.round() as i32).rem_euclid(12) as usize
    }
}

impl Body for Sympathy {
    /// Hold the matching string open while any octave of the key is down.
    fn strike(&mut self, key: f32, _vel: f32, _seed: u32) {
        // Saturate the count so repeated strikes can never wrap it back to zero.
        let held = &mut self.held[Self::name(key)];
        *held = held.saturating_add(1);
        self.move_dampers();
    }

    /// Damp the matching string only after its last key has been lifted.
    fn lift(&mut self, key: f32) {
        // A pedal release may already have cleared this count.
        let held = &mut self.held[Self::name(key)];
        *held = held.saturating_sub(1);
        self.move_dampers();
    }

    /// Forget deferred lifts on pedal-up because the bank suppresses them while pedalled.
    fn pedal(&mut self, down: bool) {
        self.pedal = down;
        if !down {
            self.held = [0; 12];
        }
        self.move_dampers();
    }

    /// Return to the resting dampers when playback stops so no keys stay latched.
    fn release_all(&mut self) {
        (self.pedal, self.held) = (false, [0; 12]);
        self.move_dampers();
    }

    /// Drive the strings from the centre of the recording and mix their stereo response back in.
    fn process(&mut self, _tone: f32, _sustain: f32, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r) {
            // Read both dry channels before adding the response so it cannot feed itself.
            let [left, right] = self.halo.tick(0.5 * (*a + *b));
            *a += self.strings.along * left;
            *b += self.strings.along * right;
        }
        self.ringing = self.halo.rest();
    }

    /// Spare the bank further work once the last partial has faded.
    fn silent(&self) -> bool {
        !self.ringing
    }

    /// Drop all stored vibrations so a killed sound cannot return on the next note.
    fn clear(&mut self) {
        self.halo.clear();
        self.ringing = false;
    }
}
