//! The room every track shares: a warm, dense chamber of about 2.2 seconds.
//!
//! ```text
//! in -> low cut -> pre-delay -> diffusers -+-> spray of echoes ----------------(+)-> out
//!                                          +-> network of sixteen lines -> taps --^
//! ```
//!
//! What sets a good plate or chamber apart from a cheap one is how it starts and how evenly it ends.
//!
//! * **Start.** The diffusers smear every sound within a few milliseconds, and the *spray*, some
//!   sixty echoes at random times with random signs, carries it on without a gap until the network
//!   has filled up. No single echo sticks out.
//! * **End.** Sixteen delay lines feed each other through a Hadamard matrix, with another diffuser
//!   inside each loop, so echoes multiply with every pass. Every line loses treble faster than the
//!   middle and a little bass too, and drifts slowly in length. That spreads the resonances so
//!   thickly that none can be heard ringing.

use super::parts::{add_echo, cubic, flush, sane, OnePole};
use std::f32::consts::{FRAC_1_SQRT_2, TAU};

const LINES: usize = 16;
/// Line lengths in milliseconds, spread evenly by ratio and rounded to primes in `new`.
const LENGTH_MS: [f32; LINES] = [
    31.1, 89.7, 44.9, 69.1, 34.3, 83.3, 49.3, 63.7, 37.3, 77.7, 53.9, 58.7, 41.1, 73.1, 51.1, 61.3,
];
/// Diffusers inside the loops, in milliseconds, and their strength.
const WASH_MS: [f32; LINES] = [
    7.9, 4.3, 10.1, 5.9, 8.7, 3.7, 6.7, 9.3, 5.3, 11.3, 4.7, 7.3, 9.9, 6.1, 8.3, 5.1,
];
const WASH: f32 = 0.5;
/// Seconds to fall by 60 dB: in the bass, in the middle, and at `BRIGHT_HZ`.
const BASS_DECAY_SECS: f32 = 1.75;
const DECAY_SECS: f32 = 2.3;
const BRIGHT_DECAY_SECS: f32 = 1.0;
/// Below here the bass decay takes over.
const BASS_HZ: f32 = 240.0;
const BRIGHT_HZ: f32 = 4_000.0;
const PRE_DELAY_MS: f32 = 7.0;
/// Diffusers: length left and right in milliseconds, and strength.
const DIFFUSERS: [(f32, f32, f32); 5] = [
    (1.13, 1.27, 0.7),
    (2.77, 2.51, 0.7),
    (4.19, 4.57, 0.68),
    (6.83, 6.31, 0.62),
    (9.71, 10.43, 0.56),
];
/// From this diffuser on the sides are blended, so each multiplies the echoes of both.
const BLEND_FROM: usize = 2;
/// The spray: echoes per ear, how long it lasts, and its level against the network.
const SPRAY: usize = 36;
const SPRAY_MS: f32 = 84.0;
const SPRAY_LEVEL: f32 = 0.46;
/// How far a line drifts, in milliseconds either way.
const DRIFT_MS: f32 = 0.2;
/// Frames worked on at once.
const PART: usize = 32;
/// The drift is recomputed this often and ramped in between.
const CONTROL: usize = 32;
const GAIN: f32 = 0.5;
/// About -120 dB: below this the room is asleep.
const SILENCE: f32 = 1e-6;
/// Floats zeroed per callback while finishing an explicit reset (64 KB).
const CLEAR_CHUNK: usize = 16_384;

/// Shared stereo reverb, fed by every track's Space send.
pub struct Reverb {
    entry: Entry,
    spray: Spray,
    room: Room,
    top: [OnePole; 2],
    top_coef: f32,
    /// Samples since anything was audible.
    quiet: usize,
    asleep: bool,
    /// Counts down while `reset` fades the tail.
    fade: f32,
    fade_step: f32,
    fading: bool,
    /// Floats of delay memory already cleared since the last explicit reset.
    clearing: Option<usize>,
}

impl Reverb {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            entry: Entry::new(sample_rate),
            spray: Spray::new(sample_rate),
            room: Room::new(sample_rate),
            top: Default::default(),
            top_coef: OnePole::coef(sample_rate, 7_000.0),
            quiet: 0,
            asleep: true,
            fade: 1.0,
            fade_step: 1.0 / (0.005 * sample_rate),
            fading: false,
            clearing: None,
        }
    }

    /// Read the send buses, add the wet signal to `out_l` and `out_r`.
    pub fn process_add(
        &mut self,
        send_l: &[f32],
        send_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        if self.clearing.is_some() {
            self.clear_some(CLEAR_CHUNK);
        }
        let input = send_l.chunks(PART).zip(send_r.chunks(PART));
        let output = out_l.chunks_mut(PART).zip(out_r.chunks_mut(PART));
        for ((l, r), (out_l, out_r)) in input.zip(output) {
            let loud = l.iter().chain(r).any(|x| sane(*x).abs() > SILENCE);
            if self.asleep && !loud {
                self.pass(l.len());
                continue;
            }
            if self.asleep && self.clearing.is_some() {
                self.clear_some(usize::MAX);
            }
            self.asleep = false;
            let heard = self.process_part(l, r, out_l, out_r);
            self.quiet = if loud || heard > SILENCE {
                0
            } else {
                self.quiet + l.len()
            };
            // Longer than any gap between two echoes in the network; contents are below -120 dB.
            if self.quiet > self.room.longest * 2 {
                self.sleep();
            }
        }
    }

    /// Let `frames` go by in silence. Call it instead of [`process_add`](Self::process_add) for as long as
    /// nothing goes in and nothing rings, so that the drift is where it would be anyway.
    pub fn pass(&mut self, frames: usize) {
        self.room.drift.pass(frames);
    }

    /// Returns the loudest sample of what it added.
    fn process_part(
        &mut self,
        send_l: &[f32],
        send_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) -> f32 {
        let n = send_l.len();
        let (mut l, mut r) = ([0.0; PART], [0.0; PART]);
        for i in 0..n {
            (l[i], r[i]) = self.entry.tick(sane(send_l[i]), sane(send_r[i]));
        }
        let mut early = [[0.0; PART]; 2];
        self.spray.play([&l[..n], &r[..n]], &mut early);
        let mut loudest = 0.0f32;
        for i in 0..n {
            let (a, b) = self.room.tick(l[i], r[i]);
            if self.fading {
                self.fade = (self.fade - self.fade_step).max(0.0);
            }
            let gain = GAIN * self.fade;
            let a = self.top[0].low(a + early[0][i], self.top_coef) * gain;
            let b = self.top[1].low(b + early[1][i], self.top_coef) * gain;
            loudest = loudest.max(a.abs()).max(b.abs());
            out_l[i] += a;
            out_r[i] += b;
        }
        if self.fade == 0.0 {
            self.sleep();
            self.clearing = Some(0);
        }
        loudest
    }

    /// Silence the room: the tail fades within about 5 ms of further processing.
    pub fn reset(&mut self) {
        self.fading = !self.asleep;
    }

    /// Reset flags and filter state without touching multi-MB delay buffers.
    fn sleep(&mut self) {
        self.entry.cut = Default::default();
        self.room.state = [0.0; LINES];
        self.room.bass = [0.0; LINES];
        self.top = Default::default();
        self.quiet = 0;
        self.asleep = true;
        self.fade = 1.0;
        self.fading = false;
    }

    /// Clear up to `budget` floats of delay memory; stops once all buffers are zeroed.
    fn clear_some(&mut self, mut budget: usize) {
        let Some(mut skip) = self.clearing else {
            return;
        };
        let mut total = skip;
        let mut clear = |buf: &mut [f32]| {
            if skip >= buf.len() {
                skip -= buf.len();
                return;
            }
            if budget == 0 {
                return;
            }
            let n = (buf.len() - skip).min(budget);
            buf[skip..skip + n].fill(0.0);
            total += n;
            budget -= n;
            skip = 0;
        };
        for ring in &mut self.entry.wait {
            clear(&mut ring.buf);
        }
        for d in &mut self.entry.diffusers {
            clear(&mut d.left.buf);
            clear(&mut d.right.buf);
        }
        for m in &mut self.spray.memory {
            clear(m);
        }
        clear(&mut self.room.wash);
        clear(&mut self.room.memory);
        self.clearing = if budget > 0 { None } else { Some(total) };
    }
}

/// Tone, pre-delay and diffusion.
struct Entry {
    cut: [[OnePole; 2]; 2],
    cut_coef: f32,
    wait: [Ring; 2],
    diffusers: [Diffuser; DIFFUSERS.len()],
}

struct Diffuser {
    left: Ring,
    right: Ring,
    strength: f32,
}

impl Entry {
    fn new(sample_rate: f32) -> Self {
        let ring = |ms: f32| Ring::new(next_prime((ms * 0.001 * sample_rate) as usize));
        Self {
            cut: Default::default(),
            cut_coef: OnePole::coef(sample_rate, 215.0),
            wait: [ring(PRE_DELAY_MS), ring(PRE_DELAY_MS)],
            diffusers: DIFFUSERS.map(|(l, r, strength)| Diffuser {
                left: ring(l),
                right: ring(r),
                strength,
            }),
        }
    }

    #[inline]
    fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let mut x = [l, r];
        for ((x, cut), wait) in x.iter_mut().zip(&mut self.cut).zip(&mut self.wait) {
            let once = cut[0].high(*x, self.cut_coef);
            *x = wait.swap(flush(cut[1].high(once, self.cut_coef)));
        }
        let [mut l, mut r] = x;
        for (i, d) in self.diffusers.iter_mut().enumerate() {
            l = d.left.diffuse(l, d.strength);
            r = d.right.diffuse(r, d.strength);
            if i >= BLEND_FROM {
                (l, r) = ((l - r) * FRAC_1_SQRT_2, (l + r) * FRAC_1_SQRT_2);
            }
        }
        (l, r)
    }
}

/// Echoes at random times with random signs, louder first. Their number is what matters: each comes
/// out of the diffusers as a small cloud already, and the clouds overlap.
struct Spray {
    /// Both inputs, each a power of two long.
    memory: [Box<[f32]>; 2],
    mask: usize,
    at: usize,
    /// Per ear: delay in frames, which input, and level.
    echoes: [[(usize, usize, f32); SPRAY]; 2],
}

impl Spray {
    fn new(sample_rate: f32) -> Self {
        let mut dice = 0x2F6E_2B1Du32;
        let mut unit = || {
            dice ^= dice << 13;
            dice ^= dice >> 17;
            dice ^= dice << 5;
            dice as f32 / u32::MAX as f32
        };
        let echoes = [0, 1].map(|ear: usize| {
            std::array::from_fn(|i| {
                // One echo somewhere in each of equally long stretches.
                let part = (i as f32 + unit()) / SPRAY as f32;
                let delay = (part * SPRAY_MS * 0.001 * sample_rate) as usize;
                // Mostly the near side, some from across.
                let input = if i % 3 == 2 { 1 - ear } else { ear };
                let sign = if unit() < 0.5 { -1.0 } else { 1.0 };
                // Hands over to the network, which takes this long to fill up.
                let level = (1.0 - part * part) * (0.8 + 0.4 * unit());
                (delay, input, sign * level * SPRAY_LEVEL)
            })
        });
        let slots = ((SPRAY_MS * 0.001 * sample_rate) as usize + PART + 1).next_power_of_two();
        Self {
            memory: [(); 2].map(|_| vec![0.0; slots].into_boxed_slice()),
            mask: slots - 1,
            at: 0,
            echoes,
        }
    }

    fn play(&mut self, input: [&[f32]; 2], out: &mut [[f32; PART]; 2]) {
        let n = input[0].len();
        for (memory, x) in self.memory.iter_mut().zip(input) {
            for (i, x) in x.iter().enumerate() {
                memory[(self.at + i) & self.mask] = *x;
            }
        }
        for (out, echoes) in out.iter_mut().zip(&self.echoes) {
            for (delay, input, level) in echoes {
                let from = self.at.wrapping_sub(*delay);
                add_echo(&mut out[..n], &self.memory[*input & 1], from, *level);
            }
        }
        self.at = (self.at + n) & self.mask;
    }
}

/// A fixed whole-sample delay.
struct Ring {
    buf: Box<[f32]>,
    at: usize,
}

impl Ring {
    fn new(delay: usize) -> Self {
        Self {
            buf: vec![0.0; delay.max(1)].into_boxed_slice(),
            at: 0,
        }
    }
    #[inline]
    fn swap(&mut self, x: f32) -> f32 {
        let old = std::mem::replace(&mut self.buf[self.at], x);
        self.at += 1;
        if self.at == self.buf.len() {
            self.at = 0;
        }
        old
    }
    /// All-pass: spreads a click into a cloud without colouring it.
    #[inline]
    fn diffuse(&mut self, x: f32, strength: f32) -> f32 {
        let old = self.buf[self.at];
        let new = flush(x - strength * old);
        self.swap(new);
        old + strength * new
    }
}

/// The feedback network.
struct Room {
    /// All lines side by side: sample `t` of line `i` is at `(t & mask) * LINES + i`.
    memory: Box<[f32]>,
    mask: usize,
    at: usize,
    length: [f32; LINES],
    longest: usize,
    /// Second place at which each line is heard, in whole samples.
    halfway: [usize; LINES],
    /// The diffusers inside the loops, laid out like `memory`.
    wash: Box<[f32]>,
    wash_mask: usize,
    wash_length: [usize; LINES],
    /// Loop gain per line, already scaled for the matrix.
    gain: [f32; LINES],
    /// Treble damping per line, and its state.
    damp: [f32; LINES],
    state: [f32; LINES],
    /// Share of the bass taken away per pass, and the filter that finds it.
    thin: [f32; LINES],
    bass: [f32; LINES],
    bass_coef: f32,
    drift: Drift,
}

impl Room {
    fn new(sample_rate: f32) -> Self {
        let lengths = LENGTH_MS.map(|ms| next_prime((ms * 0.001 * sample_rate) as usize));
        let longest = lengths.into_iter().max().unwrap_or(1);
        let drift = Drift::new(sample_rate);
        let slots = (longest + drift.reach + 8).next_power_of_two();
        let wash_length = WASH_MS.map(|ms| next_prime((ms * 0.001 * sample_rate) as usize));
        let wash_slots = (wash_length.into_iter().max().unwrap_or(1) + 2).next_power_of_two();
        let decay = |secs: f32| -> [f32; LINES] {
            // The diffuser inside makes each loop longer by its own length.
            std::array::from_fn(|i| {
                let loop_length = (lengths[i] + wash_length[i]) as f32;
                10f32.powf(-3.0 * loop_length / (secs * sample_rate))
            })
        };
        let (mid, bright) = (decay(DECAY_SECS), decay(BRIGHT_DECAY_SECS));
        let bass = decay(BASS_DECAY_SECS);
        let turn = (TAU * BRIGHT_HZ / sample_rate).cos();
        Self {
            memory: vec![0.0; slots * LINES].into_boxed_slice(),
            mask: slots - 1,
            at: 0,
            length: lengths.map(|n| n as f32),
            longest,
            halfway: std::array::from_fn(|i| {
                (lengths[i] as f32 * (0.38 + 0.3 * (i as f32 * 0.618_034).fract())) as usize
            }),
            wash: vec![0.0; wash_slots * LINES].into_boxed_slice(),
            wash_mask: wash_slots - 1,
            wash_length,
            // A 16 x 16 Hadamard matrix keeps the energy when scaled by a quarter.
            gain: mid.map(|g| g * 0.25),
            damp: std::array::from_fn(|i| damping(bright[i] / mid[i], turn)),
            state: [0.0; LINES],
            thin: std::array::from_fn(|i| 1.0 - bass[i] / mid[i]),
            bass: [0.0; LINES],
            bass_coef: OnePole::coef(sample_rate, BASS_HZ),
            drift,
        }
    }

    #[inline]
    fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let offset = self.drift.tick();
        let mut x = [0.0; LINES];
        for i in 0..LINES {
            let delay = self.length[i] + offset[i];
            let whole = delay as usize;
            let base = self.at.wrapping_sub(whole);
            let tap = |k: usize| self.memory[(base.wrapping_sub(k) & self.mask) * LINES + i];
            x[i] = cubic(tap(0), tap(1), tap(2), tap(3), delay - whole as f32);
        }

        let mut out = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let row = self.at.wrapping_sub(self.halfway[i]) & self.mask;
            let early = self.memory[row * LINES + i];
            // Sign patterns with nothing in common, so left and right stay unrelated.
            let flip = |bit: usize, x: f32| if (i >> bit) & 1 == 0 { x } else { -x };
            out.0 += 0.8 * flip(0, *v) + 0.6 * flip(2, early);
            out.1 += 0.8 * flip(1, *v) + 0.6 * flip(3, early);
        }

        for i in 0..LINES {
            self.state[i] = flush(self.state[i] + (x[i] - self.state[i]) * self.damp[i]);
            let y = self.state[i];
            self.bass[i] = flush(self.bass[i] + (y - self.bass[i]) * self.bass_coef);
            x[i] = (y - self.bass[i] * self.thin[i]) * self.gain[i];
        }
        hadamard(&mut x);
        self.wash(&mut x);

        self.at = (self.at + 1) & self.mask;
        let row = &mut self.memory[self.at * LINES..][..LINES];
        for (i, (slot, v)) in row.iter_mut().zip(x).enumerate() {
            let input = if i & 1 == 0 { l } else { r };
            *slot = flush(v + if i & 4 == 0 { input } else { -input } * 0.35);
        }
        out
    }

    /// One all-pass diffuser per line.
    #[inline]
    fn wash(&mut self, x: &mut [f32; LINES]) {
        let old: [f32; LINES] = std::array::from_fn(|i| {
            let row = self.at.wrapping_sub(self.wash_length[i]) & self.wash_mask;
            self.wash[row * LINES + i]
        });
        let row = &mut self.wash[(self.at & self.wash_mask) * LINES..][..LINES];
        for i in 0..LINES {
            let new = flush(x[i] - WASH * old[i]);
            row[i] = new;
            x[i] = old[i] + WASH * new;
        }
    }
}

/// Coefficient of a one-pole low-pass that is unity in the bass and `ratio` where `cos(w) = turn`.
fn damping(ratio: f32, turn: f32) -> f32 {
    let q = (ratio as f64).powi(2);
    let b = 1.0 - q * turn as f64;
    let pole = (b - (b * b - (1.0 - q).powi(2)).max(0.0).sqrt()) / (1.0 - q).max(1e-9);
    1.0 - pole.clamp(0.0, 0.99) as f32
}

/// Sixteen slow, unrelated wobbles. Where they are depends on nothing but the number of the frame, not on how
/// much of the time the room was asleep. A track that is rendered alone then meets the same room as in the mix.
struct Drift {
    /// Where each begins and how far it gets in [`CONTROL`] frames, in turns.
    from: [f64; LINES],
    turns: [f64; LINES],
    now: [f32; LINES],
    goal: [f32; LINES],
    step: [f32; LINES],
    /// Frames since the start, heard or not.
    frame: u64,
    /// False when frames went by, so that `now`, `goal` and `step` are out of date.
    aimed: bool,
    depth: f32,
    /// Largest offset in whole samples.
    reach: usize,
}

impl Drift {
    fn new(sample_rate: f32) -> Self {
        let depth = DRIFT_MS * 0.001 * sample_rate;
        Self {
            from: std::array::from_fn(|i| (i as f64 * 0.618_034).fract()),
            turns: std::array::from_fn(|i| {
                let hz = 0.31 + 0.83 * (i as f64 * 0.381_966).fract();
                hz * CONTROL as f64 / f64::from(sample_rate)
            }),
            now: [0.0; LINES],
            goal: [0.0; LINES],
            step: [0.0; LINES],
            frame: 0,
            aimed: false,
            depth,
            reach: depth.ceil() as usize + 1,
        }
    }

    /// Offsets of the lines after `steps` times [`CONTROL`] frames.
    fn after(&self, steps: u64) -> [f32; LINES] {
        std::array::from_fn(|i| {
            let turn = (self.from[i] + self.turns[i] * steps as f64).fract();
            self.depth * (TAU * turn as f32).sin()
        })
    }

    fn pass(&mut self, frames: usize) {
        self.frame += frames as u64;
        self.aimed = false;
    }

    #[inline]
    fn tick(&mut self) -> &[f32; LINES] {
        let into = self.frame % CONTROL as u64;
        if into == 0 || !self.aimed {
            self.aim(into);
        }
        self.frame += 1;
        for (now, step) in self.now.iter_mut().zip(&self.step) {
            *now += step;
        }
        &self.now
    }

    /// Head for the next goal in a straight line, `into` frames of which are over.
    fn aim(&mut self, into: u64) {
        let steps = self.frame / CONTROL as u64;
        let from = if self.aimed {
            self.goal
        } else {
            self.after(steps)
        };
        self.goal = self.after(steps + 1);
        for i in 0..LINES {
            self.step[i] = (self.goal[i] - from[i]) / CONTROL as f32;
            self.now[i] = from[i] + self.step[i] * into as f32;
        }
        self.aimed = true;
    }
}

/// Fast Walsh-Hadamard transform: every output is a signed sum of all inputs.
#[inline]
fn hadamard(x: &mut [f32; LINES]) {
    let mut half = LINES / 2;
    while half > 0 {
        let mut start = 0;
        while start < LINES {
            for i in start..start + half {
                let (a, b) = (x[i], x[i + half]);
                x[i] = a + b;
                x[i + half] = a - b;
            }
            start += 2 * half;
        }
        half /= 2;
    }
}

fn next_prime(from: usize) -> usize {
    let prime = |n: usize| {
        n > 1
            && (2..)
                .take_while(|d| d * d <= n)
                .all(|d| !n.is_multiple_of(d))
    };
    (from.max(2)..).find(|n| prime(*n)).unwrap_or(from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sleep_skips_full_clear_and_reset_stripes_cleanly() {
        let sr = 48_000.0;
        let mut rev = Reverb::new(sr);
        let mut send = vec![0.0f32; 128];
        send[0] = 0.8;
        let (mut l, mut r) = (vec![0.0f32; 128], vec![0.0f32; 128]);
        rev.process_add(&send, &send, &mut l, &mut r);
        assert!(!rev.asleep);

        // Explicit reset fades out and clears delay buffers across callbacks.
        rev.reset();
        let zero = vec![0.0f32; 128];
        for _ in 0..4 {
            l.fill(0.0);
            r.fill(0.0);
            rev.process_add(&zero, &zero, &mut l, &mut r);
        }
        assert!(rev.asleep);
        assert!(rev.clearing.is_some());
        for _ in 0..64 {
            rev.process_add(&zero, &zero, &mut l, &mut r);
            if rev.clearing.is_none() {
                break;
            }
        }
        assert!(rev.clearing.is_none());
        assert!(rev.room.memory.iter().all(|&x| x == 0.0));

        // Immediate wake after reset fade finishes any remaining striped clear.
        rev.process_add(&send, &send, &mut l, &mut r);
        rev.reset();
        for _ in 0..4 {
            rev.process_add(&zero, &zero, &mut l, &mut r);
        }
        assert!(rev.clearing.is_some());
        l.fill(0.0);
        r.fill(0.0);
        rev.process_add(&send, &send, &mut l, &mut r);
        assert!(rev.clearing.is_none());
        assert!(l.iter().all(|x| x.is_finite()));

        // Natural sleep clears only flags/filter state, then wakes cleanly.
        for _ in 0..2_500 {
            rev.process_add(&zero, &zero, &mut l, &mut r);
            if rev.asleep {
                break;
            }
        }
        assert!(rev.asleep);
        assert!(rev.clearing.is_none());
        l.fill(0.0);
        r.fill(0.0);
        rev.process_add(&send, &send, &mut l, &mut r);
        assert!(!rev.asleep);
        assert!(l.iter().all(|x| x.is_finite()));
    }

    /// Tracks are exported one by one, and each wakes the room at another time. Together they only make the
    /// mix again if the room does not care.
    #[test]
    fn a_late_note_meets_the_same_room_whether_it_was_awake_or_not() {
        const SR: f32 = 48_000.0;
        const NOTE: usize = 700;
        // Ten seconds, of which the note is in the last three.
        let blocks = 3_750;
        let play = |early: bool, skip: bool| {
            let mut rev = Reverb::new(SR);
            let mut heard = vec![];
            for block in 0..blocks {
                let mut send = [0.0f32; 128];
                let first = block * 128;
                for (i, x) in send.iter_mut().enumerate() {
                    let at = first + i;
                    let sounds = |from: usize| (from..from + NOTE).contains(&at);
                    if (early && sounds(1_000)) || sounds(336_050) {
                        *x = 0.5 * (at as f32 * 0.07).sin();
                    }
                }
                let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
                // The mixer stops asking altogether once everything has died away.
                if skip && rev.asleep && send.iter().all(|x| *x == 0.0) {
                    rev.pass(128);
                } else {
                    rev.process_add(&send, &send, &mut l, &mut r);
                }
                if first >= 336_000 {
                    heard.extend(l.into_iter().chain(r));
                }
            }
            heard
        };
        let alone = play(false, false);
        assert!(rh_lab::peak(&alone) > 0.01, "it is heard");
        for (early, skip) in [(true, false), (true, true), (false, true)] {
            let other = play(early, skip);
            let left_over: Vec<f32> = alone.iter().zip(&other).map(|(a, b)| a - b).collect();
            let worst = rh_lab::db(rh_lab::peak(&left_over));
            assert!(worst < -100.0, "{worst} dB, early {early}, skip {skip}");
        }
    }

    #[test]
    fn the_drift_only_depends_on_the_frame() {
        let mut awake = Drift::new(48_000.0);
        let offsets: Vec<_> = (0..10_000).map(|_| *awake.tick()).collect();
        for slept in [1, 31, 32, 33, 500, 9_000] {
            let mut drift = Drift::new(48_000.0);
            drift.pass(slept);
            for expected in &offsets[slept..slept + 100] {
                for (a, b) in drift.tick().iter().zip(expected) {
                    assert!((a - b).abs() < 1e-4, "{a} and {b} after {slept}");
                }
            }
        }
        // It moves at all, and never further than the lines have room for.
        let reach = awake.reach as f32;
        assert!(offsets.iter().flatten().all(|x| x.abs() < reach));
        assert!((offsets[0][3] - offsets[9_999][3]).abs() > 0.1);
    }
}
