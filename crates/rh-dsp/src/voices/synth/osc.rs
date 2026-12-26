//! Oscillators: band-limited tables, phases, and the slow unsteadiness of analog circuits.

use super::{unit, Rng, MAX_STEP};
use std::{
    f32::consts::{LN_2, PI, TAU},
    sync::OnceLock,
};

/// The full `u32` range is one cycle, so wrapping is free.
const CYCLE: f64 = 4_294_967_296.0;
/// Highest pitch in cycles per frame before fading out, and where the oscillator mutes.
const TOP_STEP: f32 = 0.45;
const MUTE_STEP: f32 = 0.49;

// ---------------------------------------------------------------- tables

const SIZE_BITS: u32 = 11;
const SIZE: usize = 1 << SIZE_BITS;
const HARMONICS: [usize; 17] = [
    256, 181, 128, 90, 64, 45, 32, 23, 16, 11, 8, 6, 5, 4, 3, 2, 1,
];
/// Strength of the first harmonic in a triangle and in a saw that reach from -1 to 1.
const TRIANGLE_H1: f32 = 8.0 / (PI * PI);
const SAW_H1: f32 = 2.0 / PI;

/// One number for each of sine, triangle and saw. The fourth is always 0 and makes it fit a register.
type Three = [f32; 4];
/// The three waves side by side. The extra entry saves a wrap when interpolating.
type Table = [Three; SIZE + 1];

/// Band-limited waves, one table per half octave, built once and shared by every voice.
pub(super) struct Waves {
    tables: Vec<Table>,
    sine: [f32; SIZE + 1],
}

impl Waves {
    pub fn shared() -> &'static Waves {
        static WAVES: OnceLock<Waves> = OnceLock::new();
        WAVES.get_or_init(Waves::build)
    }

    fn build() -> Self {
        let sine = std::array::from_fn(|i| (TAU * (i % SIZE) as f32 / SIZE as f32).sin());
        let mut sum = vec![Three::default(); SIZE];
        let mut tables = vec![[Three::default(); SIZE + 1]; HARMONICS.len()];
        for n in 1..=HARMONICS[0] {
            let inv = 1.0 / n as f32;
            let odd = (n % 2) as f32;
            let flip = if n % 4 == 3 { -1.0 } else { 1.0 };
            let gain = [
                if n == 1 { 1.0 } else { 0.0 },
                odd * flip * inv * inv * TRIANGLE_H1,
                inv * SAW_H1,
                0.0,
            ];
            for (i, s) in sum.iter_mut().enumerate() {
                let x: f32 = sine[(i * n) % SIZE];
                for (s, g) in s.iter_mut().zip(gain) {
                    *s += x * g;
                }
            }
            if let Some(level) = HARMONICS.iter().position(|h| *h == n) {
                tables[level][..SIZE].copy_from_slice(&sum);
                tables[level][SIZE] = sum[0];
            }
        }
        Self { tables, sine }
    }

    /// The richest table whose highest harmonic stays below Nyquist at `step` cycles per frame.
    fn level_for(step: f32) -> usize {
        let limit = 0.48 / step.max(1e-6);
        HARMONICS
            .iter()
            .position(|h| *h as f32 <= limit)
            .unwrap_or(HARMONICS.len() - 1)
    }

    /// A clean sine, for frequency modulation.
    #[inline(always)]
    pub fn sine(&self, phase: u32) -> f32 {
        let (i, f) = place(phase);
        self.sine[i] + (self.sine[i + 1] - self.sine[i]) * f
    }
}

/// Entry and fraction of a phase.
#[inline(always)]
fn place(phase: u32) -> (usize, f32) {
    const FRAC_BITS: u32 = 32 - SIZE_BITS;
    const FRAC: f32 = 1.0 / (1u32 << FRAC_BITS) as f32;
    let fraction = phase & ((1 << FRAC_BITS) - 1);
    ((phase >> FRAC_BITS) as usize, fraction as i32 as f32 * FRAC)
}

/// Add the waves of `table` at `phases`, moved by `shift`, to what goes to both ears and what goes to one
/// ear and is taken from the other. The three waves stay apart in the sums until all is added up, which
/// lets the processor work on them at once.
#[inline(always)]
fn add_waves(
    table: &Table,
    phases: &[u32],
    shift: u32,
    weights: [Three; 2],
    [mid, side]: [&mut [Three]; 2],
) {
    for ((phase, mid), side) in phases.iter().zip(mid).zip(side) {
        let (i, f) = place(phase.wrapping_add(shift));
        let (a, b) = (&table[i], &table[i + 1]);
        for k in 0..4 {
            let x = a[k] + (b[k] - a[k]) * f;
            mid[k] += x * weights[0][k];
            side[k] += x * weights[1][k];
        }
    }
}

/// The same for the middle oscillator, which both ears hear alike.
#[inline(always)]
fn add_wave(table: &Table, phases: &[u32], shift: u32, weights: Three, mid: &mut [Three]) {
    for (phase, mid) in phases.iter().zip(mid) {
        let (i, f) = place(phase.wrapping_add(shift));
        let (a, b) = (&table[i], &table[i + 1]);
        for k in 0..4 {
            mid[k] += (a[k] + (b[k] - a[k]) * f) * weights[k];
        }
    }
}

// ---------------------------------------------------------------- wave shapes

/// How much of each wave to mix.
#[derive(Clone, Copy, Default)]
pub(super) struct Blend {
    waves: Three,
    /// A pulse is one saw, counted in `waves`, minus another. How far apart they are is its width,
    /// which may move.
    pulse: f32,
    /// Strength of the first harmonic of `waves`.
    h1: f32,
}

impl Blend {
    /// 0 sine, 1/3 triangle, 2/3 saw, 1 square, level-matched by ear-weighted rms.
    pub fn of_shape(shape: f32) -> Self {
        const LEVEL: [f32; 4] = [0.95, 1.1, 0.95, 0.62];
        let at = unit(shape) * 3.0;
        let [sine, triangle, saw, pulse] =
            std::array::from_fn(|i| LEVEL[i] * (1.0 - (at - i as f32).abs()).max(0.0));
        Self {
            waves: [sine, triangle, saw + pulse, 0.0],
            pulse,
            h1: sine + triangle * TRIANGLE_H1 + (saw + pulse) * SAW_H1,
        }
    }

    /// 0 for a sine ..= 1 for waves with plenty of harmonics.
    fn richness(&self) -> f32 {
        1.0 - (self.waves[0] + 0.7 * self.waves[1]).min(1.0)
    }

    /// Weights that give the blend at `level` with `h1` times its own first harmonic added.
    fn weigh(&self, level: f32, h1: f32) -> [Three; 2] {
        let mut first = self.waves.map(|w| w * level);
        first[0] += self.h1 * h1;
        [
            first,
            [-self.pulse * SAW_H1 * h1, 0.0, -self.pulse * level, 0.0],
        ]
    }
}

// ---------------------------------------------------------------- oscillators

/// A phase that follows a pitch, in straight lines from one look at the controls to the next.
#[derive(Clone, Copy)]
pub(super) struct Osc {
    phase: u32,
    /// Phase per frame, and how much that grows with every frame.
    inc: u32,
    slope: i32,
    /// Cycles per frame at the end of the current line.
    step: f32,
    /// The table to come from and the one to arrive at.
    level: (usize, usize),
    /// Gain fade from `TOP_STEP` to `MUTE_STEP` so tones above Nyquist stay silent.
    gain: (f32, f32),
}

impl Default for Osc {
    fn default() -> Self {
        Self {
            phase: 0,
            inc: 0,
            slope: 0,
            step: 0.0,
            level: (0, 0),
            gain: (1.0, 1.0),
        }
    }
}

impl Osc {
    fn starting_at(phase: u32) -> Self {
        Self {
            phase,
            ..Self::default()
        }
    }

    fn gain_for(step: f32) -> f32 {
        ((MUTE_STEP - step) / (MUTE_STEP - TOP_STEP)).clamp(0.0, 1.0)
    }

    /// Be at `step` cycles per frame at once.
    pub fn jump(&mut self, step: f32) {
        self.step = step.clamp(1e-6, MUTE_STEP);
        let level = Waves::level_for(self.step);
        self.level = (level, level);
        let gain = Self::gain_for(step);
        self.gain = (gain, gain);
    }

    /// Reach `step` cycles per frame in `frames` frames.
    pub fn aim(&mut self, step: f32, frames: usize) {
        let (from, to) = (self.step, step.clamp(1e-6, MUTE_STEP));
        self.inc = (from as f64 * CYCLE) as u32;
        self.slope = ((to - from) as f64 * CYCLE / frames as f64) as i32;
        self.step = to;
        self.level = (self.level.1, Waves::level_for(from.max(to)));
        self.gain = (self.gain.1, Self::gain_for(step));
    }

    /// Move on, writing down where every frame is.
    #[inline]
    pub fn run(&mut self, phases: &mut [u32]) {
        for p in phases {
            *p = self.phase;
            self.inc = self.inc.wrapping_add_signed(self.slope);
            self.phase = self.phase.wrapping_add(self.inc);
        }
    }
}

// ---------------------------------------------------------------- unsteadiness

/// A sine of `turns`, exact enough for slow movement but not for sound.
#[inline]
pub(super) fn sway(turns: f32) -> f32 {
    let x = turns - turns.floor() - 0.5;
    let y = x * (16.0 * x.abs() - 8.0);
    y * (0.775 + 0.225 * y.abs())
}

/// Slow movement between -1 and 1 that never quite repeats: two sways in no simple ratio.
#[derive(Clone, Copy, Default)]
pub(super) struct Wander {
    at: [f32; 2],
    hz: [f32; 2],
}

impl Wander {
    /// Slower than `hz` most of the time.
    pub fn new(rng: &mut Rng, hz: f32) -> Self {
        let mut around = |hz: f32| hz * (0.75 + 0.5 * rng.unipolar());
        let hz = [around(0.45 * hz), around(hz)];
        Self {
            at: [rng.unipolar(), rng.unipolar()],
            hz,
        }
    }

    pub fn step(&mut self, secs: f32) -> f32 {
        for (at, hz) in self.at.iter_mut().zip(self.hz) {
            *at += hz * secs;
            *at -= at.floor();
        }
        0.62 * sway(self.at[0]) + 0.38 * sway(self.at[1])
    }
}

// ---------------------------------------------------------------- unison

const SIDES: usize = 4;

/// One oscillator with detuned copies around it.
///
/// Copies that drift past each other cancel now and then. Heard on the first harmonic, that is a note
/// that comes out loud or soft by chance, so the middle oscillator alone provides it. The copies bring
/// the shimmer above it, and what they have of the first harmonic goes to left and right in opposite
/// directions, where it widens the sound but cancels in the sum.
pub(super) struct Stack {
    middle: Osc,
    middle_loose: Loose,
    middle_weights: [Three; 2],
    /// Whether the middle oscillator is in the second of the two cycles that make one of the sub.
    second: bool,
    sides: [Side; SIDES],
    count: usize,
    /// Whether there are pulses, whose width moves.
    pulses: bool,
}

#[derive(Clone, Copy, Default)]
struct Side {
    osc: Osc,
    /// Semitones from the note.
    detune: f32,
    loose: Loose,
    /// What both ears get, and what goes to the left and is taken from the right. For the first saw with
    /// the other waves, and for the second saw of a pulse.
    weights: [[Three; 2]; 2],
}

/// What no two oscillators of an analog synthesiser agree on.
#[derive(Clone, Copy, Default)]
struct Loose {
    pitch: Wander,
    /// How far the pitch strays, in semitones.
    reach: f32,
    width: Wander,
    /// Half of how much further than half a cycle the two saws of a pulse are apart.
    apart: i32,
    /// Position in the vibrato, in turns: players in a section do not move as one.
    vibrato: f32,
}

impl Loose {
    fn new(rng: &mut Rng, cents: f32, vibrato: f32) -> Self {
        Self {
            pitch: Wander::new(rng, 0.45),
            reach: cents / 100.0,
            width: Wander::new(rng, 0.3),
            apart: 0,
            vibrato,
        }
    }

    /// Move on and tell how many semitones off the note this one is now.
    #[inline]
    fn step(&mut self, secs: f32, (depth, turns): (f32, f32), pulses: bool) -> f32 {
        if pulses {
            let width = 0.47 + 0.03 * self.width.step(secs);
            self.apart = (0.5 * (width - 0.5) * CYCLE as f32) as i32;
        }
        let strays = self.reach * self.pitch.step(secs);
        if depth > 0.0 {
            strays + depth * sway(turns + self.vibrato)
        } else {
            strays
        }
    }

    /// Where the two saws are. Both move, so the first harmonic of the pulse stays where it is.
    fn shifts(&self) -> [u32; 2] {
        let first = self.apart.wrapping_neg() as u32;
        [first, (1u32 << 31).wrapping_add_signed(self.apart)]
    }
}

/// Whether so much spread adds copies at all.
fn has_sides(spread: f32) -> bool {
    spread >= 0.01
}

impl Default for Stack {
    fn default() -> Self {
        Self {
            middle: Osc::default(),
            middle_loose: Loose::default(),
            middle_weights: Default::default(),
            second: false,
            sides: [Side::default(); SIDES],
            count: 0,
            pulses: false,
        }
    }
}

impl Stack {
    pub fn new(spread: f32, key: f32, blend: &Blend, rng: &mut Rng) -> Self {
        let mut stack = Self {
            middle_loose: Loose::new(rng, 0.5, 0.0),
            middle_weights: blend.weigh(1.0, 0.0),
            pulses: blend.pulse > 0.0,
            ..Self::default()
        };
        if !has_sides(spread) {
            return stack;
        }
        // The outer pair joins gradually, and the inner one makes room for it.
        let outer = ((spread - 0.3) / 0.3).clamp(0.0, 1.0);
        stack.count = if outer > 0.0 { SIDES } else { 2 };
        // The same detune beats faster on high notes, so narrow it there.
        let cents = 22.0 * spread.powf(1.3) * (-(key - 60.0) / 36.0).exp2().min(1.6);
        let near = 1.0 - 0.48 * outer;
        let mid = (spread / 0.5).min(1.0).powf(0.6);
        let side = 0.38 * spread.powf(0.7);
        // (detune, both ears, one ear, phase). Uneven, so the copies never beat in step. Their phases cancel
        // the second and third harmonics, and the first in what the ears do not share. So every note begins
        // alike, wherever `turn` puts the copies against the middle.
        let copies: [(f32, f32, f32, f32); SIDES] = [
            (-near, 0.6 * mid, side, 0.0),
            (0.94 * near, 0.6 * mid, -side, 0.25),
            (1.0, 0.5 * mid * outer, side * outer, 0.5),
            (-0.97, 0.5 * mid * outer, -side * outer, 0.75),
        ];
        let turn = rng.unipolar();

        let shared: f32 = copies.iter().map(|c| c.1 * c.1).sum();
        let apart: f32 = copies.iter().map(|c| c.2 * c.2).sum();
        // Chance used to take a decibel away from narrow stacks. Sounds are levelled with that in mind.
        let habit = 1.0 + 0.28 * (spread / 0.06).min(1.0);
        let level = (habit * (1.0 + shared + apart)).sqrt().recip();
        // The middle makes up for the first harmonic that the copies leave out.
        stack.middle_weights = blend.weigh(level, level * ((1.0 + shared).sqrt() - 1.0));

        // Low notes keep their first harmonic in the middle altogether. A sine has nothing else to be wide
        // with, so it goes less far.
        let low = 1.0 - 0.7 * ((key - 40.0) / 44.0).clamp(0.0, 1.0);
        let kept_out = low * (0.7 + 0.3 * blend.richness());
        for (s, (detune, mid, side, phase)) in stack.sides.iter_mut().zip(copies) {
            let phase = (turn + phase + 0.02 * rng.bipolar()).rem_euclid(1.0);
            let late = 0.3 * spread * rng.bipolar();
            let (mid, side) = (mid * level, side * level);
            let (mid, side) = (blend.weigh(mid, -mid), blend.weigh(side, -side * kept_out));
            *s = Side {
                osc: Osc::starting_at((phase as f64 * CYCLE) as u32),
                detune: detune * cents / 100.0,
                loose: Loose::new(rng, 1.0 + 3.0 * spread, late),
                weights: [[mid[0], side[0]], [mid[1], side[1]]],
            };
        }
        stack
    }

    /// Head for `step` cycles per frame. `vibrato` is its depth in semitones and where it is in turns.
    pub fn aim(&mut self, step: f32, vibrato: (f32, f32), secs: f32, frames: usize) {
        self.each(vibrato, secs, |osc, ratio| osc.aim(step * ratio, frames));
    }

    /// Be there at once, on a new note.
    pub fn jump(&mut self, step: f32, vibrato: (f32, f32)) {
        self.each(vibrato, 0.0, |osc, ratio| osc.jump(step * ratio));
    }

    fn each(&mut self, vibrato: (f32, f32), secs: f32, mut go: impl FnMut(&mut Osc, f32)) {
        // 2^(semitones / 12), exact to a thousandth of a cent over the semitone or so needed here.
        let ratio = |semis: f32| {
            let x = semis * (LN_2 / 12.0);
            1.0 + x * (1.0 + x * (0.5 + x / 6.0))
        };
        let off = self.middle_loose.step(secs, vibrato, self.pulses);
        go(&mut self.middle, ratio(off));
        for s in &mut self.sides[..self.count] {
            let off = s.detune + s.loose.step(secs, vibrato, self.pulses);
            go(&mut s.osc, ratio(off));
        }
    }

    /// Render what both ears get into `mid`, and into `side` what goes to the left and is taken from the
    /// right. Leaves the phases of the middle oscillator in `phases`. `mix` is how far the current line
    /// has been followed, 0..1, and what every frame adds to that.
    pub fn play(
        &mut self,
        waves: &Waves,
        mix: (f32, f32),
        phases: &mut [u32],
        mid: &mut [f32],
        side: &mut [f32],
    ) {
        let n = phases.len();
        let (mut to_mid, mut to_side) =
            ([Three::default(); MAX_STEP], [Three::default(); MAX_STEP]);
        let (to_mid, to_side) = (&mut to_mid[..n], &mut to_side[..n]);
        let saws = if self.pulses { 2 } else { 1 };

        self.middle.run(phases);
        let shifts = self.middle_loose.shifts();
        let (old, new) = self.middle.level;
        let (old_g, new_g) = self.middle.gain;
        if old_g > 0.0 || new_g > 0.0 {
            for (shift, weights) in shifts.into_iter().zip(self.middle_weights).take(saws) {
                if old == new && old_g == new_g {
                    let weights = if new_g == 1.0 {
                        weights
                    } else {
                        weights.map(|w| w * new_g)
                    };
                    add_wave(&waves.tables[new], phases, shift, weights, to_mid);
                } else {
                    fade_waves(
                        waves,
                        (old, new),
                        (old_g, new_g),
                        mix,
                        phases,
                        shift,
                        [weights, NONE],
                        [to_mid, to_side],
                    );
                }
            }
        }
        let mut own = [0; MAX_STEP];
        let own = &mut own[..n];
        for s in &mut self.sides[..self.count] {
            s.osc.run(own);
            let (old, new) = s.osc.level;
            let (old_g, new_g) = s.osc.gain;
            if old_g == 0.0 && new_g == 0.0 {
                continue;
            }
            for (shift, weights) in s.loose.shifts().into_iter().zip(s.weights).take(saws) {
                if old == new && old_g == new_g {
                    let weights = if new_g == 1.0 {
                        weights
                    } else {
                        weights.map(|row| row.map(|w| w * new_g))
                    };
                    add_waves(&waves.tables[new], own, shift, weights, [to_mid, to_side]);
                } else {
                    fade_waves(
                        waves,
                        (old, new),
                        (old_g, new_g),
                        mix,
                        own,
                        shift,
                        weights,
                        [to_mid, to_side],
                    );
                }
            }
        }
        for (x, sum) in mid.iter_mut().zip(to_mid) {
            *x = sum[0] + sum[1] + sum[2];
        }
        if self.count > 0 {
            for (x, sum) in side.iter_mut().zip(to_side) {
                *x = sum[0] + sum[1] + sum[2];
            }
        }
    }

    /// Add an octave below the middle oscillator, counted from its cycles, so that the two never part.
    /// `phases` are the ones [`play`](Self::play) left.
    pub fn play_sub(&mut self, waves: &Waves, level: f32, phases: &[u32], mid: &mut [f32]) {
        for (i, (phase, mid)) in phases.iter().zip(mid).enumerate() {
            let x = waves.sine((phase >> 1) | ((self.second as u32) << 31));
            // Nearly a sine, with just enough above it to be heard on small speakers.
            *mid += level * x * (1.08 - 0.1 * x * x);
            let next = phases.get(i + 1).unwrap_or(&self.middle.phase);
            self.second ^= next < phase;
        }
    }
}

const NONE: Three = [0.0; 4];

/// [`add_waves`] on the way from one table to another, so the top harmonics never switch abruptly. `mix`
/// is how much of the new one there is, and what every frame adds to that.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn fade_waves(
    waves: &Waves,
    (old, new): (usize, usize),
    (old_g, new_g): (f32, f32),
    (mut mix, per_frame): (f32, f32),
    phases: &[u32],
    shift: u32,
    weights: [Three; 2],
    [mid, side]: [&mut [Three]; 2],
) {
    for ((phase, mid), side) in phases.iter().zip(mid).zip(side) {
        mix += per_frame;
        for (table, share) in [(old, (1.0 - mix) * old_g), (new, mix * new_g)] {
            if share == 0.0 {
                continue;
            }
            let weights = weights.map(|w| w.map(|w| w * share));
            let one = std::slice::from_ref(phase);
            let sums = [std::slice::from_mut(mid), std::slice::from_mut(side)];
            add_waves(&waves.tables[table], one, shift, weights, sums);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sway_is_a_sine() {
        for i in -40..40 {
            let turns = i as f32 / 20.0;
            let off = sway(turns) - (TAU * turns).sin();
            assert!(off.abs() < 2e-3, "{turns}: {off}");
        }
    }

    #[test]
    fn wandering_stays_within_bounds_and_moves() {
        let mut w = Wander::new(&mut Rng::new(3), 0.5);
        let x: Vec<f32> = (0..30_000).map(|_| w.step(0.001)).collect();
        assert!(x.iter().all(|v| v.abs() <= 1.0));
        assert!(x.iter().any(|v| *v > 0.5) && x.iter().any(|v| *v < -0.5));
        assert!(x.windows(2).all(|w| (w[1] - w[0]).abs() < 0.01));
    }

    /// One cycle of `blend` in 32 steps, with `h1` times its first harmonic added.
    fn cycle(blend: &Blend, apart: i32, h1: f32) -> Vec<f32> {
        let phases: Vec<u32> = (0..32).map(|i| i << 27).collect();
        let mut sum = vec![Three::default(); 32];
        let loose = Loose {
            apart,
            ..Loose::default()
        };
        for (shift, weights) in loose.shifts().into_iter().zip(blend.weigh(1.0, h1)) {
            add_wave(
                &Waves::shared().tables[0],
                &phases,
                shift,
                weights,
                &mut sum,
            );
        }
        sum.iter().map(|s| s.iter().sum()).collect()
    }

    #[test]
    fn a_square_is_two_saws() {
        let square = Blend::of_shape(1.0);
        for (i, x) in cycle(&square, 0, 0.0).into_iter().enumerate() {
            let ideal = [0.62, -0.62][i / 16];
            assert!(i % 16 == 0 || (x - ideal).abs() < 0.02, "{i}: {x}");
        }
    }

    #[test]
    fn the_first_harmonic_can_be_taken_out_of_any_shape() {
        for shape in [0.0, 0.2, 0.33, 0.5, 0.66, 0.8, 1.0] {
            for apart in [0, -60_000_000] {
                let x = cycle(&Blend::of_shape(shape), apart, -1.0);
                let (s, c) = x.iter().enumerate().fold((0.0, 0.0), |(s, c), (i, x)| {
                    let at = TAU * i as f32 / 32.0;
                    (s + x * at.sin() / 16.0, c + x * at.cos() / 16.0)
                });
                // Harmonics far above fold back into so coarse a picture, but only a little.
                assert!(s.abs() < 0.02 && c.abs() < 0.02, "shape {shape}: {s} {c}");
            }
        }
    }

    #[test]
    fn the_sub_keeps_step_with_the_note() {
        let waves = Waves::shared();
        let blend = Blend::of_shape(0.66);
        let mut stack = Stack::new(0.0, 40.0, &blend, &mut Rng::new(9));
        stack.jump(0.01, (0.0, 0.0));
        let mut turns = 0.0f64;
        for look in 0..5_000 {
            let step = 0.01 + 0.008 * (look as f32 / 300.0).sin();
            stack.aim(step, (0.0, 0.0), 1.0 / 3_000.0, 16);
            // In uneven portions, as when a block ends in between.
            for n in [5, 11] {
                let (mut phases, mut mid, mut side) = ([0; 16], [0.0; 16], [0.0; 16]);
                let phases = &mut phases[..n];
                let before = stack.middle.phase;
                stack.play(waves, (0.0, 1.0 / 16.0), phases, &mut mid, &mut side);
                stack.play_sub(waves, 1.0, phases, &mut mid);
                turns += stack.middle.phase.wrapping_sub(before) as f64 / CYCLE;
                let half = (turns / 2.0).fract();
                // Too close to the turn of a cycle to tell.
                if (half - 0.5).abs() > 1e-3 && half > 1e-3 && half < 0.999 {
                    assert_eq!(stack.second, half > 0.5, "after {turns} cycles");
                }
            }
        }
    }

    #[test]
    fn fades_out_above_nyquist_instead_of_clamping_pitch() {
        let waves = Waves::shared();
        let blend = Blend::of_shape(0.0);
        let peak_at = |step: f32| {
            let mut stack = Stack::new(0.0, 60.0, &blend, &mut Rng::new(1));
            stack.jump(step, (0.0, 0.0));
            stack.aim(step, (0.0, 0.0), 1.0 / 3_000.0, 16);
            let (mut phases, mut mid, mut side) = ([0; 16], [0.0; 16], [0.0; 16]);
            stack.play(waves, (0.0, 1.0 / 16.0), &mut phases, &mut mid, &mut side);
            mid.iter().fold(0.0f32, |m, x| m.max(x.abs()))
        };
        let full = peak_at(TOP_STEP);
        let mid = peak_at(0.5 * (TOP_STEP + MUTE_STEP));
        let muted = peak_at(MUTE_STEP);
        assert!(full > 0.5, "at TOP_STEP: {full}");
        assert!((mid - 0.5 * full).abs() < 0.08, "mid fade: {mid} vs {full}");
        assert_eq!(muted, 0.0, "above Nyquist should be muted");
    }
}
