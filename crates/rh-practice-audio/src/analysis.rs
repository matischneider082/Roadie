use crate::{sample, Audio, MAX_SECONDS};
use rustfft::{num_complex::Complex32, FftPlanner};
use std::f32::consts::TAU;

const RATE: usize = 11_025;
const WINDOW: usize = 2048;
const HOP: usize = 256;
const FRAME_SECONDS: f64 = HOP as f64 / RATE as f64;
const BANDS: usize = 24;
const DEFAULT_BPM: f32 = 120.0;
const LOWEST_KEY: u8 = 36;
const HIGHEST_KEY: u8 = 89;
const MAX_KEYS: usize = 5;

#[derive(Clone, Debug)]
pub struct Analysis {
    pub bpm: f32,
    /// Position of the first beat in seconds.
    pub offset: f64,
    /// Empty for silence and recordings with no sufficiently stable pitch.
    pub notes: Vec<Estimate>,
}

#[derive(Clone, Copy, Debug)]
pub struct Estimate {
    pub time: f64,
    pub duration: f64,
    pub key: u8,
    /// Strength and stability of the estimate, from 0 to 1.
    pub confidence: f32,
}

/// Estimate a beat grid and stable dominant pitches. The audio stays untouched.
pub fn analyse(audio: &Audio) -> Analysis {
    let mut result = Analysis {
        bpm: DEFAULT_BPM,
        offset: 0.0,
        notes: Vec::new(),
    };
    if !(8_000..=192_000).contains(&audio.rate) || audio.samples.is_empty() {
        return result;
    }
    let mono = resample(audio);
    let mut fft = FftPlanner::new();
    let plan = fft.plan_fft_forward(WINDOW);
    let mut scratch = vec![Complex32::default(); plan.get_inplace_scratch_len()];
    let mut spectrum = vec![Complex32::default(); WINDOW];
    let mut power = [0.0; WINDOW / 2];
    let window: [f32; WINDOW] =
        std::array::from_fn(|i| 0.5 - 0.5 * (TAU * i as f32 / (WINDOW - 1) as f32).cos());
    let bands: [usize; WINDOW / 2] =
        std::array::from_fn(|i| (4.0 * (i as f32 / 3.0).max(1.0).log2() + 0.5) as usize);
    let mut previous = [0.0; BANDS];
    let mut flux = Vec::with_capacity(mono.len().div_ceil(HOP));
    let mut attacks = Vec::new();
    let mut tracked = [None; 128];
    let mut peaks = Vec::with_capacity(WINDOW / 4);
    let mut first_sound = None;
    let mut sum = 0.0;
    for (frame, at) in (0..mono.len()).step_by(HOP).enumerate() {
        // Centre the window around the time being analysed, padding before and after the recording.
        spectrum.fill(Complex32::default());
        let start = at.saturating_sub(WINDOW / 2);
        let end = (at + WINDOW / 2).min(mono.len());
        let skip = (WINDOW / 2).saturating_sub(at);
        for ((out, window), value) in spectrum[skip..]
            .iter_mut()
            .zip(&window[skip..])
            .zip(&mono[start..end])
        {
            out.re = *value * window;
        }
        plan.process_with_scratch(&mut spectrum, &mut scratch);
        let mut energy = [0.0; BANDS];
        for ((p, value), band) in power.iter_mut().zip(&spectrum).zip(&bands) {
            *p = value.norm_sqr();
            if let Some(energy) = energy.get_mut(*band) {
                *energy += *p;
            }
        }
        let rms = mono[at..(at + HOP).min(mono.len())]
            .iter()
            .map(|x| x * x)
            .sum::<f32>()
            / HOP as f32;
        let novelty = energy
            .iter_mut()
            .zip(&mut previous)
            .map(|(new, old)| {
                *new = (1.0 + new.sqrt() * 0.18).ln();
                let gain = (*new - *old).max(0.0);
                *old = *new;
                gain
            })
            .sum::<f32>();
        sum += novelty;
        flux.push(novelty);
        let first = rms > 0.000_012 && first_sound.is_none();
        if first {
            first_sound = Some(at as f64 / RATE as f64);
        }
        if rms > 0.000_006 {
            pitches(&power, &mut peaks);
        } else {
            peaks.clear();
        }
        track(&mut tracked, &peaks, frame, &mut result.notes);
    }
    track(&mut tracked, &[], flux.len(), &mut result.notes);
    for note in &mut result.notes {
        note.duration = note
            .duration
            .min(mono.len() as f64 / RATE as f64 - note.time);
    }
    result
        .notes
        .sort_by(|a, b| a.time.total_cmp(&b.time).then_with(|| a.key.cmp(&b.key)));
    let Some(first) = first_sound else {
        return result;
    };
    result.offset = first;
    find_attacks(&flux, sum, &mut attacks);
    if let Some((bpm, offset)) = tempo(&flux, &attacks) {
        result.bpm = bpm;
        // Avoid inventing an upbeat before the first measured sound.
        result.offset = offset.max(first - FRAME_SECONDS);
    }
    result
}

fn resample(audio: &Audio) -> Vec<f32> {
    let limit = audio.samples.len().min(audio.rate as usize * MAX_SECONDS);
    let out_len = ((limit as u64 * RATE as u64) / u64::from(audio.rate)).max(1) as usize;
    let stride = f64::from(audio.rate) / RATE as f64;
    (0..out_len)
        .map(|i| {
            let start = i as f64 * stride;
            let at = start.floor() as usize;
            if stride <= 1.0 {
                let a = sample(audio.samples[at.min(limit - 1)]);
                let b = sample(audio.samples[(at + 1).min(limit - 1)]);
                return a + (b - a) * (start - at as f64) as f32;
            }
            let end = start + stride;
            let mut area = 0.0;
            for (j, value) in audio.samples[at..(end.ceil() as usize).min(limit)]
                .iter()
                .enumerate()
            {
                let left = (at + j) as f64;
                let weight = (end.min(left + 1.0) - start.max(left)) as f32;
                area += sample(*value) * weight;
            }
            area / stride as f32
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Peak {
    hz: f32,
    power: f32,
    key: u8,
    confidence: f32,
}

/// Extract narrow peaks and discount harmonics of lower, already visible fundamentals.
/// The concentration gate rejects broadband attacks rather than assigning them arbitrary MIDI pitches.
fn pitches(power: &[f32], peaks: &mut Vec<Peak>) {
    peaks.clear();
    let highest = 1_650 * WINDOW / RATE;
    let total: f32 = power[10..].iter().sum();
    let strongest = power[10..highest].iter().copied().fold(0.0, f32::max);
    let threshold = (strongest * 0.027).max(total * 0.025).max(0.002);
    for bin in 11..highest {
        let (a, b, c) = (power[bin - 1], power[bin], power[bin + 1]);
        if b <= threshold || b <= a || b <= c {
            continue;
        }
        let (a, b, c) = (a.max(1e-12).ln(), b.ln(), c.max(1e-12).ln());
        let correction = (0.5 * (a - c) / (a - 2.0 * b + c)).clamp(-0.5, 0.5);
        let hz = (bin as f32 + correction) * RATE as f32 / WINDOW as f32;
        let key = 69.0 + 12.0 * (hz / 440.0).log2();
        let near = key.round();
        if !(f32::from(LOWEST_KEY)..=f32::from(HIGHEST_KEY)).contains(&near)
            || (key - near).abs() > 0.46
        {
            continue;
        }
        let energy = power[bin - 1] + power[bin] + power[bin + 1];
        let concentration = energy / total.max(f32::MIN_POSITIVE);
        if concentration < 0.045 {
            continue;
        }
        if peaks.iter().any(|other| {
            let ratio = hz / other.hz;
            let harmonic = ratio.round();
            (2.0..=12.0).contains(&harmonic)
                && (ratio / harmonic - 1.0).abs() <= 0.016
                && other.power >= energy * 0.18
        }) {
            continue;
        }
        peaks.push(Peak {
            hz,
            power: energy,
            key: near as u8,
            confidence: (0.27 + concentration.sqrt() * 0.65 - (key - near).abs() * 0.18)
                .clamp(0.0, 1.0),
        });
    }
    peaks.sort_unstable_by(|a, b| b.power.total_cmp(&a.power));
    peaks.truncate(MAX_KEYS);
}

#[derive(Clone, Copy)]
struct Held {
    began: usize,
    last: usize,
    count: usize,
    confidence: f32,
}

fn track(held: &mut [Option<Held>; 128], pitches: &[Peak], frame: usize, out: &mut Vec<Estimate>) {
    for peak in pitches {
        let note = held[usize::from(peak.key)].get_or_insert(Held {
            began: frame,
            last: frame,
            count: 0,
            confidence: 0.0,
        });
        note.last = frame;
        note.count += 1;
        note.confidence += peak.confidence;
    }
    for (key, current) in held.iter_mut().enumerate() {
        if let Some(note) = current.filter(|note| note.last < frame) {
            if note.count >= 3 {
                out.push(Estimate {
                    time: note.began as f64 * FRAME_SECONDS,
                    duration: (note.last - note.began + 1) as f64 * FRAME_SECONDS,
                    key: key as u8,
                    confidence: note.confidence / note.count as f32,
                });
            }
            *current = None;
        }
    }
}

fn find_attacks(flux: &[f32], sum: f32, attacks: &mut Vec<(usize, f32)>) {
    let mean = sum / flux.len().max(1) as f32;
    for (i, value) in flux.iter().copied().enumerate() {
        let local = &flux[i.saturating_sub(3)..(i + 4).min(flux.len())];
        let around = &flux[i.saturating_sub(10)..(i + 11).min(flux.len())];
        let floor = around.iter().sum::<f32>() / around.len() as f32;
        if value > 0.25f32.max(mean * 1.4).max(floor * 1.3) && local.iter().all(|p| *p <= value) {
            attacks.push((i, value));
        }
    }
}

fn tempo(flux: &[f32], attacks: &[(usize, f32)]) -> Option<(f32, f64)> {
    if attacks.len() < 4 {
        return None;
    }
    let min_lag = (60.0 / (198.0 * FRAME_SECONDS)).round() as usize;
    let max_lag = (60.0 / (58.0 * FRAME_SECONDS)).round() as usize;
    let mut impulses = vec![0.0f32; flux.len()];
    for &(at, power) in attacks {
        impulses[at] = (1.0 + power).ln();
    }
    let total: f32 = impulses.iter().map(|x| x * x).sum();
    let correlation = |lag: usize| {
        impulses
            .iter()
            .zip(impulses.iter().skip(lag))
            .map(|(a, b)| a * b)
            .sum::<f32>()
            / total
    };
    let mut winner = (0.0, 0);
    for lag in min_lag..=max_lag {
        // Adjacent lag peaks share their weight for a beat between frames.
        let strength = correlation(lag) + 0.6 * (correlation(lag - 1) + correlation(lag + 1));
        let bpm = 60.0 / (lag as f32 * FRAME_SECONDS as f32);
        let preference = 1.0 - 0.16 * (bpm / 110.0).log2().abs();
        let score = strength * preference;
        if score > winner.0 {
            winner = (score, lag);
        }
    }
    if winner.0 < 0.26 {
        return None;
    }
    let lag = winner.1;
    // Bootstrap from correlation, then refine the interval against observed onsets.
    let period = lag as f64;
    let mut refined = 0.0;
    let mut weight = 0.0;
    for (i, &(first, a)) in attacks.iter().enumerate() {
        for &(next, b) in &attacks[i + 1..] {
            let distance = (next - first) as f64;
            if distance > period * 4.2 {
                break;
            }
            let beats = (distance / period).round();
            if beats >= 1.0 && (distance - beats * period).abs() < 0.13 * period {
                let strength = f64::from(a.min(b).ln_1p()) * beats;
                refined += (distance / beats) * strength;
                weight += strength;
            }
        }
    }
    let period = if weight > 0.0 {
        refined / weight
    } else {
        period
    };
    let search = ((period * 8.0).round() as usize).max(1);
    let first = attacks[0].0 as f64;
    let phase = (0..search)
        .map(|i| {
            let origin = first + period * i as f64 / search as f64;
            let score = attacks
                .iter()
                .map(|&(at, power)| {
                    let relative = (at as f64 - origin) / period;
                    let distance = (relative - relative.round()).abs();
                    f64::from(power.ln_1p()) * (1.0 - distance * 7.0).max(0.0)
                })
                .sum::<f64>();
            (score, origin)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    let mut offset = phase;
    if offset - first > period * 0.75 {
        offset -= period;
    }
    Some((
        (60.0 / (period * FRAME_SECONDS)) as f32,
        (offset * FRAME_SECONDS).max(0.0),
    ))
}
