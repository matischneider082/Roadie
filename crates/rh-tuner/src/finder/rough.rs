//! A first idea of the pitch: how far must a sound be shifted to look like itself again?
//!
//! This is the normalised square difference function of McLeod and Wyvill ("A smarter way to find
//! pitch", 2005). It is 1 where the shifted sound matches perfectly, and it works when the
//! fundamental is weak or missing, which is normal for a low string and a small microphone.

use super::fourier::{Fourier, SIZE};

/// Longest stretch compared, in samples: about 170 ms.
pub const LONGEST: usize = 2048;
/// A stretch must hold this many periods to be sure of one.
pub const PERIODS_NEEDED: f32 = 2.3;
/// The first match that is nearly as good as the best one is the period; later ones repeat it.
const NEARLY: f32 = 0.9;
/// Shifts of about this many samples are long enough to measure a known period.
const STEADY_SHIFT: f32 = 220.0;
/// Matches kept per stretch.
const MOST: usize = 24;

/// One shift at which the sound matches itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Match {
    /// In samples, with fractions.
    pub period: f32,
    /// How well it matches, 1 being perfectly.
    pub clarity: f32,
}

pub struct Rough {
    fourier: Fourier,
    re: Box<[f32]>,
    im: Box<[f32]>,
    /// Sum of squares of the first `i` samples.
    energy: Box<[f64]>,
    /// The curve, one value per shift.
    curve: Box<[f32]>,
    matches: [Match; MOST],
    found: usize,
}

impl Rough {
    pub fn new() -> Self {
        Self {
            fourier: Fourier::new(),
            re: vec![0.0; SIZE].into(),
            im: vec![0.0; SIZE].into(),
            energy: vec![0.0; LONGEST + 1].into(),
            curve: vec![0.0; LONGEST].into(),
            matches: [Match::default(); MOST],
            found: 0,
        }
    }

    /// Look at the newest samples of `sound` for periods between `shortest` and `longest` samples.
    pub fn listen(&mut self, sound: &[f32], shortest: f32, longest: f32) {
        self.found = 0;
        let sound = &sound[sound.len().saturating_sub(LONGEST)..];
        let shifts = (longest.min(sound.len() as f32 / PERIODS_NEEDED) as usize + 2)
            .min(sound.len().saturating_sub(1));
        if shifts < 4 {
            return;
        }
        self.compare(sound, shifts);
        self.collect(shifts, shortest);
    }

    /// All matches, shortest period first.
    pub fn matches(&self) -> &[Match] {
        &self.matches[..self.found]
    }

    /// The match that is most likely one period.
    pub fn best(&self) -> Option<Match> {
        let top = self.matches().iter().map(|m| m.clarity).fold(0.0, f32::max);
        let first = self.matches().iter().find(|m| m.clarity >= NEARLY * top)?;
        Some(self.sharpen(*first))
    }

    /// The match near the period of a note that is already known. Far less work than [`listen`].
    ///
    /// [`listen`]: Self::listen
    pub fn recheck(&mut self, sound: &[f32], period: f32) -> Option<Match> {
        let sound = &sound[sound.len().saturating_sub(LONGEST)..];
        // Several periods are measured more precisely than one, but not so many that a pitch on
        // the move could be mistaken for one period more or less.
        let room = (sound.len() as f32 / PERIODS_NEEDED).min(STEADY_SHIFT);
        let times = (room / period).floor().clamp(1.0, 6.0);
        let expected = period * times;
        let reach = (0.04 * expected).max(1.0);
        let from = (expected - reach) as usize;
        let to = (expected + reach) as usize + 2;
        if from < 1 || to + 2 > sound.len() {
            return None;
        }
        for shift in from - 1..=to {
            self.curve[shift] = similarity(sound, shift);
        }
        let top = (from..to).max_by(|a, b| self.curve[*a].total_cmp(&self.curve[*b]))?;
        // At the edge there is no hill, only a slope.
        if self.curve[top - 1] > self.curve[top] || self.curve[top + 1] > self.curve[top] {
            return None;
        }
        let hill = self.summit(top);
        Some(Match {
            period: hill.period / times,
            ..hill
        })
    }

    /// Fill `curve` for shifts up to `shifts`.
    fn compare(&mut self, sound: &[f32], shifts: usize) {
        let n = sound.len();
        self.re.fill(0.0);
        self.im.fill(0.0);
        // Hiss says nothing about the pitch, so take the edge off it.
        let at = |i: usize| sound[i.min(n - 1)];
        let mut sum = 0.0;
        self.energy[0] = 0.0;
        for i in 0..n {
            let x = (at(i.saturating_sub(1)) + 2.0 * sound[i] + at(i + 1)) * 0.25;
            self.re[i] = x;
            sum += f64::from(x) * f64::from(x);
            self.energy[i + 1] = sum;
        }
        // The transform of the power spectrum is the autocorrelation.
        self.fourier.run(&mut self.re, &mut self.im);
        for (re, im) in self.re.iter_mut().zip(self.im.iter_mut()) {
            *re = (*re * *re + *im * *im) * (1.0 / SIZE as f32);
            *im = 0.0;
        }
        self.fourier.run(&mut self.re, &mut self.im);
        for shift in 0..=shifts.min(n - 1) {
            let both = self.energy[n - shift] + sum - self.energy[shift];
            self.curve[shift] = if both > 1e-12 {
                (2.0 * f64::from(self.re[shift]) / both) as f32
            } else {
                0.0
            };
        }
    }

    /// The top of every hill above zero, except the one at no shift at all.
    fn collect(&mut self, shifts: usize, shortest: f32) {
        let mut i = 1;
        while i < shifts && self.curve[i] > 0.0 {
            i += 1;
        }
        while i < shifts && self.found < MOST {
            while i < shifts && self.curve[i] <= 0.0 {
                i += 1;
            }
            let start = i;
            while i < shifts && self.curve[i] > 0.0 {
                i += 1;
            }
            let top = (start..i).max_by(|a, b| self.curve[*a].total_cmp(&self.curve[*b]));
            let Some(top) = top.filter(|top| *top >= 1 && *top + 1 < shifts) else {
                continue;
            };
            let hill = self.summit(top);
            if hill.period >= shortest && hill.clarity > 0.3 {
                self.matches[self.found] = hill;
                self.found += 1;
            }
        }
    }

    /// Where a parabola through the three highest points peaks.
    fn summit(&self, top: usize) -> Match {
        let (a, b, c) = (self.curve[top - 1], self.curve[top], self.curve[top + 1]);
        let bend = a - 2.0 * b + c;
        let shift = if bend < -1e-9 {
            (0.5 * (a - c) / bend).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        Match {
            period: top as f32 + shift,
            clarity: (b - 0.25 * (a - c) * shift).min(1.0),
        }
    }

    /// Measure a short period more precisely by looking at where it comes round for the second,
    /// fourth, eighth time.
    fn sharpen(&self, first: Match) -> Match {
        let mut period = first.period;
        let mut times = 2.0;
        loop {
            let expected = period * times;
            // Being off by a quarter of a period would mean counting wrong.
            let reach = (0.25 * period).min(2.0 + 0.02 * expected);
            let (from, to) = (expected - reach, expected + reach);
            let later = self
                .matches()
                .iter()
                .find(|m| (from..=to).contains(&m.period));
            let Some(later) = later.filter(|m| m.clarity > 0.8 * first.clarity) else {
                break;
            };
            period = later.period / times;
            times *= 2.0;
        }
        Match { period, ..first }
    }
}

/// One point of the curve, worked out directly.
fn similarity(sound: &[f32], shift: usize) -> f32 {
    let (now, later) = (&sound[..sound.len() - shift], &sound[shift..]);
    let (mut product, mut both) = ([0.0f32; 8], [0.0f32; 8]);
    let (now, later) = (now.as_chunks::<8>().0, later.as_chunks::<8>().0);
    for (a, b) in now.iter().zip(later) {
        for i in 0..8 {
            product[i] += a[i] * b[i];
            both[i] += a[i] * a[i] + b[i] * b[i];
        }
    }
    let both: f32 = both.iter().sum();
    if both > 1e-12 {
        2.0 * product.iter().sum::<f32>() / both
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 12_000.0;

    fn sound(hz: f32, partials: &[f32]) -> Vec<f32> {
        (0..LONGEST)
            .map(|i| {
                let t = i as f32 / RATE;
                let partial = |(k, a): (usize, &f32)| {
                    a * (std::f32::consts::TAU * hz * (k + 1) as f32 * t + k as f32).sin()
                };
                partials.iter().enumerate().map(partial).sum()
            })
            .collect()
    }

    fn hear(sound: &[f32]) -> Match {
        let mut rough = Rough::new();
        rough.listen(sound, RATE / 1600.0, RATE / 26.0);
        rough.best().expect("a pitch")
    }

    #[test]
    fn is_within_a_few_cents_over_the_whole_range() {
        for hz in [27.5, 41.2, 82.4, 110.0, 196.0, 329.6, 660.0, 987.8, 1480.0] {
            let heard = RATE / hear(&sound(hz, &[1.0, 0.6, 0.3])).period;
            let cents = 1200.0 * (heard / hz).log2();
            assert!(cents.abs() < 8.0, "{hz}: {cents} cents");
        }
    }

    #[test]
    fn hears_a_note_whose_fundamental_is_missing() {
        let heard = RATE / hear(&sound(82.4, &[0.0, 1.0, 0.7, 0.5, 0.2])).period;
        assert!((heard - 82.4).abs() < 0.5, "{heard}");
    }

    #[test]
    fn a_known_note_is_found_again_until_it_moves_too_far() {
        let mut rough = Rough::new();
        for hz in [41.2, 82.4, 329.6, 1318.5] {
            let sound = sound(hz, &[1.0, 0.6, 0.3]);
            for off in [0.985, 1.0, 1.015] {
                let found = rough.recheck(&sound, RATE / hz * off).expect("still there");
                let cents = 1200.0 * (RATE / found.period / hz).log2();
                assert!(cents.abs() < 5.0, "{hz}: {cents}");
                assert!(found.clarity > 0.97, "{hz}: {}", found.clarity);
            }
            assert_eq!(rough.recheck(&sound, RATE / hz * 1.09), None);
        }
        assert_eq!(rough.recheck(&[0.0; 10], 100.0), None);
    }

    #[test]
    fn silence_and_very_short_sounds_have_no_pitch() {
        let mut rough = Rough::new();
        for sound in [&[0.0; LONGEST][..], &[1.0; 3], &[]] {
            rough.listen(sound, 8.0, 400.0);
            assert_eq!(rough.best(), None);
        }
    }
}
