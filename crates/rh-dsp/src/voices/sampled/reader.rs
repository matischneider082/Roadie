//! Reading a recording at any speed without the haze that careless resampling adds.
//!
//! Between two samples the signal is rebuilt with a windowed sinc, [`TAPS`] samples wide. When the
//! recording runs faster than the output, everything above the output's limit has to go first or it
//! would come back as false tones; so there is one kernel for every semitone of speed-up, each with a
//! lower cut-off.
//!
//! Positions are 32.32 fixed point: exact, and the same whatever the block size.

use crate::samples::Zone;
use std::{f64::consts::PI, sync::OnceLock};

/// Width of the kernel in recorded samples.
const TAPS: usize = 24;
const HALF: usize = TAPS / 2;
/// Steps between two samples; the kernel is interpolated between them.
const PHASES: usize = 256;
/// Speeds up to three octaves have a kernel of their own.
const BANDS: usize = 37;
/// Above the highest kernel speed, fade out so unattenuated frequencies cannot fold back.
const ALIAS_START: f32 = 8.0;
const ALIAS_END: f32 = 16.0;
/// Shape of the Kaiser window: false tones end up about 75 dB down.
const BETA: f64 = 7.4;
/// Cut-off as a share of the sample rate. Slightly below one half, so that images of the very top
/// stay out when a note is played lower than recorded.
const EDGE: f64 = 0.465;

type Row = [f32; TAPS];
type Kernel = [Row; PHASES + 1];

pub struct Kernels(Box<[Kernel]>);

impl Kernels {
    /// Built once and shared. The first call allocates.
    pub fn shared() -> &'static Self {
        static SHARED: OnceLock<Kernels> = OnceLock::new();
        SHARED.get_or_init(|| {
            let window = window();
            Self((0..BANDS).map(|b| kernel(&window, b as f64)).collect())
        })
    }

    /// Which kernel suits `step` recorded samples per output sample.
    fn for_step(step: u64) -> u8 {
        let speed = step as f32 * (1.0 / ONE as f32);
        // A third of a semitone late is inaudible, and saves the top of notes hardly transposed.
        let band = (12.0 * speed.max(1.0).log2() - 0.3).ceil().max(0.0);
        (band as usize).min(BANDS - 1) as u8
    }
}

/// Bessel function I0, for the Kaiser window.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..40 {
        term *= (x / (2.0 * k as f64)).powi(2);
        sum += term;
    }
    sum
}

/// Where a tap lies, in recorded samples from the point wanted.
fn place(phase: usize, tap: usize) -> f64 {
    tap as f64 - (HALF - 1) as f64 - phase as f64 / PHASES as f64
}

fn window() -> Vec<[f64; TAPS]> {
    let height = |phase, tap| {
        let inside = 1.0 - (place(phase, tap) / HALF as f64).powi(2);
        bessel(BETA * inside.max(0.0).sqrt())
    };
    (0..=PHASES)
        .map(|phase| std::array::from_fn(|tap| height(phase, tap)))
        .collect()
}

fn kernel(window: &[[f64; TAPS]], semitones: f64) -> Kernel {
    let edge = EDGE / (semitones / 12.0).exp2();
    let mut kernel = [[0.0; TAPS]; PHASES + 1];
    for (phase, row) in kernel.iter_mut().enumerate() {
        let taps: [f64; TAPS] = std::array::from_fn(|tap| {
            let angle = 2.0 * PI * edge * place(phase, tap);
            let sinc = if angle.abs() < 1e-9 {
                1.0
            } else {
                angle.sin() / angle
            };
            sinc * window[phase][tap]
        });
        // Exactly unity for a steady signal, or the pitch of the phase itself would be audible.
        let sum: f64 = taps.iter().sum();
        *row = taps.map(|t| (t / sum) as f32);
    }
    kernel
}

const ONE: u64 = 1 << 32;

/// A recording being played.
#[derive(Clone, Copy, Default)]
pub struct Reader {
    /// Index into the set's zones.
    pub zone: u32,
    pub on: bool,
    at: u64,
    step: u64,
    /// Added to `step` each frame.
    change: i64,
    kernel: u8,
    /// It has been round the loop at least once.
    turned: bool,
}

/// A straight line from one value to another over a stretch of frames.
#[derive(Clone, Copy, Default)]
pub struct Ramp {
    pub now: f32,
    pub step: f32,
}

impl Reader {
    /// Start `at` seconds into the recording. If that is past the end of a loop, it is where the
    /// loop would have got to.
    pub fn start(index: u32, zone: &Zone, at: f64, step: u64) -> Self {
        let mut it = Self {
            zone: index,
            on: !zone.is_empty(),
            at: (at.max(0.0) * zone.sample_rate as f64 * ONE as f64) as u64,
            step,
            change: 0,
            kernel: Kernels::for_step(step),
            turned: false,
        };
        it.wrap(zone);
        it
    }

    /// Where it is, in recorded frames.
    pub fn frame(&self) -> usize {
        (self.at >> 32) as usize
    }

    pub fn seconds(&self, zone: &Zone) -> f64 {
        self.at as f64 / ONE as f64 / zone.sample_rate as f64
    }

    /// Be at speed `step` in `frames` frames, or at once.
    pub fn head_for(&mut self, step: u64, frames: usize, at_once: bool) {
        if at_once {
            self.step = step;
        }
        self.change = (step as i64 - self.step as i64) / frames as i64;
        self.kernel = Kernels::for_step(self.step.max(step));
    }

    /// True once the loop has been entered.
    pub fn looping(&self, zone: &Zone) -> bool {
        zone.looped
            .is_some_and(|[start, _]| self.turned || self.frame() >= start as usize)
    }

    /// How far to move per output frame to turn `root` into `key`.
    pub fn speed(zone: &Zone, key: f32, sample_rate: f32) -> u64 {
        let ratio =
            ((key - zone.root) as f64 / 12.0).exp2() * zone.sample_rate as f64 / sample_rate as f64;
        // 64 times the speed is far beyond any instrument and keeps the arithmetic safe.
        (ratio.clamp(1e-4, 64.0) * ONE as f64) as u64
    }

    /// Add the next `l.len()` frames to `l` and, for stereo output, `r`.
    pub fn add(&mut self, zone: &Zone, gain: Ramp, l: &mut [f32], r: Option<&mut [f32]>) {
        if !self.on {
            return;
        }
        let n = l.len();
        match (zone.channels, r) {
            (2, Some(r)) => self.run(zone, gain, n, |i, [x, y]| {
                l[i] += x;
                r[i] += y;
            }),
            (2, None) => self.run(zone, gain, n, |i, [x, y]| l[i] += 0.5 * (x + y)),
            (_, Some(r)) => self.run(zone, gain, n, |i, [x]| {
                l[i] += x;
                r[i] += x;
            }),
            (_, None) => self.run(zone, gain, n, |i, [x]| l[i] += x),
        }
    }

    #[inline]
    fn run<const CH: usize>(
        &mut self,
        zone: &Zone,
        mut gain: Ramp,
        frames: usize,
        mut put: impl FnMut(usize, [f32; CH]),
    ) {
        let count = zone.len();
        let sides: [&[i16]; CH] = std::array::from_fn(|side| &zone.frames[side * count..][..count]);
        let kernel = &Kernels::shared().0[self.kernel as usize];
        let ([start, end], loops) = match zone.looped {
            Some([start, end]) => ([start as usize, end as usize], true),
            None => ([0, count], false),
        };
        let round = if loops { end - start } else { 0 };
        let fading = self.kernel == (BANDS - 1) as u8;
        for i in 0..frames {
            let fade = if fading {
                let speed = self.step as f32 * (1.0 / ONE as f32);
                ((ALIAS_END - speed) / (ALIAS_END - ALIAS_START)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if fade > 0.0 {
                let at = self.frame();
                // Past the first round, what comes before the loop's start is the loop's end.
                let low = if self.turned { start } else { 0 };
                let row = blend(kernel, self.at as u32);
                let near = at + 1 < low + HALF || at + HALF >= end;
                let value = sides.map(|side| {
                    let window = side.get((at + 1).wrapping_sub(HALF)..);
                    match window.and_then(|w| w.first_chunk()) {
                        Some(window) if !near => dot(window, &row),
                        _ => dot(&gather(side, at, [low, end, round]), &row),
                    }
                });
                put(i, value.map(|x| x * gain.now * fade));
            }
            gain.now += gain.step;
            self.at += self.step;
            self.step = self.step.wrapping_add_signed(self.change);
            if self.frame() >= end {
                if !loops {
                    self.on = false;
                    return;
                }
                self.wrap(zone);
            }
        }
    }

    fn wrap(&mut self, zone: &Zone) {
        let Some([start, end]) = zone.looped else {
            return;
        };
        let (end, len) = ((end as u64) << 32, ((end - start) as u64) << 32);
        if self.at >= end {
            self.at -= (self.at - end) / len * len + len;
            self.turned = true;
        }
    }
}

/// The samples around `at` where a recording begins, ends or turns. Reading may not go below `low` or
/// past `end`; in a loop, it goes on `round` frames away instead.
#[cold]
fn gather(side: &[i16], at: usize, [low, end, round]: [usize; 3]) -> [i16; TAPS] {
    std::array::from_fn(|tap| {
        let mut frame = at as i64 + tap as i64 - (HALF as i64 - 1);
        if frame >= end as i64 {
            frame -= round as i64;
        } else if low > 0 && frame < low as i64 {
            frame += round as i64;
        }
        let inside = (0..end as i64).contains(&frame);
        if inside {
            side[frame as usize]
        } else {
            0
        }
    })
}

/// The kernel at a position between two samples, given as a fraction of 2^32.
#[inline]
fn blend(kernel: &Kernel, between: u32) -> Row {
    let phase = (between >> 24) as usize;
    let part = (between & 0xFF_FFFF) as f32 * (1.0 / (1 << 24) as f32);
    let (a, b) = (&kernel[phase], &kernel[phase + 1]);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part)
}

/// Four lanes at a time, which compilers turn into SIMD on every target.
#[inline]
fn dot(samples: &[i16; TAPS], row: &Row) -> f32 {
    let mut sum = [0.0f32; 4];
    let samples = samples.as_chunks::<4>().0;
    for (s, c) in samples.iter().zip(row.as_chunks::<4>().0) {
        for lane in 0..4 {
            sum[lane] += s[lane] as f32 * c[lane];
        }
    }
    (sum[0] + sum[1] + sum[2] + sum[3]) * (1.0 / 32768.0)
}

/// Points on one cycle for lining up two recordings.
const CYCLE: usize = 32;

impl Reader {
    /// Move on by less than a cycle, to where this recording's wave looks most like the one of
    /// `other`, so that they do not cancel while one fades into the other. Returns how alike they
    /// are, 0..=1.
    pub fn line_up(&mut self, zone: &Zone, other: &Self, other_zone: &Zone) -> f32 {
        let (mine, period) = self.cycle(zone);
        let (theirs, _) = other.cycle(other_zone);
        let likeness = |shift: usize| -> f32 {
            (0..CYCLE)
                .map(|i| theirs[i] * mine[(i + shift) % CYCLE])
                .sum()
        };
        let power = |wave: &[f32; CYCLE]| wave.iter().map(|x| x * x).sum::<f32>();
        let mut best = (0, f32::MIN);
        for shift in 0..CYCLE {
            let now = likeness(shift);
            if now > best.1 {
                best = (shift, now);
            }
        }
        self.at += (best.0 as f64 / CYCLE as f64 * period * ONE as f64) as u64;
        self.wrap(zone);
        (best.1 / (power(&mine) * power(&theirs)).sqrt().max(1e-9)).clamp(0.0, 1.0)
    }

    /// The next cycle of the wave, coarsely, and its length in frames.
    fn cycle(&self, zone: &Zone) -> ([f32; CYCLE], f64) {
        let period = zone.sample_rate as f64 / crate::bank::key_hz(zone.root) as f64;
        let wide = ((period / CYCLE as f64) as usize).clamp(1, 16);
        let end = zone.looped.map_or(zone.len(), |l| l[1] as usize);
        let mut wave = [0.0f32; CYCLE];
        for (i, point) in wave.iter_mut().enumerate() {
            let from = self.frame() + (i as f64 / CYCLE as f64 * period) as usize;
            let frames = &zone.frames[from.min(end)..end];
            *point = frames.iter().take(wide).map(|x| *x as f32).sum();
        }
        let mean = wave.iter().sum::<f32>() / CYCLE as f32;
        (wave.map(|x| x - mean), period)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Render `frames` of a constant full-scale zone at `semitones` above its root.
    fn peak_at(semitones: f32) -> f32 {
        let len = 4096;
        let zone = Zone {
            keys: [0, 127],
            root: 60.0,
            sample_rate: 48_000.0,
            channels: 1,
            frames: vec![16_384; len].into(),
            looped: Some([0, len as u32]),
            ..Zone::default()
        };
        let step = Reader::speed(&zone, 60.0 + semitones, 48_000.0);
        let mut reader = Reader::start(0, &zone, 0.01, step);
        let mut out = [0.0f32; 128];
        let ramp = Ramp {
            now: 1.0,
            step: 0.0,
        };
        reader.add(&zone, ramp, &mut out, None);
        out.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn fades_out_between_eight_and_sixteen_times_speed() {
        let full = peak_at(36.0);
        let mid = peak_at(12.0 * 12.0f32.log2());
        let muted = peak_at(48.0);
        let beyond = peak_at(60.0);
        assert!(full > 0.4, "8x should stay full: {full}");
        assert!(
            (mid - 0.5 * full).abs() < 0.05,
            "12x should be ~half: {mid} vs {full}"
        );
        assert_eq!(muted, 0.0, "16x should be muted");
        assert_eq!(beyond, 0.0, "above 16x should be muted");
    }
}
