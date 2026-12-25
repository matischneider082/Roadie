//! Slowly changing the colour of a recording, partial by partial.
//!
//! A player who holds a note for seconds runs out of breath or bow: by the end some partials are softer
//! than at the beginning. Jumping back in a loop would undo that all at once. So the two ends are
//! compared, and the difference is made up for little by little on the way. The same tool brings
//! neighbouring notes closer to each other.

use crate::audio::Audio;
use std::f32::consts::TAU;

/// Frames looked at together, a power of two: enough to tell the partials of low notes apart.
const LOOK: usize = 4_096;
/// Looks overlap by three quarters.
const HOP: usize = LOOK / 4;
/// Corrections stay below this.
const MOST_DB: f32 = 10.0;
/// Notes borrow less from their neighbours than they give up.
const MOST_LIFT_DB: f32 = 7.0;

/// Make the sound around `end` like the sound around `start`, in a straight line from one to the other.
/// `reach` is how many frames around each are compared, `key` the pitch of the note.
pub fn match_ends(audio: &mut Audio, start: usize, end: usize, reach: usize, key: f32) {
    if end <= start || audio.len() < LOOK {
        return;
    }
    let bin = audio.rate / LOOK as f32;
    // Wide enough to take in one partial whole, and noise by the third of an octave.
    let width = |i: usize| (0.35 * rh_dsp::bank::key_hz(key) / bin).max(0.12 * i as f32);
    let power = |at: usize| smooth(&average(audio, at, reach), width);
    let (first, last) = (power(start), power(end));
    let top = first.iter().copied().fold(0.0, f32::max);
    let change: Vec<f32> = first
        .iter()
        .zip(&last)
        .map(|(a, b)| {
            // Where there is next to nothing, leave it at that.
            let faint = 1e-8 * top;
            let db = 10.0 * ((a + faint) / (b + faint)).max(1e-9).log10();
            db.clamp(-MOST_DB, MOST_DB)
        })
        .collect();
    let along = |middle: i64| (middle - start as i64) as f32 / (end - start) as f32;
    for side in &mut audio.sides {
        // Before the loop nothing changes.
        filter(side, start / HOP * HOP, &change, |at| {
            along(at).clamp(0.0, 1.0)
        });
    }
}

/// A recording of a note, and which recordings it belongs with.
pub struct Note<'a> {
    pub layer: usize,
    pub root: f32,
    pub audio: &'a mut Audio,
}

/// Partials looked at.
const PARTIALS: usize = 48;
/// Highest frequency worth the trouble.
const TOP_HZ: f32 = 11_000.0;
/// Neighbours count for less the further away they are, in keys.
const REACH: f32 = 5.0;

/// Bring neighbouring notes closer in colour, by `amount` 0..=1.
///
/// The body of an instrument answers some notes and not others, and where one recording is played for
/// several keys, the difference to the next one is heard as a patch. Each partial moves towards what
/// the notes around suggest for its frequency.
pub fn even(notes: &mut [Note], amount: f32) {
    let own: Vec<Vec<f32>> = notes.iter().map(|n| partials(n.audio, n.root)).collect();
    let roots: Vec<(usize, f32)> = notes.iter().map(|n| (n.layer, n.root)).collect();
    for (i, note) in notes.iter_mut().enumerate() {
        let hz = rh_dsp::bank::key_hz(note.root);
        let change: Vec<f32> = (0..own[i].len())
            .map(|partial| {
                let at = hz * (partial + 1) as f32;
                let (mut sum, mut weight) = (0.0, 0.0);
                for ((layer, root), other) in roots.iter().zip(&own) {
                    let w = (-((root - note.root) / REACH).powi(2)).exp();
                    if *layer != note.layer || w < 0.02 {
                        continue;
                    }
                    let place = at / rh_dsp::bank::key_hz(*root) - 1.0;
                    if let Some(level) = between(other, place) {
                        sum += w * level;
                        weight += w;
                    }
                }
                let wanted = if weight > 0.0 {
                    sum / weight
                } else {
                    own[i][partial]
                };
                let is = own[i][partial];
                // Raising what is hardly there would raise the breath and the hiss around it.
                let there = ((is + 60.0) / 25.0).clamp(0.0, 1.0);
                (amount * (wanted - is)).clamp(-MOST_DB, MOST_LIFT_DB * there)
            })
            .collect();
        let bin = note.audio.rate / LOOK as f32;
        let last = change.len().saturating_sub(1) as f32;
        let curve: Vec<f32> = (0..=LOOK / 2)
            .map(|b| between(&change, (b as f32 * bin / hz - 1.0).clamp(0.0, last)))
            .map(|c| c.unwrap_or(0.0))
            .collect();
        for side in &mut note.audio.sides {
            filter(side, 0, &curve, |_| 1.0);
        }
    }
}

/// The value at a place between two others. `None` beyond the last.
fn between(x: &[f32], place: f32) -> Option<f32> {
    let place = place.max(0.0);
    let (whole, part) = (place as usize, place.fract());
    let (a, b) = (x.get(whole)?, x.get(whole + 1).or(x.get(whole))?);
    Some(a + (b - a) * part)
}

/// Level of each partial over the steady part of the note, in dB relative to the whole.
fn partials(audio: &Audio, root: f32) -> Vec<f32> {
    let steady = crate::held::steady(audio);
    let half = (steady.end - steady.start) / 2;
    if audio.len() < LOOK {
        return vec![];
    }
    let power = average(audio, steady.start + half, half);
    let hz = rh_dsp::bank::key_hz(root);
    let bin = audio.rate / LOOK as f32;
    let limit = TOP_HZ.min(0.45 * audio.rate);
    let count = ((limit / hz) as usize).clamp(1, PARTIALS);
    let levels: Vec<f32> = (1..=count)
        .map(|n| {
            let near = |place: f32| (place * hz / bin).round() as usize;
            let range = near(n as f32 - 0.35)..=near(n as f32 + 0.35).min(LOOK / 2);
            power[range].iter().sum::<f32>()
        })
        .collect();
    let all: f32 = levels.iter().sum::<f32>().max(1e-20);
    let db = |p: &f32| 10.0 * (p / all).max(1e-7).log10();
    levels.iter().map(db).collect()
}

/// Mean power of each frequency around `at`, over all sides.
fn average(audio: &Audio, at: usize, reach: usize) -> Vec<f32> {
    let from = at.saturating_sub(reach + LOOK / 2);
    let to = (at + reach / 2 + LOOK / 2).min(audio.len());
    let from = from.min(to.saturating_sub(LOOK));
    let mut sum = vec![0.0f32; LOOK / 2 + 1];
    for side in &audio.sides {
        for start in (from..=to - LOOK).step_by(HOP) {
            let (re, im) = look(side, start as i64);
            for (s, (a, b)) in sum.iter_mut().zip(re.iter().zip(&im)) {
                *s += a * a + b * b;
            }
        }
    }
    sum
}

fn smooth(x: &[f32], width: impl Fn(usize) -> f32) -> Vec<f32> {
    let mut sums = vec![0.0f64; x.len() + 1];
    for (i, v) in x.iter().enumerate() {
        sums[i + 1] = sums[i] + *v as f64;
    }
    (0..x.len())
        .map(|i| {
            let half = (0.5 * width(i)).round().max(1.0) as usize;
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(x.len()));
            ((sums[b] - sums[a]) / (b - a) as f64) as f32
        })
        .collect()
}

/// Apply `change`, in dB for each frequency, as far as `share` says for a moment. Leaves alone what
/// comes before `begin`, a multiple of [`HOP`].
fn filter(side: &mut [f32], begin: usize, change: &[f32], share: impl Fn(i64) -> f32) {
    let source = side.to_vec();
    let hop = HOP as i64;
    let first = begin as i64 / hop - (LOOK / HOP) as i64;
    let last = side.len() as i64 / hop;
    let begin = begin.min(side.len());
    side[begin..].fill(0.0);
    for number in first..=last {
        let at = number * hop;
        let share = share(at + LOOK as i64 / 2);
        let (mut re, mut im) = look(&source, at);
        for bin in 0..LOOK {
            // The upper half mirrors the lower one.
            let level = crate::gain(share * change[bin.min(LOOK - bin)]);
            re[bin] *= level;
            im[bin] *= level;
        }
        // Backwards is forwards with the parts exchanged.
        transform(&mut im, &mut re);
        for (i, x) in re.iter().enumerate() {
            let there = at + i as i64;
            if there >= begin as i64 && (there as usize) < side.len() {
                // Squared windows with this overlap add up to 1.5.
                side[there as usize] += x * window(i) / (1.5 * LOOK as f32);
            }
        }
    }
}

fn window(i: usize) -> f32 {
    0.5 - 0.5 * (TAU * i as f32 / LOOK as f32).cos()
}

/// The spectrum of the frames from `at` on; outside the recording there is silence.
fn look(side: &[f32], at: i64) -> (Vec<f32>, Vec<f32>) {
    let sample = |i: usize| {
        let there = usize::try_from(at + i as i64).ok();
        there.and_then(|t| side.get(t)).copied().unwrap_or(0.0)
    };
    let mut re: Vec<f32> = (0..LOOK).map(|i| sample(i) * window(i)).collect();
    let mut im = vec![0.0; LOOK];
    transform(&mut re, &mut im);
    (re, im)
}

/// The fast Fourier transform, in place.
fn transform(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for k in 0..len / 2 {
            let (s, c) = (-TAU * k as f32 / len as f32).sin_cos();
            for i in (k..n).step_by(len) {
                let j = i + len / 2;
                let (tr, ti) = (re[j] * c - im[j] * s, re[j] * s + im[j] * c);
                (re[j], im[j]) = (re[i] - tr, im[i] - ti);
                re[i] += tr;
                im[i] += ti;
            }
        }
        len *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 44_100.0;

    /// Two partials, the second dying away.
    fn fading(rate_db: f32) -> Audio {
        let side = (0..(4.0 * RATE) as usize)
            .map(|i| {
                let t = i as f32 / RATE;
                let second = crate::gain(-rate_db * t);
                0.3 * (TAU * 220.0 * t).sin() + 0.2 * second * (TAU * 440.0 * t).sin()
            })
            .collect();
        Audio {
            rate: RATE,
            sides: vec![side],
        }
    }
    fn level(audio: &Audio, secs: f32, hz: f32) -> f32 {
        let at = (secs * RATE) as usize;
        rh_lab::level_at(&audio.sides[0][at..at + 8_192], RATE, hz)
    }

    #[test]
    fn a_partial_that_faded_comes_back() {
        let before = fading(2.0);
        let mut audio = before.clone();
        let (start, end) = ((0.8 * RATE) as usize, (3.6 * RATE) as usize);
        match_ends(&mut audio, start, end, 6_000, 57.0);
        assert!((level(&audio, 3.5, 440.0) - level(&audio, 0.7, 440.0)).abs() < 0.7);
        assert!((level(&audio, 3.5, 220.0) - level(&audio, 0.7, 220.0)).abs() < 0.3);
        assert_eq!(audio.sides[0][..30_000], before.sides[0][..30_000]);
        assert!(rh_lab::max_step(&audio.sides[0]) < 1.2 * rh_lab::max_step(&before.sides[0]));
    }

    #[test]
    fn a_note_with_a_hole_in_it_moves_towards_its_neighbours() {
        let note = |key: f32, second: f32| {
            let hz = rh_dsp::bank::key_hz(key);
            let wave = |i: usize| {
                let t = i as f32 / RATE;
                let part = |n: f32, level: f32| level * (TAU * n * hz * t).sin();
                part(1.0, 0.3) + part(2.0, second) + part(3.0, 0.1)
            };
            Audio {
                rate: RATE,
                sides: vec![(0..90_000).map(wave).collect()],
            }
        };
        let mut all = [(55.0, 0.2), (58.0, 0.01), (61.0, 0.2)].map(|(k, s)| (k, note(k, s)));
        let mut notes: Vec<Note> = all
            .iter_mut()
            .map(|(root, audio)| Note {
                layer: 0,
                root: *root,
                audio,
            })
            .collect();
        even(&mut notes, 0.7);
        let hz = rh_dsp::bank::key_hz(58.0);
        let second = |a: &Audio| level(a, 1.0, 2.0 * hz) - level(a, 1.0, hz);
        // It was 30 dB down, the neighbours are 4 dB down.
        let now = second(&all[1].1);
        assert!((-27.0..-20.0).contains(&now), "{now}");
        assert!(rh_lab::finite(&all[1].1.sides[0]));
    }

    #[test]
    fn what_is_even_stays_as_it_is() {
        let before = fading(0.0);
        let mut audio = before.clone();
        match_ends(&mut audio, 40_000, 150_000, 6_000, 57.0);
        let apart = audio.sides[0].iter().zip(&before.sides[0]);
        // The last look has no neighbours to add up with.
        let apart = apart.take(170_000).map(|(a, b)| (a - b).abs());
        let most = apart.fold(0.0, f32::max);
        assert!(most < 0.01, "{most}");
    }
}
