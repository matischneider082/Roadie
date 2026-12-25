//! Making a stretch of a recording repeat without a seam.
//!
//! Two places are looked for where the wave moves in the same way, so that jumping from the later
//! to the earlier one goes unnoticed. The stretch in between is brought to an even level, and the
//! last moments before the jump are blended into what comes before the place it lands on. After
//! that, the samples around both ends are the same.
//!
//! For a held note the ear follows vibrato, bow and breath across the seam, so the two places also have
//! to agree in how level and brightness move around them.

use crate::{audio::Audio, gain, held, shape, spectrum};
use std::f32::consts::PI;

/// A finished loop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loop {
    /// In frames; the end is where it jumps back.
    pub start: u32,
    pub end: u32,
    /// Decibels per second it has to keep falling at, having been evened out.
    pub fall: f32,
    /// How alike the two places were, 0..=1.
    pub likeness: f32,
}

/// Rate at which places are compared at first.
const COARSE_RATE: f32 = 11_000.0;
/// Below this, a loop would be heard as a change of colour.
const ALIKE_ENOUGH: f32 = 0.8;

struct Search {
    /// Frames the loop may use.
    from: usize,
    to: usize,
    shortest: usize,
    longest: usize,
}

/// What a loop in a held note may be like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    /// In seconds.
    pub shortest: f32,
    pub longest: f32,
    /// Longest cross-fade at the seam.
    pub fade: f32,
}

/// Below this a held note cannot be looped even with a long cross-fade.
const HOLD_ENOUGH: f32 = 0.2;
/// Steps in which places are compared by level and brightness.
const GRID_SECS: f32 = 0.01;
/// How far around the seam level and brightness should move alike.
const BEFORE_STEPS: usize = 34;
const AFTER_STEPS: usize = 22;
/// Pairs of places whose waves are compared.
const CANDIDATES: usize = 110;

/// Let a held note go on for ever. Shortens the recording to what is needed. `None` when no good
/// place was found; the recording is then left as it is.
pub fn hold(audio: &mut Audio, key: f32, wish: Wish) -> Option<Loop> {
    let rate = audio.rate;
    let period = rate / rh_dsp::bank::key_hz(key);
    let steady = held::steady(audio);
    let fade = ((wish.fade * rate) as usize).max((3.0 * period) as usize);
    let from = steady.start.max(fade);
    let shortest = (wish.shortest * rate) as usize;
    let room = steady.end.checked_sub(from + shortest)?;
    let longest = ((wish.longest * rate) as usize).min(room + shortest);

    let moves = Moves::new(audio, key);
    let grid = GRID_SECS * rate;
    let cells = |frames: usize| (frames as f32 / grid) as usize;
    let mut found: Vec<Candidate> = vec![];
    // The later the end, the more of the recording gets heard.
    let first_end = (from + shortest).max(steady.end.saturating_sub(longest));
    for end in cells(first_end)..=cells(steady.end) {
        let starts = end.saturating_sub(cells(longest)).max(cells(from))
            ..=end.saturating_sub(cells(shortest));
        for start in starts {
            let apart = moves.apart(start, end);
            let length = (end - start) as f32 / cells(longest).max(1) as f32;
            let late = end as f32 / cells(steady.end).max(1) as f32;
            found.push(Candidate {
                start: (start as f32 * grid) as usize,
                end: (end as f32 * grid) as usize,
                apart,
                worth: 0.2 * length + 0.05 * late,
            });
        }
    }
    found.sort_by(|a, b| b.rough().total_cmp(&a.rough()));
    let mut best: Vec<Candidate> = vec![];
    let near = |a: usize, b: usize| a.abs_diff(b) < (0.035 * rate) as usize;
    for c in found {
        if best.len() == CANDIDATES {
            break;
        }
        if !best
            .iter()
            .any(|b| near(b.start, c.start) && near(b.end, c.end))
        {
            best.push(c);
        }
    }

    // The waves decide, first from averages of a few samples, then to the frame.
    let step = (rate / COARSE_RATE).round().max(1.0) as usize;
    let small: Vec<Vec<f32>> = audio
        .sides
        .iter()
        .map(|s| s.chunks_exact(step).map(|c| c.iter().sum()).collect())
        .collect();
    let reach = ((0.7 * period).max(0.006 * rate) / step as f32).ceil() as usize;
    let mut winner: Option<(f32, usize, usize, usize)> = None;
    for c in &best {
        for part in [1.0, 0.6, 0.35] {
            let fade = ((fade as f32 * part) as usize).max((3.0 * period) as usize);
            let (window, end) = (fade / step, c.end / step);
            let around = c.start / step;
            let starts = around.saturating_sub(reach).max(window)..=around + reach;
            let fits = starts.filter(|s| *s < end && end <= small[0].len());
            let like = |s: usize| alike(&small, s - window, end - window, window);
            let Some(start) = fits.max_by(|a, b| like(*a).total_cmp(&like(*b))) else {
                continue;
            };
            let like = like(start);
            // A long cross-fade hides more, so a short one has to be clearly better.
            let score = like - 0.08 * c.apart + c.worth + 0.12 * part;
            if like > HOLD_ENOUGH && winner.is_none_or(|w| score > w.0) {
                winner = Some((score, start * step, c.end / step * step, fade));
            }
        }
    }
    let (_, start, end, fade) = winner?;
    let exact = |s: usize| alike(&audio.sides, s - fade, end - fade, fade);
    let start = (start.saturating_sub(2 * step).max(fade)..=start + 2 * step)
        .max_by(|a, b| exact(*a).total_cmp(&exact(*b)))?;
    let likeness = exact(start);

    let reach = fade.max((0.15 * rate) as usize);
    spectrum::match_ends(audio, start, end, reach, key);
    blend_long(audio, start, end, fade);
    audio.sides.iter_mut().for_each(|s| s.truncate(end));
    Some(Loop {
        start: start as u32,
        end: end as u32,
        fall: 0.0,
        likeness,
    })
}

struct Candidate {
    start: usize,
    end: usize,
    /// Decibels by which the two places move apart.
    apart: f32,
    /// For being long and late.
    worth: f32,
}

impl Candidate {
    fn rough(&self) -> f32 {
        self.worth - 0.08 * self.apart
    }
}

/// How level and brightness of a recording move, in steps of [`GRID_SECS`].
struct Moves {
    /// Lows and highs, in dB.
    bands: [Vec<f32>; 2],
}

impl Moves {
    fn new(audio: &Audio, key: f32) -> Self {
        let rate = audio.rate;
        let hz = (4.0 * rh_dsp::bank::key_hz(key)).clamp(700.0, 3_500.0);
        let coef = 1.0 - (-2.0 * PI * hz / rate).exp();
        let grid = GRID_SECS * rate;
        // Long enough not to follow the wave itself.
        let window = (0.03 * rate).max(3.0 * rate / rh_dsp::bank::key_hz(key)) as usize;
        let steps = (audio.len() as f32 / grid) as usize;
        let mut power = [vec![0.0f64; audio.len() + 1], vec![0.0f64; audio.len() + 1]];
        for side in &audio.sides {
            let mut low = 0.0;
            for (i, x) in side.iter().enumerate() {
                low += coef * (x - low);
                power[0][i + 1] += (low as f64).powi(2);
                power[1][i + 1] += ((x - low) as f64).powi(2);
            }
        }
        let bands = power.map(|mut sums| {
            for i in 1..sums.len() {
                sums[i] += sums[i - 1];
            }
            (0..steps)
                .map(|s| {
                    let middle = (s as f32 * grid) as usize;
                    let from = middle.saturating_sub(window / 2);
                    let to = (middle + window / 2).min(audio.len());
                    let mean = (sums[to] - sums[from]) / (to - from).max(1) as f64;
                    10.0 * mean.max(1e-14).log10() as f32
                })
                .collect()
        });
        Self { bands }
    }

    /// How differently things move around two places, in dB. A steady difference in level or colour
    /// counts little, because it is made up for.
    fn apart(&self, a: usize, b: usize) -> f32 {
        let after = AFTER_STEPS.min(self.bands[0].len().saturating_sub(b));
        let before = BEFORE_STEPS.min(a);
        let count = (before + after).max(1) as f32;
        let mut means = [0.0f32; 2];
        let mut sum = 0.0;
        for (band, mean) in self.bands.iter().zip(&mut means) {
            let pairs = || band[a - before..a + after].iter().zip(&band[b - before..]);
            *mean = pairs().map(|(x, y)| x - y).sum::<f32>() / count;
            let spread = pairs().map(|(x, y)| (x - y - *mean).powi(2)).sum::<f32>();
            sum += spread / count;
        }
        (0.5 * sum).sqrt() + 0.15 * means[0].abs() + 0.2 * (means[0] - means[1]).abs()
    }
}

/// How alike two places are, over all sides at once, -1..=1.
fn alike(sides: &[Vec<f32>], a: usize, b: usize, window: usize) -> f32 {
    let pairs = sides.iter().map(|s| (&s[a..a + window], &s[b..b + window]));
    correlation(pairs)
}

/// The same for a window of two pieces cut out beforehand.
fn likeness<'a>(x: &'a [Vec<f32>], y: &'a [Vec<f32>], from: usize, window: usize) -> f32 {
    let part = |s: &'a Vec<f32>| &s[from..from + window];
    correlation(x.iter().map(part).zip(y.iter().map(part)))
}

fn correlation<'a>(pairs: impl Iterator<Item = (&'a [f32], &'a [f32])>) -> f32 {
    let (mut both, mut left, mut right) = (0.0f64, 1e-12f64, 1e-12f64);
    for (x, y) in pairs {
        for (p, q) in x.iter().zip(y) {
            let (p, q) = (*p as f64, *q as f64);
            both += p * q;
            left += p * p;
            right += q * q;
        }
    }
    (both / (left * right).sqrt()) as f32
}

/// Where the sound is divided for the cross-fade, in hertz.
const DIVIDES: [f32; 4] = [900.0, 2_200.0, 5_000.0, f32::INFINITY];

/// Fade the last `length` frames before `end` into those before `start`. Over a long fade the waves
/// drift in and out of step, the highs sooner than the lows. So each band is levelled by itself for how
/// the two add up from moment to moment.
fn blend_long(audio: &mut Audio, start: usize, end: usize, length: usize) {
    const KNOTS: usize = 8;
    let part = (length / KNOTS).max(1);
    // Filters need a moment to settle.
    let lead = start.saturating_sub(length).min(3_000);
    let cut = |to: usize| -> Vec<Vec<f32>> {
        let piece = |s: &Vec<f32>| s[to - length - lead..to].to_vec();
        audio.sides.iter().map(piece).collect()
    };
    let (mut new, mut old) = (cut(start), cut(end));
    let mut sum = vec![vec![0.0f32; length]; audio.sides.len()];
    for hz in DIVIDES {
        let below = |sides: &mut Vec<Vec<f32>>| -> Vec<Vec<f32>> {
            let mut take = |s: &mut Vec<f32>| take_lows(s, hz, audio.rate)[lead..].to_vec();
            sides.iter_mut().map(&mut take).collect()
        };
        let (new, old) = (below(&mut new), below(&mut old));
        let like: Vec<f32> = (0..=KNOTS)
            .map(|k| {
                let middle = (k * part).clamp(part, length.max(2 * part) - part);
                let from = middle - part;
                let window = (2 * part).min(length - from);
                likeness(&new, &old, from, window)
            })
            .collect();
        for ((sum, new), old) in sum.iter_mut().zip(&new).zip(&old) {
            for (i, x) in sum.iter_mut().enumerate() {
                let along = (i + 1) as f32 / length as f32;
                let place = along * KNOTS as f32;
                let knot = (place as usize).min(KNOTS - 1);
                let like = like[knot] + (like[knot + 1] - like[knot]) * (place - knot as f32);
                let up = along * along * (3.0 - 2.0 * along);
                let down = 1.0 - up;
                let level = down * down + up * up + 2.0 * like.clamp(-0.2, 1.0) * down * up;
                *x += (old[i] * down + new[i] * up) / level.sqrt();
            }
        }
    }
    for (side, sum) in audio.sides.iter_mut().zip(&sum) {
        side[end - length..end].copy_from_slice(sum);
    }
}

/// Take what lies below `hz` out of `side`. Both together are what was there before.
fn take_lows(side: &mut [f32], hz: f32, rate: f32) -> Vec<f32> {
    if hz > 0.4 * rate {
        return side.iter_mut().map(std::mem::take).collect();
    }
    let coef = 1.0 - (-2.0 * PI * hz / rate).exp();
    let (mut a, mut b) = (0.0, 0.0);
    let mut lows = |x: &mut f32| {
        a += coef * (*x - a);
        b += coef * (a - b);
        *x -= b;
        b
    };
    side.iter_mut().map(&mut lows).collect()
}

/// Let a dying note ring on in a loop from about `at` frames.
pub fn tail(audio: &mut Audio, key: f32, at: usize) -> Option<Loop> {
    let rate = audio.rate;
    let to = at.min(audio.len());
    let search = Search {
        from: to
            .checked_sub((1.6 * rate) as usize)
            .filter(|f| *f > to / 4)
            .unwrap_or(to / 3),
        to,
        shortest: (0.25 * rate) as usize,
        longest: (1.3 * rate) as usize,
    };
    make(audio, key, search)
}

fn make(audio: &mut Audio, key: f32, search: Search) -> Option<Loop> {
    let rate = audio.rate;
    let mono = audio.mono();
    let period = rate / rh_dsp::bank::key_hz(key);
    let window = (3.0 * period).clamp(0.012 * rate, 0.05 * rate) as usize;
    let (start, end, likeness) = places(&mono, rate, window, &search)?;
    if likeness < ALIKE_ENOUGH {
        return None;
    }
    let fall = {
        let step = shape::STEP_SECS * rate;
        // Look further than the loop itself, or slow beating would pass for dying away.
        let wide = (start
            .saturating_sub((0.7 * rate) as usize)
            .max(search.to / 5)) as f32;
        let range = (wide / step) as usize..(end as f32 / step) as usize;
        let levels = shape::levels(audio);
        // Two strings that drift apart can swell for a while. On the whole the note keeps dying, at
        // no less than most of its pace so far, or it would ring for ever.
        let top = levels.iter().copied().fold(f32::MIN, f32::max);
        let now = levels[range.clone()].iter().rev().take(5);
        let lost = top - now.copied().fold(f32::MIN, f32::max);
        let so_far = 0.8 * lost.max(0.0) * rate / end as f32;
        shape::fall(&levels[range]).max(so_far)
    };
    level_out(audio, &mono, start, end, window, fall);
    blend(audio, start, end, likeness, fall);
    audio.sides.iter_mut().for_each(|s| s.truncate(end));
    Some(Loop {
        start: start as u32,
        end: end as u32,
        fall,
        likeness,
    })
}

/// How alike two stretches are, -1..=1, whatever their levels.
fn compare(x: &[f32], a: usize, b: usize, window: usize, step: usize) -> f32 {
    let (mut both, mut left, mut right) = (0.0f64, 1e-12f64, 1e-12f64);
    for i in (0..window).step_by(step) {
        let (p, q) = (x[a + i] as f64, x[b + i] as f64);
        both += p * q;
        left += p * p;
        right += q * q;
    }
    (both / (left * right).sqrt()) as f32
}

/// The best start and end within the search, first coarsely, then to the frame.
fn places(x: &[f32], rate: f32, window: usize, search: &Search) -> Option<(usize, usize, f32)> {
    let step = (rate / COARSE_RATE).round().max(1.0) as usize;
    // Averages of `step` samples, so that treble does not alias into the comparison.
    let small: Vec<f32> = x.chunks_exact(step).map(|c| c.iter().sum()).collect();
    let around = window / step;
    let (from, to) = (search.from / step, (search.to / step).min(small.len()));
    let longest = (search.longest / step).min(to.checked_sub(from + 2 * around)?);
    let shortest = search.shortest / step;
    if shortest >= longest {
        return None;
    }
    let mut best = (0, 0, f32::MIN);
    for i in 0..6 {
        // Several ends, the later the better: more of the recording gets heard.
        let end = to - around - i * (to - from - longest).max(around) / 8;
        for length in shortest..=longest.min(end - from - around) {
            let start = end - length;
            let like = compare(&small, start - around / 2, end - around / 2, around, 1);
            let score = like + 0.04 * length as f32 / longest as f32;
            if score > best.2 {
                best = (start * step, end * step, score);
            }
        }
    }
    let (start, end, _) = best;
    if end == 0 {
        return None;
    }
    let half = window / 2;
    let exact = |start: usize| compare(x, start - half, end - half, window, 1);
    let start = (start.saturating_sub(2 * step).max(half)..=start + 2 * step)
        .filter(|s| s + half < x.len())
        .max_by(|a, b| exact(*a).total_cmp(&exact(*b)))?;
    Some((start, end, exact(start)))
}

/// Undo the dying away from `start` on, and any other difference in level between the two ends.
fn level_out(audio: &mut Audio, mono: &[f32], start: usize, end: usize, window: usize, fall: f32) {
    let rate = audio.rate;
    let around = |at: usize| rh_lab::rms(&mono[at - window / 2..(at + window / 2).min(mono.len())]);
    let length = (end - start) as f32;
    let lost = crate::db(around(start)) - crate::db(around(end));
    let extra = (lost - fall * length / rate).clamp(-6.0, 6.0);
    for side in &mut audio.sides {
        for (i, x) in side[start..].iter_mut().enumerate() {
            let along = i as f32;
            *x *= gain(fall * along / rate + extra * (along / length).min(1.0));
        }
    }
}

/// Fade the last moments before `end` into those before `start`.
fn blend(audio: &mut Audio, start: usize, end: usize, likeness: f32, fall: f32) {
    let rate = audio.rate;
    let length = ((0.12 * rate) as usize).min(start).min((end - start) / 2);
    for side in &mut audio.sides {
        for i in 0..length {
            let new = (i + 1) as f32 / length as f32;
            let new = new * new * (3.0 - 2.0 * new);
            let old = 1.0 - new;
            // Strangers add up to less than twins; keep the level.
            let sum = (old * old + new * new + 2.0 * likeness.clamp(0.0, 1.0) * old * new).sqrt();
            // What comes before the start is still as loud as it was then.
            let level = gain(-fall * (length - i) as f32 / rate);
            let (a, b) = (side[end - length + i], level * side[start - length + i]);
            side[end - length + i] = (a * old + b * new) / sum;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const WISH: Wish = Wish {
        shortest: 0.35,
        longest: 4.0,
        fade: 0.12,
    };

    /// A tone with some life in it: vibrato, breathing, two sides that differ.
    fn alive(key: f32, secs: f32, t60: f32) -> Audio {
        let rate = 44_100.0;
        let hz = rh_dsp::bank::key_hz(key);
        let side = |turn: f32| {
            (0..(secs * rate) as usize)
                .map(|i| {
                    let t = i as f32 / rate;
                    let phase = hz * t + 0.02 * (TAU * 5.0 * t).sin();
                    let wave: f32 = (1..8)
                        .map(|h| (TAU * h as f32 * phase + turn * h as f32).sin() / h as f32)
                        .sum();
                    let breath = 1.0 + 0.1 * (TAU * 0.7 * t + turn).sin();
                    let edges = (t / 0.05).min(1.0) * ((secs - t) / 0.2).min(1.0);
                    0.3 * wave * breath * edges * gain(-60.0 * t / t60)
                })
                .collect()
        };
        Audio {
            rate,
            sides: vec![side(0.0), side(0.8)],
        }
    }

    /// What a player hears: the recording, then the loop again and again.
    fn play(audio: &Audio, it: Loop, secs: f32) -> Vec<f32> {
        let (start, end) = (it.start as usize, it.end as usize);
        (0..(secs * audio.rate) as usize)
            .map(|i| {
                let at = if i < end {
                    i
                } else {
                    start + (i - start) % (end - start)
                };
                let time = i.saturating_sub(start) as f32 / audio.rate;
                audio.sides[0][at] * gain(-it.fall * time)
            })
            .collect()
    }

    fn roughest(x: &[f32]) -> f32 {
        x.windows(4)
            .map(|w| (w[0] - 3.0 * w[1] + 3.0 * w[2] - w[3]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn a_held_note_goes_on_without_a_seam() {
        for key in [43.0, 60.0, 76.0] {
            let original = alive(key, 4.0, 1e9);
            let mut audio = original.clone();
            let it = hold(&mut audio, key, WISH).expect("a loop");
            assert!(it.fall == 0.0 && it.likeness > 0.95, "{it:?}");
            assert_eq!(audio.len(), it.end as usize);
            let x = play(&audio, it, 12.0);
            let natural = roughest(&original.sides[0][10_000..150_000]);
            assert!(roughest(&x[10_000..]) < 1.3 * natural, "key {key}");
            // The level breathes as before and does nothing else.
            let levels: Vec<f32> = x[30_000..]
                .chunks(4_410)
                .map(|c| crate::db(rh_lab::rms(c)))
                .collect();
            let (low, high) = levels
                .iter()
                .fold((99.0f32, -99.0f32), |(a, b), l| (a.min(*l), b.max(*l)));
            assert!(high - low < 3.0, "key {key}: {low} to {high} dB");
        }
    }

    #[test]
    fn a_dying_note_dies_on_at_the_same_pace() {
        let mut audio = alive(48.0, 6.0, 9.0);
        let original = audio.clone();
        let it = tail(&mut audio, 48.0, 100_000).expect("a loop");
        assert!((it.fall - 60.0 / 9.0).abs() < 1.0, "{it:?}");
        assert!(it.end <= 100_000 && it.start > 25_000);
        let x = play(&audio, it, 5.5);
        for at in [20_000, 90_000, 150_000, 200_000, 230_000] {
            let level = |x: &[f32]| crate::db(rh_lab::rms(&x[at..at + 8_000]));
            let off = level(&x) - level(&original.sides[0]);
            // The breathing alone is good for a decibel either way.
            assert!(off.abs() < 3.0, "{off} dB off after {at} frames");
        }
    }

    #[test]
    fn noise_cannot_be_looped_and_stays_as_it_is() {
        let mut seed = 3u32;
        let side: Vec<f32> = (0..150_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / 8_388_608.0 - 1.0
            })
            .collect();
        let mut audio = Audio {
            rate: 44_100.0,
            sides: vec![side],
        };
        let before = audio.clone();
        assert_eq!(hold(&mut audio, 60.0, WISH), None);
        assert_eq!(audio, before);
        let mut short = Audio {
            rate: 44_100.0,
            sides: vec![vec![0.1; 2_000]],
        };
        assert_eq!(hold(&mut short, 60.0, WISH), None);
        assert_eq!(tail(&mut short, 60.0, 2_000), None);
    }
}
