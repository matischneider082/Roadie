//! Hears a sound without ears.
//!
//! [`hear`] plays a short guitar-like phrase through the real instrument code, in memory, and measures it.
//! [`Heard::describe`] and [`compare`] put the numbers into words a language model can work with, and [`level`]
//! makes a new sound as loud as the others.
//!
//! The phrase has four parts, with silence in between:
//!
//! 1. one medium note, held and let go: attack, decay, brightness over time, movement, release;
//! 2. the same note softly, 3. and hard: dynamics;
//! 4. a strummed six-string chord with one string bent by a tone. Bass and lead sounds play a line instead,
//!    drum kits a beat.

use rh_dsp::{voices::live::with_stand_in, Reverb, TrackSound, MAX_BLOCK};
use rh_lab as lab;
use rh_model::{AmpKind, CabKind, Category, Patch};
use serde::{Deserialize, Serialize};
use std::{ops::Range, sync::OnceLock};

mod picture;
mod words;

pub use picture::spectrogram;
pub use words::{audible, compare};

/// Enough for everything that is measured, and quicker than what the speakers get.
const RATE: f32 = 32_000.0;
/// Loudness needs even less.
const LEVEL_RATE: f32 = 24_000.0;
/// Seconds: how long the first note is held, and how long its end is listened to.
const HOLD: f32 = 1.9;
const RELEASE: f32 = 1.1;
const SHORT: f32 = 0.3;
const CHORD: f32 = 1.4;
/// Pause between the parts, enough for the last one to be shut off.
const GAP: f32 = 0.03;
/// What `decay_secs` says of a sound that does not fade.
pub(crate) const FOREVER: f32 = 30.0;
/// Edges of [`Heard::bands`] in hertz.
const BANDS: [f32; 4] = [120.0, 350.0, 1200.0, 5000.0];

/// Measurements of one sound playing [`phrase`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Heard {
    /// LUFS, the unit of loudness meters. Every sound of the app is near the same value.
    pub loudness: f32,
    /// dB; above 0 it would clip.
    pub peak_db: f32,
    /// From the start of a medium note until it is near its loudest.
    pub attack_ms: f32,
    /// Seconds for a held note to fall by 20 dB; 30 when it does not.
    pub decay_secs: f32,
    /// Seconds until a note has faded by 30 dB after letting go, echo and room included.
    pub release_secs: f32,
    /// Hertz: where the middle of the sound lies at the start of a note...
    pub brightness_hz: f32,
    /// ... and a second later.
    pub late_brightness_hz: f32,
    /// dB relative to the whole: below 120 Hz, to 350, to 1200, to 5000, and above.
    pub bands: [f32; 5],
    /// 0..=100, the next four. Share of the sound between 120 and 350 Hz.
    pub warmth: f32,
    /// Breath, hiss and key noise.
    pub noise: f32,
    /// Share of the sound below 120 Hz.
    pub low_end: f32,
    pub width: f32,
    /// Tremolo, panning or beating: how fast, and how many dB up and down. 0 when it is still.
    pub movement_hz: f32,
    pub movement_db: f32,
    /// dB between a soft and a hard note.
    pub dynamics_db: f32,
}

/// The phrase as heard in the app, room included.
pub struct Phrase {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub sample_rate: f32,
    held: Range<usize>,
    /// Where the held note is let go.
    let_go: usize,
    soft: Range<usize>,
    hard: Range<usize>,
    chord: Range<usize>,
}

/// Play the phrase: soft, medium and hard notes, a chord, a bend and a release. Bass and drum sounds get one
/// that suits them.
pub fn phrase(patch: &Patch) -> Phrase {
    let score = Score::of(patch.category);
    let mut player = Player::new(patch, RATE);
    let note = score.note;

    let start = player.at();
    player.play(&[(0.0, Ev::On(note, 84))], HOLD);
    let let_go = player.at();
    player.play(&[(0.0, Ev::Off(note))], RELEASE);
    let held = start..player.at();
    player.hush();

    let soft = player.record(&[(0.0, Ev::On(note, 36))], SHORT);
    player.hush();
    let hard = player.record(&[(0.0, Ev::On(note, 120))], SHORT);
    player.hush();
    let chord = player.record(&score.chord, CHORD);

    Phrase {
        left: player.left,
        right: player.right,
        sample_rate: RATE,
        held,
        let_go,
        soft,
        hard,
        chord,
    }
}

pub fn hear(patch: &Patch) -> Heard {
    measure(&phrase(patch))
}

#[derive(Clone, Copy)]
enum Ev {
    On(u8, u8),
    Off(u8),
    Bend(u8, f32),
}

/// What suits the instrument.
struct Score {
    note: u8,
    chord: Vec<(f32, Ev)>,
}

impl Score {
    fn of(category: Category) -> Self {
        match category {
            // The low strings of the guitar; bass sounds are usually transposed down from there.
            Category::Bass => Self::line(45, &[40, 47, 43, 45]),
            Category::Leads => Self::line(69, &[64, 69, 72, 71]),
            Category::Drums => Self::beat(),
            _ => Self::strum(57, &[40, 47, 52, 56, 59, 64]),
        }
    }

    fn strum(note: u8, keys: &[u8]) -> Self {
        let mut chord: Vec<(f32, Ev)> = keys
            .iter()
            .enumerate()
            .map(|(i, key)| (i as f32 * 0.02, Ev::On(*key, 92 - 2 * i as u8)))
            .collect();
        chord.extend(bend(keys[keys.len() - 1], 0.5));
        chord.extend(keys.iter().map(|key| (1.15, Ev::Off(*key))));
        Self { note, chord }
    }

    fn line(note: u8, keys: &[u8; 4]) -> Self {
        let mut chord = Vec::new();
        for (i, key) in keys.iter().enumerate() {
            let at = i as f32 * 0.25;
            chord.push((at, Ev::On(*key, 90)));
            if i > 0 {
                chord.push((at + 0.03, Ev::Off(keys[i - 1])));
            }
        }
        chord.extend(bend(keys[3], 0.85));
        chord.push((1.25, Ev::Off(keys[3])));
        Self { note, chord }
    }

    fn beat() -> Self {
        let hits = [
            (0.0, 36),
            (0.0, 42),
            (0.25, 42),
            (0.5, 38),
            (0.5, 42),
            (0.75, 46),
            (1.0, 36),
        ];
        Self {
            note: 38,
            chord: hits.map(|(at, key)| (at, Ev::On(key, 96))).to_vec(),
        }
    }
}

/// A whole tone up within a fifth of a second.
fn bend(key: u8, at: f32) -> impl Iterator<Item = (f32, Ev)> {
    (0..=20).map(move |i| (at + i as f32 * 0.01, Ev::Bend(key, i as f32 * 0.1)))
}

struct Player {
    rate: f32,
    sound: TrackSound,
    reverb: Reverb,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl Player {
    fn new(patch: &Patch, rate: f32) -> Self {
        let total = ((HOLD + RELEASE + 2.0 * SHORT + CHORD + 4.0 * GAP) * rate) as usize;
        Self {
            rate,
            // Nobody plugs a guitar in here.
            sound: TrackSound::new(rate, &with_stand_in(patch)),
            reverb: Reverb::new(rate),
            left: Vec::with_capacity(total),
            right: Vec::with_capacity(total),
        }
    }

    fn at(&self) -> usize {
        self.left.len()
    }

    fn record(&mut self, events: &[(f32, Ev)], secs: f32) -> Range<usize> {
        let start = self.at();
        self.play(events, secs);
        start..self.at()
    }

    /// `events` are sorted by time.
    fn play(&mut self, events: &[(f32, Ev)], secs: f32) {
        let mut events = events.iter().peekable();
        for block in 0..(secs * self.rate) as usize / MAX_BLOCK {
            let now = (block * MAX_BLOCK) as f32 / self.rate;
            while let Some((_, ev)) = events.next_if(|(at, _)| *at <= now) {
                match *ev {
                    Ev::On(key, vel) => self.sound.note_on(key as u32, key, vel),
                    Ev::Off(key) => self.sound.note_off(key as u32),
                    Ev::Bend(key, semis) => self.sound.bend(key as u32, semis),
                }
            }
            self.block();
        }
    }

    fn block(&mut self) {
        let [mut l, mut r, mut send_l, mut send_r] = [[0.0f32; MAX_BLOCK]; 4];
        self.sound.render(&mut l, &mut r, &mut send_l, &mut send_r);
        self.reverb.process_add(&send_l, &send_r, &mut l, &mut r);
        self.left.extend(l);
        self.right.extend(r);
    }

    /// Shut everything off, so the parts do not run into each other.
    fn hush(&mut self) {
        self.sound.release_all();
        self.sound.kill();
        self.reverb.reset();
        for _ in 0..(GAP * self.rate) as usize / MAX_BLOCK {
            self.block();
        }
    }
}

impl Phrase {
    fn left(&self, part: &Range<usize>) -> &[f32] {
        &self.left[part.clone()]
    }
    fn right(&self, part: &Range<usize>) -> &[f32] {
        &self.right[part.clone()]
    }
    /// Mean power of both sides in steps of `hop` samples.
    fn envelope(&self, part: &Range<usize>, hop: usize) -> Vec<f32> {
        let (l, r) = (self.left(part), self.right(part));
        l.chunks(hop)
            .zip(r.chunks(hop))
            .map(|(l, r)| (power(l) + power(r)) * 0.5)
            .collect()
    }
    fn mono(&self, part: Range<usize>) -> Vec<f32> {
        let part = part.start.min(self.left.len())..part.end.min(self.left.len());
        self.left(&part)
            .iter()
            .zip(self.right(&part))
            .map(|(l, r)| (l + r) * 0.5)
            .collect()
    }
}

fn power(x: &[f32]) -> f32 {
    x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32
}
fn power_db(p: f32) -> f32 {
    10.0 * p.max(1e-12).log10()
}

/// Measure a phrase that has been played.
pub fn measure(phrase: &Phrase) -> Heard {
    let sr = phrase.sample_rate;
    let shape = NoteShape::of(phrase);
    let start = phrase.held.start + (shape.attack_secs * sr) as usize;
    let early = spectrum(&phrase.mono(start..start + 8192));
    let late_at = (start + sr as usize).min(phrase.let_go - 8192);
    let late = spectrum(&phrase.mono(late_at..late_at + 8192));
    let chord =
        spectrum(&phrase.mono(phrase.chord.start + 4096..phrase.chord.start + 4096 + 32768));
    let bands = band_shares(&chord, sr);
    let strongest = |bins: &[f32]| lab::db(lab::peak(bins));
    let rings_on = strongest(&late) > strongest(&early) - 30.0;
    let (movement_hz, movement_db) = movement(phrase, shape.attack_secs);
    let heard = Heard {
        loudness: lab::loudness(&phrase.left, &phrase.right, sr),
        peak_db: lab::db(lab::peak(&phrase.left).max(lab::peak(&phrase.right))),
        attack_ms: shape.attack_secs * 1000.0,
        decay_secs: shape.decay_secs,
        release_secs: shape.release_secs,
        brightness_hz: centre(&early, sr),
        late_brightness_hz: centre(&late, sr),
        bands: bands.map(|share| power_db(share).max(-60.0)),
        warmth: 100.0 * bands[1],
        // The knock of an attack counts for less than hiss that stays, and what is left of a note that has
        // died away for nothing.
        noise: (0.7 * noisiness(&early, sr)).max(if rings_on { noisiness(&late, sr) } else { 0.0 }),
        low_end: 100.0 * bands[0],
        width: width(phrase),
        movement_hz,
        movement_db,
        dynamics_db: rms_db(phrase, &phrase.hard) - rms_db(phrase, &phrase.soft),
    };
    heard.rounded()
}

impl Heard {
    /// True when a player would hear nothing.
    pub fn silent(&self) -> bool {
        self.peak_db < -50.0
    }

    /// Three figures are plenty for a reader, and keep answers short.
    fn rounded(mut self) -> Self {
        let tenth = |x: f32| {
            if x.is_finite() {
                (x * 10.0).round() / 10.0
            } else {
                0.0
            }
        };
        for v in [
            &mut self.loudness,
            &mut self.peak_db,
            &mut self.decay_secs,
            &mut self.movement_hz,
            &mut self.movement_db,
            &mut self.dynamics_db,
        ] {
            *v = tenth(*v);
        }
        self.release_secs = (self.release_secs * 100.0).round() / 100.0;
        self.bands = self.bands.map(tenth);
        for v in [
            &mut self.attack_ms,
            &mut self.brightness_hz,
            &mut self.late_brightness_hz,
            &mut self.warmth,
            &mut self.noise,
            &mut self.low_end,
            &mut self.width,
        ] {
            *v = if v.is_finite() { v.round() } else { 0.0 };
        }
        self
    }
}

fn rms_db(phrase: &Phrase, part: &Range<usize>) -> f32 {
    power_db((power(phrase.left(part)) + power(phrase.right(part))) * 0.5)
}

/// How the held note comes and goes.
struct NoteShape {
    attack_secs: f32,
    decay_secs: f32,
    release_secs: f32,
}

impl NoteShape {
    fn of(phrase: &Phrase) -> Self {
        // 2.5 ms steps, each looking at 10 ms, so low notes do not ripple.
        let hop = (phrase.sample_rate / 400.0) as usize;
        let fine = smooth(&phrase.envelope(&phrase.held, hop), 4);
        let step = hop as f32 / phrase.sample_rate;
        let let_go = (phrase.let_go - phrase.held.start) / hop;
        // Near its usual level, not its loudest: detuned voices beat, and may be loudest long after they came in.
        let mut levels = fine[..let_go].to_vec();
        levels.sort_by(f32::total_cmp);
        let usual = levels[let_go * 6 / 10].max(1e-12);
        let attack = fine.iter().position(|p| *p >= usual * 0.8).unwrap_or(0);

        // 100 ms averages, so tremolo does not look like decay.
        let calm: Vec<f32> = smooth(&fine, 40).iter().map(|p| power_db(*p)).collect();
        let peak_at = (attack..let_go)
            .max_by(|a, b| calm[*a].total_cmp(&calm[*b]))
            .unwrap_or(attack);
        let faded = (peak_at..let_go).find(|i| calm[*i] < calm[peak_at] - 20.0);
        let decay_secs = match faded {
            Some(i) => (i - peak_at) as f32 * step,
            None => {
                let from = (peak_at + 20).min(let_go.saturating_sub(41));
                let to = let_go.saturating_sub(41).max(from);
                let per_sec = (calm[from] - calm[to]) / ((to - from) as f32 * step).max(0.05);
                (20.0 / per_sec.max(0.01)).min(FOREVER)
            }
        };

        let end = power_db(fine[let_go.saturating_sub(4)]);
        let release_secs = if end < -70.0 {
            0.0
        } else {
            let tail = &calm[let_go.min(calm.len())..];
            match tail.iter().position(|db| *db < end - 30.0) {
                Some(i) => i as f32 * step,
                None => {
                    let last = tail.len().saturating_sub(60);
                    let fall = end - tail.get(last).copied().unwrap_or(end);
                    (30.0 / (fall / (last as f32 * step).max(0.1)).max(3.0)).min(10.0)
                }
            }
        };
        Self {
            attack_secs: attack as f32 * step,
            decay_secs,
            release_secs,
        }
    }
}

/// Average over this and the following `n - 1` values.
fn smooth(x: &[f32], n: usize) -> Vec<f32> {
    (0..x.len())
        .map(|i| {
            let part = &x[i..(i + n).min(x.len())];
            part.iter().sum::<f32>() / part.len() as f32
        })
        .collect()
}

fn spectrum(x: &[f32]) -> Vec<f32> {
    let mut bins = lab::spectrum(x);
    if bins.is_empty() {
        bins.push(0.0);
    }
    bins
}

fn hz_per_bin(bins: &[f32], sr: f32) -> f32 {
    sr / (bins.len() * 2) as f32
}

/// Middle of the audible part of a spectrum, weighing by amplitude as ears roughly do.
fn centre(bins: &[f32], sr: f32) -> f32 {
    let hz = hz_per_bin(bins, sr);
    let floor = bins.iter().copied().fold(0.0, f32::max) * 0.002;
    let (sum, weight) = bins
        .iter()
        .enumerate()
        .map(|(i, m)| (i as f32 * hz, *m))
        .filter(|(f, m)| (30.0..16_000.0).contains(f) && *m > floor)
        .fold((0.0, 0.0), |(s, w), (f, m)| (s + f * m, w + m));
    sum / weight.max(1e-12)
}

/// Shares of the power in each of the five bands; they add up to 1.
fn band_shares(bins: &[f32], sr: f32) -> [f32; 5] {
    let hz = hz_per_bin(bins, sr);
    let mut shares = [0.0f32; 5];
    for (i, m) in bins.iter().enumerate().skip(1) {
        let f = i as f32 * hz;
        shares[BANDS.iter().take_while(|edge| f >= **edge).count()] += m * m;
    }
    let sum = shares.iter().sum::<f32>().max(1e-20);
    shares.map(|s| s / sum)
}

/// How much of the sound lies between the tones, 0 none ..= 100 all hiss.
fn noisiness(bins: &[f32], sr: f32) -> f32 {
    let hz = hz_per_bin(bins, sr);
    let (from, to) = ((300.0 / hz) as usize, (9000.0 / hz) as usize);
    let part = &bins[from.min(bins.len() - 1)..to.min(bins.len())];
    // The quietest quarter of each stretch is what remains when the tones are taken away.
    let (mut between, mut all) = (0.0f32, bins.iter().map(|m| m * m).sum::<f32>().max(1e-20));
    let mut sorted = Vec::with_capacity(32);
    for stretch in part.chunks(((140.0 / hz) as usize).max(4)) {
        sorted.clear();
        sorted.extend_from_slice(stretch);
        sorted.sort_by(f32::total_cmp);
        // Hiss of power 1 has its lower quarter at 0.54.
        let floor = sorted[sorted.len() / 4] / 0.54;
        between += floor * floor * stretch.len() as f32;
    }
    all = all.max(between);
    // Ears pick hiss out easily: 45 dB below the tones it is gone, 12 dB below them it is mostly breath.
    ((power_db(between / all) + 45.0) / 33.0 * 100.0).clamp(0.0, 100.0)
}

fn width(phrase: &Phrase) -> f32 {
    let (mut mid, mut side) = (0.0f64, 0.0f64);
    for (l, r) in phrase.left.iter().zip(&phrase.right) {
        mid += ((l + r) as f64).powi(2);
        side += ((l - r) as f64).powi(2);
    }
    (200.0 * side / (mid + side).max(1e-12)).min(100.0) as f32
}

/// Strongest regular swing in the level of the held note, looked for on one side, where panning shows too.
fn movement(phrase: &Phrase, attack_secs: f32) -> (f32, f32) {
    let sr = phrase.sample_rate;
    let (hop, thin) = ((sr / 100.0) as usize, 4);
    let from = phrase.held.start + ((attack_secs + 0.15).min(0.9) * sr) as usize;
    let fine: Vec<f32> = phrase.left[from..phrase.let_go]
        .chunks(hop / thin)
        .map(power)
        .collect();
    // Averaged twice before thinning out, or the wave of a low note would show up as a slow swing.
    let calm = smooth(&smooth(&fine, 12), 12);
    let levels: Vec<f32> = calm.iter().step_by(thin).map(|p| power_db(*p)).collect();
    let n = levels.len().saturating_sub(24 / thin);
    if n < 20 || levels[n - 1] < -75.0 {
        return (0.0, 0.0);
    }
    let flat = without_curve(&levels[..n]);
    let step = hop as f32 / sr;
    let secs = n as f32 * step;
    let mut best = (0.0, 0.0);
    // Slower swings than one in the time listened to cannot be told from decay.
    let mut hz = 1.0 / secs;
    while hz < 12.0 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in flat.iter().enumerate() {
            let (s, c) = (std::f32::consts::TAU * hz * i as f32 * step).sin_cos();
            re += v * c;
            im += v * s;
        }
        let swing = 4.0 * (re * re + im * im).sqrt() / n as f32;
        if swing > best.1 {
            best = (hz, swing);
        }
        hz += 0.15;
    }
    // What a decay leaves behind looks like a slow, shallow swing.
    if best.1 < 0.8 + 1.2 * (2.2 - best.0).max(0.0) {
        (0.0, 0.0)
    } else {
        best
    }
}

/// `y` minus the parabola that fits it best: what remains when a smooth decay is taken out.
fn without_curve(y: &[f32]) -> Vec<f32> {
    let n = y.len() as f64;
    let x = |i: usize| 2.0 * i as f64 / (n - 1.0) - 1.0;
    // On evenly spaced points from -1 to 1, 1, x and x^2 - mean are orthogonal.
    let mean_sq = (0..y.len()).map(|i| x(i).powi(2)).sum::<f64>() / n;
    let (mut a, mut b, mut c, mut c_norm) = (0.0, 0.0, 0.0, 0.0);
    for (i, v) in y.iter().enumerate() {
        let (v, x) = (*v as f64, x(i));
        let q = x * x - mean_sq;
        a += v / n;
        b += v * x / (n * mean_sq);
        c += v * q;
        c_norm += q * q;
    }
    c /= c_norm.max(1e-12);
    y.iter()
        .enumerate()
        .map(|(i, v)| {
            let x = x(i);
            (*v as f64 - a - b * x - c * (x * x - mean_sq)) as f32
        })
        .collect()
}

// ---------------------------------------------------------------- levelling

/// Loudest peak a sound may have by itself. The limiter at the end of the mix looks after the rest.
const PEAK_LIMIT_DB: f32 = -1.0;
const GAIN_RANGE: std::ops::RangeInclusive<f32> = -30.0..=18.0;

/// Set `gain_db` so the sound is as loud as the factory sounds of its kind and does not clip.
/// `Err` when it makes no sound at all; the text is written for the model.
///
/// When the sound uses recordings, [`rh_dsp::samples::install`] them first if they are at hand; until then
/// their stand-ins are measured.
pub fn level(patch: &mut Patch) -> Result<(), String> {
    level_to(patch, house_loudness(patch.category))
}

/// Set `gain_db` so a changed sound is as loud as it was `before`: what is louder only seems better. Without sound
/// there is nothing to compare, and it stays as it is.
pub fn level_like(patch: &mut Patch, before: &Patch) {
    let was = loudness_and_peak(before);
    if was.silent() {
        return;
    }
    let gain = patch.gain_db;
    if level_to(patch, was.loudness).is_err() {
        patch.gain_db = gain;
    }
}

fn level_to(patch: &mut Patch, target: f32) -> Result<(), String> {
    if !patch.gain_db.is_finite() {
        patch.gain_db = 0.0;
    }
    patch.gain_db = patch.gain_db.clamp(-12.0, 12.0);
    let mut heard = loudness_and_peak(patch);
    let (mut slope, mut turns) = (1.0, 0);
    loop {
        if heard.silent() {
            return Err("the sound is silent: raise the level of a layer".into());
        }
        let missing = (target - heard.loudness).min(PEAK_LIMIT_DB - heard.peak_db);
        if missing.abs() < 0.2 || turns == 4 {
            break;
        }
        // Drive and squash come after this gain and give back less than was put in.
        let gain = (patch.gain_db + missing / slope).clamp(*GAIN_RANGE.start(), *GAIN_RANGE.end());
        let change = gain - patch.gain_db;
        if change.abs() < 0.05 {
            break;
        }
        patch.gain_db = gain;
        if linear(patch) {
            break;
        }
        let before = heard.loudness;
        heard = loudness_and_peak(patch);
        slope = ((heard.loudness - before) / change).clamp(0.3, 1.2);
        turns += 1;
    }
    patch.gain_db = (patch.gain_db * 10.0).round() / 10.0;
    Ok(())
}

/// Whether a dB of gain is a dB of loudness, so there is no need to listen again.
fn linear(patch: &Patch) -> bool {
    // Gate, clipping and the octave feedback limiter can change dynamics even with no amp.
    let [_, drive, _, _, echo, _] = patch.macros;
    drive == 0.0
        && echo == 0.0
        && patch.shape.gate == 0.0
        && (patch.dirt.kind == rh_model::DirtKind::None || patch.bypass.dirt)
        && patch.shape.space_kind != rh_model::SpaceKind::Shimmer
        && patch.shape.amp == AmpKind::None
        && matches!(patch.shape.cab, CabKind::Matched | CabKind::Direct)
        && patch.shape.squash == 0.0
}

/// A shorter phrase does for this: a held note, the chord and one hard note.
fn loudness_and_peak(patch: &Patch) -> Heard {
    let score = Score::of(patch.category);
    let mut player = Player::new(patch, LEVEL_RATE);
    player.play(&[(0.0, Ev::On(score.note, 84))], 0.9);
    player.hush();
    player.play(&score.chord, CHORD);
    player.hush();
    player.play(&[(0.0, Ev::On(score.note, 120))], 0.15);
    Heard {
        loudness: lab::loudness(&player.left, &player.right, LEVEL_RATE),
        peak_db: lab::db(lab::peak(&player.left).max(lab::peak(&player.right))),
        ..Heard::default()
    }
}

/// The middle of some factory sounds of the same kind from all over the catalogue, measured once.
fn house_loudness(category: Category) -> f32 {
    use Category::*;
    const KINDS: [&[Category]; 5] = [&[Keys, Organ, Guitar], &[Pads], &[Leads], &[Bass], &[Drums]];
    static HOUSE: [OnceLock<f32>; 5] = [const { OnceLock::new() }; 5];
    let kind = KINDS
        .iter()
        .position(|k| k.contains(&category))
        .unwrap_or(0);
    *HOUSE[kind].get_or_init(|| {
        const ENOUGH: usize = 7;
        let same: Vec<&Patch> = rh_dsp::factory_patches()
            .iter()
            .filter(|p| KINDS[kind].contains(&p.category))
            .collect();
        let mut heard: Vec<f32> = same
            .iter()
            .step_by(same.len().div_ceil(ENOUGH).max(1))
            .map(|p| loudness_and_peak(p).loudness)
            .collect();
        heard.sort_by(f32::total_cmp);
        heard.get(heard.len() / 2).copied().unwrap_or(-20.0)
    })
}

#[cfg(test)]
mod tests;
