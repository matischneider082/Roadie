//! A small wooden room: the first echoes off floor, walls and ceiling that tell the ear where an
//! instrument stands.
//!
//! The room is drawn once, in metres, with two places for the left and the right of the instrument
//! and two microphones. Every reflection is a mirror image of the instrument behind a wall: its
//! distance gives the delay, distance and wood give the level, and each bounce takes some treble.
//! Both sides reach both microphones by different ways, so even a mono recording comes out with
//! depth and width. After some 15 ms the echoes are too many to draw, and a short, dense network
//! carries on and dies within a third of a second.

use super::parts::{add_echo, flush, sin_turn, soft, Line, OnePole, Phase, Svf};
use super::smooth::Smooth;
use rh_model::SpaceKind;
use std::f32::consts::FRAC_1_SQRT_2;

type Place = [f32; 3];

/// Metres: across, away from the listener, up.
const SIZE: Place = [4.7, 5.6, 2.7];
const SOURCES: [Place; 2] = [[1.62, 3.75, 0.92], [2.71, 3.93, 1.04]];
const MICS: [Place; 2] = [[2.02, 1.71, 1.32], [2.43, 1.68, 1.29]];
/// Share that comes back from the two walls in each direction. The floor has a rug.
const ECHOING: [[f32; 2]; 3] = [[0.80, 0.76], [0.66, 0.82], [0.68, 0.78]];
const METRES_PER_SEC: f32 = 343.0;

/// Bounces that are drawn one by one, and how many of the loudest are kept per path.
const BOUNCES: usize = 3;
const PER_PATH: usize = 14;
/// What wood and air leave of the treble after the first, second and third bounce, in hertz.
const DULL_HZ: [f32; BOUNCES] = [8_500.0, 6_000.0, 3_800.0];

/// The late network: lengths in milliseconds and seconds to fall by 60 dB.
const LINES: usize = 4;
const LINE_MS: [f32; LINES] = [9.67, 12.13, 15.31, 19.07];
const LATE_SECS: f32 = 0.34;
const LATE_HZ: f32 = 3_200.0;
/// Level of the late part against the drawn echoes.
const LATE_SHARE: f32 = 0.62;

/// Frames worked on at once.
const PART: usize = 64;

#[derive(Clone, Copy, Debug, Default)]
struct Echo {
    delay: usize,
    gain: f32,
}

pub struct Room {
    // Keep room reflections and the Space return independently adjustable.
    depth: Smooth,
    local: bool,
    wet: Smooth,
    dry: Smooth,
    /// Whether new sound comes in, and how much of it just now. What is in the room rings out.
    fed: bool,
    feed: f32,
    feed_step: f32,
    /// Frames until the room is empty, once nothing comes in any more.
    left: usize,
    tail: usize,
    /// Both inputs, each a power of two long.
    memory: [Box<[f32]>; 2],
    mask: usize,
    at: usize,
    /// `echoes[ear][source][bounces - 1]`, each a slice of `drawn`.
    drawn: Box<[Echo]>,
    ranges: [[[(usize, usize); BOUNCES]; 2]; 2],
    dull: [[OnePole; BOUNCES]; 2],
    dull_coef: [f32; BOUNCES],
    floor: [OnePole; 2],
    floor_coef: f32,
    late: Late,
}

impl Room {
    /// `amount` is 0..=1. At 0 there is nothing to build.
    pub fn new(sample_rate: f32, amount: f32) -> Option<Self> {
        Self::with_kind(sample_rate, amount, SpaceKind::Studio, false)
    }

    /// A pre-amp send must return locally so the amplifier can colour its tail.
    pub fn with_kind(sample_rate: f32, amount: f32, kind: SpaceKind, pre: bool) -> Option<Self> {
        // Only the stock post-amp studio shares the mixer's chamber.
        let local = pre || kind != SpaceKind::Studio;
        let amount = amount.clamp(0.0, 1.0);
        if amount == 0.0 && !local {
            return None;
        }
        // Draw early paths off-thread so processing only follows prepared taps.
        let mut drawn = Vec::new();
        let mut ranges = [[[(0, 0); BOUNCES]; 2]; 2];
        for (ear, by_source) in ranges.iter_mut().enumerate() {
            for (source, by_bounce) in by_source.iter_mut().enumerate() {
                let path = draw(sample_rate, SOURCES[source], MICS[ear]);
                for (bounce, range) in by_bounce.iter_mut().enumerate() {
                    let from = drawn.len();
                    drawn.extend(path.iter().filter(|e| e.0 == bounce + 1).map(|e| e.1));
                    *range = (from, drawn.len());
                }
            }
        }
        // Echoes of one side add up like noise; scale them so that they equal the dry sound.
        let power: f32 = drawn.iter().map(|e| e.gain * e.gain).sum::<f32>() / 2.0;
        let scale = 1.0 / power.sqrt().max(1e-6);
        drawn.iter_mut().for_each(|e| e.gain *= scale);
        let longest = drawn.iter().map(|e| e.delay).max().unwrap_or(0);
        let slots = (longest + PART + 1).next_power_of_two();
        let tail = (Self::tail_secs(kind, pre) * sample_rate) as usize;
        let mut room = Self {
            local,
            depth: Smooth::new(sample_rate, 0.04, 0.0),
            wet: Smooth::new(sample_rate, 0.012, 0.0),
            dry: Smooth::new(sample_rate, 0.006, 1.0),
            fed: true,
            feed: 1.0,
            feed_step: 1.0 / (0.008 * sample_rate),
            left: tail,
            tail,
            memory: [(); 2].map(|_| vec![0.0; slots].into_boxed_slice()),
            mask: slots - 1,
            at: 0,
            drawn: drawn.into_boxed_slice(),
            ranges,
            dull: Default::default(),
            dull_coef: DULL_HZ.map(|hz| OnePole::coef(sample_rate, hz)),
            floor: Default::default(),
            floor_coef: OnePole::coef(sample_rate, 95.0),
            late: Late::new(sample_rate, kind, local),
        };
        room.set(amount, true);
        room.settle();
        Some(room)
    }

    /// Change the amount, or switch it `on` or off. Switched off, the direct sound is untouched and
    /// what is still in the room rings out.
    pub fn set(&mut self, amount: f32, on: bool) {
        // Power-match the direct path to both independent returns.
        let depth = self.depth.target();
        let wet = 0.72 * amount.clamp(0.0, 1.0).powf(0.85);
        self.fed = on && (wet > 0.0 || depth > 0.0);
        if on {
            self.wet.set(wet);
        }
        let dry = if self.fed {
            1.0 / (1.0 + wet * wet + depth * depth).sqrt()
        } else {
            1.0
        };
        self.dry.set(dry);
    }

    /// Set the local tank return without affecting Studio's shared post-amp chamber.
    pub fn space(&mut self, depth: f32, amount: f32, on: bool) {
        if self.local {
            self.depth.set(0.6 * depth.clamp(0.0, 1.0));
        }
        self.set(amount, on);
    }

    /// Bound silent processing by the selected tank's longest audible decay.
    pub fn tail_secs(kind: SpaceKind, pre: bool) -> f32 {
        match kind {
            SpaceKind::Studio if !pre => Self::TAIL_SECS,
            SpaceKind::Spring | SpaceKind::Plate | SpaceKind::Studio => 3.6,
            SpaceKind::Hall | SpaceKind::Shimmer => 7.0,
        }
    }

    /// Come in while something sounds: begin with the direct sound alone.
    pub fn enter(&mut self) {
        self.dry.start_at(1.0);
        self.feed = 0.0;
    }

    /// Finish pending changes at once. Only for use in silence.
    pub fn settle(&mut self) {
        self.depth.snap();
        self.wet.snap();
        self.dry.snap();
        self.feed = self.fed as u8 as f32;
    }

    /// False once it is switched off and empty: it costs nothing then.
    pub fn sounds(&self) -> bool {
        self.fed || self.left > 0
    }

    /// Seconds until the room is silent again.
    pub const TAIL_SECS: f32 = 0.6;

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.sounds() {
            return;
        }
        if self.fed && self.left == 0 {
            // It has been off since its last echo.
            self.clear();
            self.feed = 0.0;
        }
        self.left = if self.fed || self.feed > 0.0 || !self.dry.settled() {
            self.tail
        } else {
            self.left.saturating_sub(l.len())
        };
        for (l, r) in l.chunks_mut(PART).zip(r.chunks_mut(PART)) {
            self.process_part(l, r);
        }
    }

    /// Return each reflection and late field with its own smoothed gain.
    fn process_part(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let step = if self.fed {
            self.feed_step
        } else {
            -self.feed_step
        };
        for (i, (l, r)) in l.iter().zip(r.iter()).enumerate() {
            self.feed = (self.feed + step).clamp(0.0, 1.0);
            let at = (self.at + i) & self.mask;
            self.memory[0][at] = l * self.feed;
            self.memory[1][at] = r * self.feed;
        }
        let mut early = [[0.0; PART]; 2];
        for (ear, out) in early.iter_mut().enumerate() {
            self.ear(ear, &mut out[..n]);
        }
        self.at = (self.at + n) & self.mask;
        for (i, (a, b)) in l.iter_mut().zip(r).enumerate() {
            // Share the late field between near reflections and the longer Space return.
            let depth = self.depth.tick();
            let early = [early[0][i], early[1][i]];
            let late = self.late.tick(early);
            let (wet, dry) = (self.wet.tick(), self.dry.tick());
            for (c, x) in [a, b].into_iter().enumerate() {
                // The room does not boom: what the walls add below the voice only muddies.
                let echo = early[c] + LATE_SHARE * late[c];
                let return_level = if self.local {
                    self.floor[c].high(echo * wet + late[c] * depth, self.floor_coef)
                } else {
                    self.floor[c].high(echo, self.floor_coef) * wet
                };
                *x = (*x + return_level) * dry;
            }
        }
    }

    /// Everything one microphone hears after at least one bounce. The later the bounce, the more
    /// filters it passes on its way out.
    fn ear(&mut self, ear: usize, out: &mut [f32]) {
        for bounce in (0..BOUNCES).rev() {
            for source in 0..2 {
                let (from, to) = self.ranges[ear][source][bounce];
                for e in &self.drawn[from..to] {
                    let from = self.at.wrapping_sub(e.delay);
                    add_echo(out, &self.memory[source], from, e.gain);
                }
            }
            let (filter, coef) = (&mut self.dull[ear][bounce], self.dull_coef[bounce]);
            for x in out.iter_mut() {
                *x = filter.low(*x, coef);
            }
        }
    }

    pub fn clear(&mut self) {
        self.memory.iter_mut().for_each(|m| m.fill(0.0));
        self.dull = Default::default();
        self.floor = Default::default();
        self.late.clear();
    }
}

impl super::swap::Part for Box<Room> {
    /// Render the prepared room while another tank may be fading out.
    fn play(&mut self, l: &mut [f32], r: &mut [f32], _: &[f32]) {
        self.process(l, r);
    }
    /// Amount and bypass can change without throwing away the current tail.
    fn follow(&mut self, other: &Self) -> bool {
        self.late.kind == other.late.kind
    }
    /// Finish silent changes before a new note.
    fn settle(&mut self) {
        self.as_mut().settle();
    }
    /// Remove all tank energy after a kill.
    fn clear(&mut self) {
        self.as_mut().clear();
    }
}

/// The loudest ways from `source` to `mic` that touch a wall, with the number of bounces. Delays
/// count from the arrival of the direct sound.
fn draw(sample_rate: f32, source: Place, mic: Place) -> Vec<(usize, Echo)> {
    let away = |p: Place| -> f32 { (0..3).map(|i| (p[i] - mic[i]).powi(2)).sum::<f32>().sqrt() };
    let direct = away(source);
    let mut ways = Vec::new();
    // Mirror images along one axis: position, number of bounces, and what the walls let through.
    let images = |axis: usize| {
        (-2i32..=2).flat_map(move |n| {
            [0i32, 1].map(move |flip| {
                let x = 2.0 * n as f32 * SIZE[axis]
                    + if flip == 1 {
                        -source[axis]
                    } else {
                        source[axis]
                    };
                let (near, far) = ((n - flip).unsigned_abs(), n.unsigned_abs());
                let kept = ECHOING[axis][0].powi(near as i32) * ECHOING[axis][1].powi(far as i32);
                (x, (near + far) as usize, kept)
            })
        })
    };
    for x in images(0) {
        for y in images(1) {
            for z in images(2) {
                let bounces = x.1 + y.1 + z.1;
                if (1..=BOUNCES).contains(&bounces) {
                    let place = [x.0, y.0, z.0];
                    let far = away(place);
                    // Microphones hear a little less from behind.
                    let facing = 0.7 + 0.3 * (place[1] - mic[1]) / far;
                    let gain = x.2 * y.2 * z.2 * facing * direct / far;
                    let delay = ((far - direct) / METRES_PER_SEC * sample_rate).round() as usize;
                    ways.push((bounces, Echo { delay, gain }));
                }
            }
        }
    }
    ways.sort_by(|a, b| b.1.gain.total_cmp(&a.1.gain));
    ways.truncate(PER_PATH);
    ways
}

/// Four short lines that feed each other: the blur after the drawn echoes.
struct Late {
    kind: SpaceKind,
    lines: [Line; LINES],
    delay: [usize; LINES],
    gain: [f32; LINES],
    dull: [OnePole; LINES],
    dull_coef: f32,
    diffusion: [[f32; 12]; 2],
    phase: Phase,
    rate: f32,
    shift: Option<Line>,
    /// 12th-order Butterworth anti-aliasing filter run only on Shimmer's 2x octave reader input.
    shift_aa: Option<[Svf; 6]>,
}

impl Late {
    /// Tune independent tank lengths, decay time and damping before audio starts.
    fn new(rate: f32, kind: SpaceKind, local: bool) -> Self {
        // Incommensurate lengths spread resonances while the short spring stays metallic.
        let (ms, secs, hz) = match kind {
            SpaceKind::Studio if !local => (LINE_MS, LATE_SECS, LATE_HZ),
            SpaceKind::Studio => ([19.3, 22.1, 27.7, 32.3], 1.6, 4100.0),
            SpaceKind::Spring => ([17.3, 19.7, 31.1, 37.7], 1.8, 4700.0),
            SpaceKind::Plate => ([6.7, 8.9, 11.3, 14.9], 1.85, 9500.0),
            SpaceKind::Hall => ([31.7, 39.3, 49.1, 57.7], 3.8, 3900.0),
            SpaceKind::Shimmer => ([27.1, 35.9, 43.7, 51.1], 4.0, 6500.0),
        };
        // Read before writing, so the newest tap already accounts for one frame.
        let lengths = ms.map(|ms| ((ms * 0.001 * rate) as usize).max(1) | 1);
        Self {
            kind,
            rate,
            phase: Phase::default(),
            lines: lengths.map(|n| Line::new(n + (rate * 0.001) as usize)),
            delay: lengths.map(|n| n - 1),
            gain: lengths.map(|n| 10f32.powf(-3.0 * n as f32 / (secs * rate))),
            dull: Default::default(),
            dull_coef: OnePole::coef(rate, hz),
            diffusion: Default::default(),
            shift: (kind == SpaceKind::Shimmer).then(|| Line::new((rate * 0.04) as usize + 3)),
            shift_aa: (kind == SpaceKind::Shimmer).then(|| {
                // Cutoff at 0.172*fs keeps 7 kHz flat while attenuating >=0.25*fs past 50 dB.
                let fc = rate * 0.172;
                std::array::from_fn(|k| {
                    let theta = ((2 * k + 1) as f32 * std::f32::consts::PI) / 24.0;
                    Svf::new(rate, fc, 0.5 / theta.cos())
                })
            }),
        }
    }

    /// Disperse each attack with all-pass sections, bending spring delay very slightly.
    fn diffuse(&mut self, x: &mut [f32; 2]) {
        // Alternating polarity spreads plate energy across the band.
        let spring = self.kind == SpaceKind::Spring;
        let k = if spring {
            0.83 + 0.012 * sin_turn(self.phase.step(2.1 / self.rate))
        } else {
            0.61
        };
        for (sample, stages) in x.iter_mut().zip(&mut self.diffusion) {
            for (i, z) in stages.iter_mut().enumerate() {
                // A lossless first-order section changes phase without boosting a resonance.
                let a = if spring || i % 2 == 0 { k } else { -k };
                let y = *z - a * *sample;
                *z = flush(*sample + a * y);
                *sample = y;
            }
        }
    }

    /// Mix the four lines with an orthogonal reflection so each pass loses energy.
    #[inline]
    fn tick(&mut self, mut x: [f32; 2]) -> [f32; 2] {
        if matches!(self.kind, SpaceKind::Spring | SpaceKind::Plate) {
            self.diffuse(&mut x);
        }
        // Offset the hall taps in quadrature to avoid a common periodic pitch change.
        let mut v = [0.0; LINES];
        if self.kind == SpaceKind::Hall {
            self.phase.step(0.43 / self.rate);
        }
        for (i, value) in v.iter_mut().enumerate() {
            // Integer reads keep the original studio response exactly aligned.
            let old = if self.kind == SpaceKind::Hall {
                self.lines[i].read(
                    self.delay[i] as f32
                        + 0.00065 * self.rate * sin_turn(self.phase.0 + i as f32 * 0.25),
                )
            } else {
                self.lines[i].tap(self.delay[i])
            };
            *value = self.dull[i].low(old, self.dull_coef) * self.gain[i];
        }
        if let (Some(line), Some(aa)) = (&mut self.shift, &mut self.shift_aa) {
            // Band-limit before the 2x reader so upper partials cannot fold back into the audible band.
            let filtered = aa
                .iter_mut()
                .fold(v[0], |sample, stage| stage.split(sample).0);
            // Decreasing delay at one sample per sample gives a doubled playback rate.
            let span = self.rate * 0.04;
            line.push(filtered);
            let up = super::grains(self.phase.step(span.recip()), span + 2.0, -span, |d| {
                line.read(d)
            });
            v[0] = 0.68 * v[0] + 0.32 * up;
        }
        // Decorrelate the return before feeding the tank back through the reflection.
        let out = [
            (v[0] + v[1] - v[2] + v[3]) * FRAC_1_SQRT_2,
            (v[0] - v[1] + v[2] + v[3]) * FRAC_1_SQRT_2,
        ];
        let half = 0.5 * (v[0] + v[1] + v[2] + v[3]);
        for (i, line) in self.lines.iter_mut().enumerate() {
            // Bound the pitch-shifted loop even for sustained full-scale input.
            let next = x[i % 2] * 0.5 + v[i] - half;
            line.push(flush(if self.shift.is_some() {
                soft(next)
            } else {
                next
            }));
        }
        out
    }

    /// Empty every delayed path together to prevent an old octave from resurfacing.
    fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        if let Some(shift) = &mut self.shift {
            shift.clear();
        }
        if let Some(aa) = &mut self.shift_aa {
            aa.iter_mut().for_each(Svf::reset);
        }
        self.diffusion = Default::default();
        self.dull = Default::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_lab as lab;
    const SR: f32 = 48_000.0;

    fn answer(amount: f32, l: f32, r: f32) -> (Vec<f32>, Vec<f32>) {
        let (mut a, mut b) = (vec![0.0; 48_000], vec![0.0; 48_000]);
        (a[0], b[0]) = (l, r);
        Room::new(SR, amount).unwrap().process(&mut a, &mut b);
        (a, b)
    }

    #[test]
    fn echoes_come_early_and_are_gone_early() {
        let (l, r) = answer(1.0, 1.0, 1.0);
        let first = l.iter().skip(1).position(|x| x.abs() > 0.02).unwrap() as f32 / 48.0;
        assert!(
            (1.0..7.0).contains(&first),
            "first echo after {first:.1} ms"
        );
        let level = |x: &[f32], from: usize, to: usize| lab::db(lab::rms(&x[from * 48..to * 48]));
        // A third of a second to fall 60 dB, like a furnished living room.
        let fall = level(&l, 30, 60) - level(&l, 180, 210);
        assert!((20.0..45.0).contains(&fall), "{fall:.0} dB in 150 ms");
        assert!(lab::peak(&l[28_800..]) < 1e-5);
        // Left and right are different places.
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
        let (l, r) = (&l[48..], &r[48..]);
        let alike = dot(l, r) / (dot(l, l) * dot(r, r)).sqrt();
        assert!(alike.abs() < 0.45, "sides alike by {alike:.2}");
    }

    #[test]
    fn both_sides_reach_both_ears() {
        let (l, r) = answer(1.0, 1.0, 0.0);
        let power = |x: &[f32]| lab::db(lab::rms(&x[1..14_400]));
        assert!(
            (power(&l) - power(&r)).abs() < 5.0,
            "{} {}",
            power(&l),
            power(&r)
        );
        assert_eq!(r[0], 0.0, "the direct sound stays where it was");
    }

    #[test]
    fn loudness_stays() {
        let mut seed = 7u32;
        let x: Vec<f32> = (0..96_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                seed as i32 as f32 / 2_147_483_648.0 * 0.2
            })
            .collect();
        for amount in [0.1, 0.4, 1.0] {
            let (mut l, mut r) = (x.clone(), x.clone());
            Room::new(SR, amount).unwrap().process(&mut l, &mut r);
            let change = lab::db(lab::rms(&l) / lab::rms(&x));
            assert!(change.abs() < 1.5, "{amount}: {change:.2} dB");
        }
        assert!(Room::new(SR, 0.0).is_none());
    }

    #[test]
    fn switched_off_it_rings_out_and_costs_nothing() {
        let mut room = Room::new(SR, 0.7).unwrap();
        let hum = |i: usize| 0.3 * (i as f32 * 0.05).sin();
        let play = |room: &mut Room, from: usize, blocks: usize| -> Vec<f32> {
            let mut out = Vec::new();
            for block in 0..blocks {
                let mut l: [f32; 64] = std::array::from_fn(|i| hum(from + block * 64 + i));
                let mut r = l;
                room.process(&mut l, &mut r);
                out.extend(l);
            }
            out
        };
        let mut out = play(&mut room, 0, 200);
        room.set(0.7, false);
        out.extend(play(&mut room, 12_800, 600));
        assert!(!room.sounds());
        let past: Vec<f32> = (12_800 + 9_600..51_200).map(|i| out[i] - hum(i)).collect();
        assert!(lab::peak(&past) < 0.02, "the direct sound is back");
        assert_eq!(out[51_199], hum(51_199), "bit for bit");
        room.set(0.7, true);
        out.extend(play(&mut room, 51_200, 200));
        assert!(
            lab::max_step(&out) < 0.03,
            "no click: {}",
            lab::max_step(&out)
        );
    }
}
