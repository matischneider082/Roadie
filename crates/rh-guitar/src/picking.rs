//! How hard this player picks, learned from the notes themselves.
//!
//! A MIDI guitar says little about loudness in absolute terms: a Jamstik gives ordinary notes low
//! velocities, and the pickup hears some strings better than others. So everything that asks "is that
//! loud or soft?" asks here first.
//! Clean-up compares a note with [`Picking::usual`], and [`Picking::loudness`] spreads the player's
//! own soft-to-hard range over the range a sound can use.
//!
//! The first few notes teach a lot, later ones little: after a few hundred, a quiet verse no longer
//! turns itself up. What the sound hears moves by a fraction of a step per note at most, so repeated
//! notes never pump.

use rh_model::STRINGS;

/// What the notes are taken to be before the first one, as velocities of equal weight.
const EXPECTED: [f32; 5] = [8.0, 14.0, 22.0, 32.0, 48.0];
const EXPECTED_USUAL: f32 = 22.0;
/// How many real notes that guess counts for.
const EXPECTED_WEIGHT: f32 = 3.0;
/// Once this many notes have been heard, older ones begin to fade from memory.
const MEMORY: f32 = 300.0;

/// Shares of all notes that are softer than this player's soft, usual and hard ones.
const SHARES: [f32; 3] = [0.08, 0.5, 0.94];
/// The loudness those three get.
const LOUDNESS: [f32; 3] = [36.0, 74.0, 112.0];
/// Nothing gets louder than this, however hard it is picked.
const LOUDEST: f32 = 121.0;

/// Limits on how far apart soft, usual and hard are taken to be, in doublings of velocity. Without
/// them, a player who picks very evenly would hear the smallest accident as an accent.
const SOFT_SPAN: [f32; 2] = [1.0, 2.2];
const HARD_SPAN: [f32; 2] = [0.8, 2.0];
/// Past this velocity there is nothing harder to come, whatever the player usually does.
const FULL: f32 = 120.0;

/// Largest difference taken into account between one string and all of them, in doublings.
const STRING_LIMIT: f32 = 0.8;
/// How much of that difference is evened out. The rest may well be meant.
const STRING_SHARE: f32 = 0.7;
/// Notes on a string before its difference counts half.
const STRING_PATIENCE: f32 = 10.0;

#[derive(Clone, Copy)]
struct Average {
    value: f32,
    notes: f32,
}

impl Average {
    const NEW: Self = Self {
        value: 0.0,
        notes: 0.0,
    };

    fn add(&mut self, x: f32) {
        self.notes = (self.notes + 1.0).min(MEMORY / 3.0);
        self.value += (x - self.value) / self.notes;
    }
}

pub(crate) struct Picking {
    /// Weight of every velocity heard so far, evened out between the strings.
    heard: [f32; 128],
    total: f32,
    /// Weight of the next note. Grows once memory is full, which is how older notes fade.
    weight: f32,
    notes: u32,
    all: Average,
    strings: [Average; STRINGS],
    /// Soft, usual and hard as the sound knows them, in doublings of velocity 1.
    marks: [f32; 3],
}

impl Picking {
    pub fn new() -> Self {
        let mut new = Self {
            heard: [0.0; 128],
            total: 0.0,
            weight: 1.0,
            notes: 0,
            all: Average::NEW,
            strings: [Average::NEW; STRINGS],
            marks: [0.0; 3],
        };
        new.expect(1.0);
        new
    }

    /// Fill in the guess that stands in for notes not played yet.
    fn expect(&mut self, scale: f32) {
        self.heard = [0.0; 128];
        for vel in EXPECTED {
            self.heard[bin(vel * scale)] += EXPECTED_WEIGHT / EXPECTED.len() as f32;
        }
        self.total = EXPECTED_WEIGHT;
        self.marks = self.targets();
    }

    /// Take a note into account. Only for real notes: a ghost says nothing about the player.
    pub fn learn(&mut self, vel: u8, string: u8) {
        let vel = f32::from(vel.clamp(1, 127));
        if self.notes == 0 {
            // Somebody who starts with a firm note, or plays a keyboard, is not whispering later.
            self.expect((vel / EXPECTED_USUAL).sqrt().clamp(0.8, 2.2));
        }
        self.notes = self.notes.saturating_add(1);
        let doublings = vel.log2();
        self.all.add(doublings);
        if let Some(string) = self.string_mut(string) {
            string.add(doublings);
        }

        self.heard[bin(vel / self.ear_for(string))] += self.weight;
        self.total += self.weight;
        if self.total > MEMORY * self.weight {
            self.weight *= 1.0 + 1.0 / MEMORY;
        }
        if self.weight > 1e6 {
            let shrink = self.weight.recip();
            self.heard.iter_mut().for_each(|w| *w *= shrink);
            self.total *= shrink;
            self.weight = 1.0;
        }

        let step = (0.6 / (self.notes as f32 + 1.0)).max(0.02);
        let targets = self.targets();
        for (mark, target) in self.marks.iter_mut().zip(targets) {
            *mark += (target - *mark).clamp(-step, step);
        }
    }

    /// The velocity of an ordinary note of this player on a string, or on any string for 0.
    pub fn usual(&self, string: u8) -> f32 {
        self.marks[1].exp2() * self.ear_for(string)
    }

    /// Spread this player's range over 1..=[`LOUDEST`].
    pub fn loudness(&self, vel: u8, string: u8) -> f32 {
        let x = (f32::from(vel.max(1)) / self.ear_for(string)).log2();
        let [soft, usual, hard] = self.marks;
        let [low, middle, high] = LOUDNESS;
        if x >= hard {
            // Still rising, ever more slowly.
            LOUDEST - (LOUDEST - high) * (-(x - hard) * 2.5).exp()
        } else if x >= usual {
            middle + (high - middle) * (x - usual) / (hard - usual)
        } else if x >= soft {
            low + (middle - low) * (x - soft) / (usual - soft)
        } else {
            // Below soft it falls in proportion, so that a ghost stays one.
            low * (x - soft).exp2()
        }
    }

    /// Where the marks should be, going by everything heard.
    fn targets(&self) -> [f32; 3] {
        let [soft, usual, hard] = SHARES.map(|share| self.velocity_at(share).log2());
        let top = FULL.log2().max(usual + 0.1);
        [
            usual - (usual - soft).clamp(SOFT_SPAN[0], SOFT_SPAN[1]),
            usual,
            (usual + (hard - usual).clamp(HARD_SPAN[0], HARD_SPAN[1])).min(top),
        ]
    }

    /// The velocity that this share of all notes stays below.
    fn velocity_at(&self, share: f32) -> f32 {
        let mut left = share * self.total;
        for (vel, weight) in self.heard.iter().enumerate() {
            if left <= *weight && *weight > 0.0 {
                return (vel as f32 - 0.5 + left / weight).max(1.0);
            }
            left -= weight;
        }
        127.0
    }

    /// How much louder than the others the pickup hears a string, as a factor.
    fn ear_for(&self, string: u8) -> f32 {
        let Some(own) = (string as usize)
            .checked_sub(1)
            .and_then(|i| self.strings.get(i))
        else {
            return 1.0;
        };
        let difference = (own.value - self.all.value).clamp(-STRING_LIMIT, STRING_LIMIT);
        let trust = own.notes / (own.notes + STRING_PATIENCE);
        (difference * trust * STRING_SHARE).exp2()
    }

    fn string_mut(&mut self, string: u8) -> Option<&mut Average> {
        self.strings.get_mut(usize::from(string).checked_sub(1)?)
    }
}

fn bin(vel: f32) -> usize {
    (vel.round() as usize).clamp(1, 127)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taught(notes: impl IntoIterator<Item = (u8, u8)>) -> Picking {
        let mut picking = Picking::new();
        for (vel, string) in notes {
            picking.learn(vel, string);
        }
        picking
    }

    /// Made up: somebody who picks softly, from their softest note to their hardest.
    const PLAYER: [u8; 12] = [7, 9, 11, 14, 16, 18, 21, 25, 30, 35, 42, 51];

    fn player(times: usize, scale: f32) -> impl Iterator<Item = (u8, u8)> {
        (0..PLAYER.len() * times).map(move |i| {
            let vel = PLAYER[i * 5 % PLAYER.len()];
            ((f32::from(vel) * scale).min(127.0) as u8, 0)
        })
    }

    #[test]
    fn soft_usual_and_hard_land_where_sounds_want_them() {
        for scale in [0.6, 1.0, 1.8] {
            let picking = taught(player(4, scale));
            let at = |vel: f32| picking.loudness((vel * scale) as u8, 0);
            assert!((28.0..48.0).contains(&at(8.0)), "{scale}: {}", at(8.0));
            assert!((62.0..88.0).contains(&at(20.0)), "{scale}: {}", at(20.0));
            assert!((100.0..119.0).contains(&at(52.0)), "{scale}: {}", at(52.0));
        }
    }

    #[test]
    fn louder_picking_is_always_louder() {
        for picking in [
            Picking::new(),
            taught(player(1, 1.0)),
            taught(player(9, 2.0)),
        ] {
            let all: Vec<f32> = (1..=127).map(|vel| picking.loudness(vel, 0)).collect();
            assert!(all.windows(2).all(|w| w[0] < w[1]), "{all:?}");
            assert!(all[0] >= 1.0 && all[126] <= 121.0);
        }
    }

    #[test]
    fn the_same_note_over_and_over_stays_the_same() {
        let mut picking = taught(player(3, 1.0));
        let mut last = picking.loudness(24, 0);
        let first = last;
        for _ in 0..60 {
            picking.learn(24, 0);
            let now = picking.loudness(24, 0);
            assert!((now - last).abs() < 1.2, "{last} to {now}");
            last = now;
        }
        assert!((last - first).abs() < 12.0, "{first} to {last}");
    }

    #[test]
    fn a_quiet_verse_stays_quiet() {
        let mut picking = taught(player(20, 1.0));
        let before = picking.loudness(10, 0);
        (0..40).for_each(|_| picking.learn(10, 0));
        let after = picking.loudness(10, 0);
        assert!(after - before < 8.0, "{before} to {after}");
    }

    #[test]
    fn a_string_the_pickup_hears_badly_is_lifted() {
        // The same strums, but string 3 arrives at half the velocity.
        let strum = |i: usize| {
            let vel = PLAYER[i * 5 % PLAYER.len()].max(12);
            [(vel, 4), (vel / 2, 3), (vel, 2)]
        };
        let picking = taught((0..40).flat_map(strum));
        let (weak, strong) = (picking.loudness(12, 3), picking.loudness(24, 4));
        assert!((strong - weak).abs() < 16.0, "{weak} against {strong}");
        assert!(weak < strong, "but not all of it is the pickup");
        assert!(picking.usual(3) < 0.75 * picking.usual(4));
    }
}
