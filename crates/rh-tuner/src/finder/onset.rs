//! Loudness, and noticing plucks.

/// Seconds of sound in one block.
const BLOCK_SECS: f32 = 0.008;
/// A pluck stands out from this many blocks before it: longer than a period of the lowest string.
const BEFORE: usize = 8;
/// How much louder a pluck is than what came before, as a ratio of power.
const LOUDER: f32 = 2.5;
/// The same for the treble alone. A string plucked again while it rings barely gets louder, but its
/// treble, which dies away first, comes back.
const BRIGHTER: f32 = 6.0;
/// Quieter than this is silence: -78 dB.
pub const SILENCE: f32 = 1.6e-8;

pub struct Onset {
    block: usize,
    filled: usize,
    power: f32,
    treble: f32,
    last: [f32; 2],
    /// Power and treble of the latest blocks.
    before: [(f32, f32); BEFORE],
    /// Blocks heard, up to the number needed to compare.
    warm: usize,
}

impl Onset {
    pub fn new(rate: f32) -> Self {
        Self {
            block: ((rate * BLOCK_SECS) as usize).max(1),
            filled: 0,
            power: 0.0,
            treble: 0.0,
            last: [0.0; 2],
            before: [(0.0, 0.0); BEFORE],
            warm: 0,
        }
    }

    /// Samples per block; a pluck is noticed this late at most.
    pub fn block(&self) -> usize {
        self.block
    }

    /// True on the last sample of a block in which a string was plucked.
    pub fn push(&mut self, x: f32) -> bool {
        let edge = x - 2.0 * self.last[0] + self.last[1];
        self.last = [x, self.last[0]];
        self.power += x * x;
        self.treble += edge * edge;
        self.filled += 1;
        if self.filled < self.block {
            return false;
        }
        let scale = 1.0 / self.block as f32;
        let now = (self.power * scale, self.treble * scale);
        (self.power, self.treble, self.filled) = (0.0, 0.0, 0);
        let loudest =
            |pick: fn(&(f32, f32)) -> f32| self.before.iter().map(pick).fold(0.0, f32::max);
        let louder = now.0 > LOUDER * loudest(|b| b.0);
        let brighter = now.1 > BRIGHTER * loudest(|b| b.1) && now.0 > 0.25 * loudest(|b| b.0);
        self.before.rotate_right(1);
        self.before[0] = now;
        let warm = self.warm >= BEFORE;
        self.warm = (self.warm + 1).min(BEFORE);
        warm && now.0 > SILENCE && (louder || brighter)
    }

    /// Average power over the latest 40 ms or so.
    pub fn power(&self) -> f32 {
        const RECENT: usize = 5;
        self.before[..RECENT].iter().map(|b| b.0).sum::<f32>() / RECENT as f32
    }

    pub fn reset(&mut self) {
        *self = Self {
            before: [(0.0, 0.0); BEFORE],
            filled: 0,
            power: 0.0,
            treble: 0.0,
            last: [0.0; 2],
            warm: 0,
            block: self.block,
        };
    }
}
