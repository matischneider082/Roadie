//! Care for strings that are plucked: guitars and basses.
//!
//! Three things about them mislead the usual measurements. The wooden body answers with a tone of its
//! own, close to the note but not in tune with it. A note played hard starts sharp and settles. And
//! collections of recordings often fade a note out by hand long before the string would have stopped.
//!
//! And they are played with a guitar in the hands: every step between two recordings is felt.

use crate::{
    audio::Audio,
    build, db, gain,
    neighbours::Note,
    pitch, shape,
    tone::{self, Band, Kind},
};
use rh_dsp::{
    bank::key_hz,
    samples::{Part, SampleSet, Zone},
    TrackSound,
};
use rh_model::{SampledParams, VoiceParams};

/// When the pitch is looked at, in seconds after the pluck.
const LOOKS: std::ops::Range<usize> = 1..11;
const LOOK_EVERY: f32 = 0.09;
/// A look counts when the wave repeats itself at least this well, 0..=1.
const CLEAR: f64 = 0.55;

/// The pitch a plucked note settles on, given that it lies within a semitone or so of `near`.
pub fn settled(x: &[f32], rate: f32, near: f32) -> Option<f32> {
    let hz = key_hz(near);
    // Without the knock of the body below the note, and the clatter above it.
    let mut band = Audio {
        rate,
        sides: vec![x[..x.len().min((3.0 * rate) as usize)].to_vec()],
    };
    let edge = |kind, hz| Band {
        kind,
        hz,
        db: 0.0,
        octaves: 1.0,
    };
    let (low, high) = (0.6 * hz, (6.0 * hz).clamp(300.0, 5_000.0));
    let edges = [
        edge(Kind::LowCut, low),
        edge(Kind::LowCut, low),
        edge(Kind::HighCut, high),
    ];
    tone::apply(&mut band, &edges);
    let band = &band.sides[0];
    let look = |i: usize| {
        repeats(
            band.get((i as f32 * LOOK_EVERY * rate) as usize..)?,
            rate / hz,
        )
    };
    let mut heard: Vec<f64> = LOOKS.filter_map(look).collect();
    if heard.len() < 2 {
        return pitch::exact(x, rate, near);
    }
    heard.sort_by(f64::total_cmp);
    let middle = heard.len() / 2;
    let period = 0.5 * (heard[middle] + heard[(heard.len() - 1) / 2]);
    Some(pitch::hz_key(rate as f64 / period))
}

/// The frames after which the wave at the start of `x` repeats itself, about `period`.
fn repeats(x: &[f32], period: f32) -> Option<f64> {
    // Several periods, so that a fraction of a frame can be told.
    let window = (6.0 * period).max(5_000.0) as usize;
    let most = (window as f32 / period / 2.0).floor().max(1.0) as f64;
    if x.len() < window + (most * period as f64 * 1.08) as usize + 4 {
        return None;
    }
    let alike = |lag: usize| -> f64 {
        let (mut both, mut power) = (0.0, 1e-12);
        for (a, b) in x[..window].iter().zip(&x[lag..]) {
            let (a, b) = (*a as f64, *b as f64);
            both += a * b;
            power += a * a + b * b;
        }
        2.0 * both / power
    };
    let best =
        |lags: std::ops::RangeInclusive<usize>| lags.max_by(|a, b| alike(*a).total_cmp(&alike(*b)));
    let mut found = best((period / 1.07) as usize..=(period * 1.07).ceil() as usize)? as f64;
    let mut times = 1.0;
    loop {
        // Looking twice as many periods ahead halves the error each time.
        let around = (found * times).round() as usize;
        // Never as far as the next repetition, which would be off by one period in many.
        let reach = (2.0 + 0.5 * times).min(0.4 * period as f64) as usize;
        let lag = best(around.saturating_sub(reach).max(1)..=around + reach)?;
        let (a, b, c) = (alike(lag - 1), alike(lag), alike(lag + 1));
        let bent = a - 2.0 * b + c;
        let between = if bent < 0.0 {
            0.5 * (a - c) / bent
        } else {
            0.0
        };
        found = (lag as f64 + between.clamp(-1.0, 1.0)) / times;
        if times >= most {
            let near = (found / period as f64).log2().abs() < 0.095;
            return (b > CLEAR && near).then_some(found);
        }
        times = (2.0 * times).min(most);
    }
}

/// The frame from which on somebody faded the note out while the string still rang, if so.
///
/// Strings die away ever more slowly. A level that drops ever faster at the end was turned down.
pub fn faded_from(audio: &Audio) -> Option<usize> {
    let levels = shape::levels(audio);
    let top = levels.iter().copied().fold(f32::MIN, f32::max);
    let at = |secs: f32| (secs / shape::STEP_SECS) as usize;
    // Averages over a tenth of a second, so that beating strings are not taken for a fade.
    let calm: Vec<f32> = levels
        .windows(5)
        .map(|w| w.iter().sum::<f32>() / 5.0)
        .collect();
    let (from, count) = (at(0.12), calm.len());
    if count < from + at(0.5) {
        return None;
    }
    // How it falls before anybody interferes.
    let middle = from + (count - from) * 11 / 20;
    let pace = shape::fall(&calm[from..middle]) * shape::STEP_SECS;
    let center = 0.5 * (from + middle - 1) as f32;
    let mean = calm[from..middle].iter().sum::<f32>() / (middle - from) as f32;
    let expected = |i: usize| mean - pace * (i as f32 - center);
    // Nothing to win where the note is all but gone.
    if expected(count - 1) < top - 45.0 || calm[count - 1] > expected(count - 1) - 8.0 {
        return None;
    }
    let last = calm
        .iter()
        .enumerate()
        .rposition(|(i, l)| *l > expected(i) - 1.5)?;
    let frame = last as f32 * shape::STEP_SECS * audio.rate;
    Some(frame as usize)
}

/// Jumps larger than this between two frames are not sound.
const JUMP: f32 = 1.0;

/// Repair peaks that were too large for the file they were stored in and came back in at the other end
/// of the scale. Such a moment was a flat top, so that is what it becomes again. Returns how many
/// places were repaired.
pub fn mend(audio: &mut Audio) -> usize {
    /// Frames around a jump that rang along with it.
    const AROUND: usize = 14;
    let mut places = 0;
    for side in &mut audio.sides {
        let mut torn: Vec<[usize; 2]> = vec![];
        for i in (1..side.len()).filter(|i| (side[*i] - side[i - 1]).abs() > JUMP) {
            let (from, to) = (i.saturating_sub(AROUND), (i + AROUND).min(side.len()));
            match torn.last_mut() {
                Some(last) if last[1] + AROUND >= from => last[1] = to,
                _ => torn.push([from, to]),
            }
        }
        places += torn.len();
        let before = side.clone();
        for [from, to] in torn {
            for i in from..to {
                let mut near = before[i.saturating_sub(9)..(i + 10).min(before.len())].to_vec();
                near.sort_by(f32::total_cmp);
                // The middle third: neither the jumps nor their echoes.
                let third = near.len() / 3;
                let kept = &near[third..near.len() - third];
                let calm = kept.iter().sum::<f32>() / kept.len() as f32;
                let edge = (i + 1 - from).min(to - i) as f32 / 6.0;
                side[i] += (calm - side[i]) * edge.min(1.0);
            }
        }
    }
    places
}

// ------------------------------------------------------------------------------------------- creaks

/// Once the knock of the pluck is over, take away what sounds below the note: a creaking chair, a hand
/// on the wood, a street far away. No string sounds there.
pub fn quiet_below(note: &mut Note) {
    const FROM: f32 = 0.12;
    const TO: f32 = 0.3;
    let rate = note.audio.rate;
    let cut = Band {
        kind: Kind::LowCut,
        hz: 0.5 * key_hz(note.root),
        db: 0.0,
        octaves: 1.0,
    };
    // There and back, so that the wave stays in step with itself while one gives way to the other.
    let mut clean = note.audio.clone();
    for _ in 0..2 {
        tone::apply(&mut clean, &[cut]);
        clean.sides.iter_mut().for_each(|s| s.reverse());
    }
    for (side, clean) in note.audio.sides.iter_mut().zip(&clean.sides) {
        for (i, (x, clean)) in side.iter_mut().zip(clean).enumerate() {
            let along = ((i as f32 / rate - FROM) / (TO - FROM)).clamp(0.0, 1.0);
            let share = along * along * (3.0 - 2.0 * along);
            *x += (clean - *x) * share;
        }
    }
}

// -------------------------------------------------------------------------------------------- ring

/// Steps of the curves that say how notes die away, and how far they reach.
const RING_STEP: f32 = 0.05;
const RING_STEPS: usize = 100;
/// Neighbours count for less the further away they are, in keys, and the more they stick out, in dB.
const REACH: f32 = 7.0;
const ODD_DB: f32 = 3.0;
/// The most a note is lifted or lowered on its way.
const LIFT_DB: f32 = 14.0;
const LOWER_DB: f32 = 8.0;
/// Hiss stays at least this far below the note, however much its end is lifted.
const HISS_DB: f32 = 52.0;

/// Let notes that stick out die away more like the others of their layer.
///
/// Where a string is in tune with the wooden body, the body takes its energy at once: a loud knock,
/// and little after it. That is not one steady pace of dying away but a drop, so it is made up for
/// moment by moment. `amount` is 0 for as recorded ..= 1 for the same as the neighbours.
pub fn even_ring(notes: &mut [Note], amount: f32, faded: bool) {
    let amount = amount.clamp(0.0, 1.0);
    if amount == 0.0 {
        return;
    }
    let rings: Vec<Ring> = notes.iter().map(|n| Ring::of(n, faded)).collect();
    let changes: Vec<Vec<f32>> = notes
        .iter()
        .zip(&rings)
        .map(|(note, own)| {
            let others = || {
                let all = notes.iter().zip(&rings);
                all.filter(|(n, _)| n.layer == note.layer)
                    .map(|(n, ring)| (n.root - note.root, ring))
            };
            let mut last = 0.0;
            (0..RING_STEPS)
                .map(|step| {
                    let level = own.levels.get(step);
                    let there = others().filter_map(|(away, r)| Some((away, *r.levels.get(step)?)));
                    if let (Some(level), Some(usual)) = (level, usual(&there.collect::<Vec<_>>())) {
                        // The pluck itself stays as it is.
                        let begun = (step as f32 * RING_STEP / 0.2).min(1.0);
                        let most = LIFT_DB.min((-own.hiss - HISS_DB).max(0.0));
                        last = (amount * begun * (usual - level)).clamp(-LOWER_DB, most);
                    }
                    last
                })
                .collect()
        })
        .collect();
    for (note, change) in notes.iter_mut().zip(changes) {
        let rate = note.audio.rate;
        for side in &mut note.audio.sides {
            for (i, x) in side.iter_mut().enumerate() {
                let at = (i as f32 / rate / RING_STEP).min(RING_STEPS as f32 - 1.001);
                let (step, part) = (at as usize, at.fract());
                *x *= gain(change[step] + part * (change[step + 1] - change[step]));
            }
        }
    }
}

/// How a note dies away.
struct Ring {
    /// Decibels compared to its loudest moment, one every [`RING_STEP`], while it is well audible.
    levels: Vec<f32>,
    /// What is left when it is over.
    hiss: f32,
}

impl Ring {
    fn of(note: &Note, faded: bool) -> Self {
        let rate = note.audio.rate;
        let mut band = Audio {
            rate,
            sides: vec![note.audio.mono()],
        };
        let cut = Band {
            kind: Kind::LowCut,
            hz: 0.6 * key_hz(note.root),
            db: 0.0,
            octaves: 1.0,
        };
        tone::apply(&mut band, &[cut, cut]);
        let x = &band.sides[0];
        let end = faded_from(note.audio).filter(|_| faded);
        let end = end.unwrap_or(x.len()).min(x.len());
        let (hop, window) = ((RING_STEP * rate) as usize, (0.1 * rate) as usize);
        let level = |i: usize| db(rh_lab::rms(&x[i * hop..i * hop + window]));
        let all: Vec<f32> = (0..(x.len().saturating_sub(window)) / hop + 1)
            .take_while(|i| i * hop + window <= x.len())
            .map(level)
            .collect();
        let top = all.iter().copied().fold(-200.0, f32::max);
        let hiss = all.iter().copied().fold(f32::MAX, f32::min).min(top) - top;
        let usable = all
            .iter()
            .enumerate()
            .take_while(|(i, l)| i * hop + window <= end && **l - top > (hiss + 6.0).max(-60.0));
        let own: Vec<f32> = usable.map(|(_, l)| l - top).take(RING_STEPS).collect();
        // Strings beat against each other and themselves; that is no reason to do anything.
        let calm = |i: usize| {
            let reach = i.min(3).min(own.len() - 1 - i);
            let near = &own[i - reach..=i + reach];
            near.iter().sum::<f32>() / near.len() as f32
        };
        let levels = (0..own.len()).map(calm).collect();
        Self { levels, hiss }
    }
}

/// What is usual at 0, given values some keys away: a straight line through most of them.
fn usual(near: &[(f32, f32)]) -> Option<f32> {
    if near.len() < 3 {
        return None;
    }
    let mut weights: Vec<f32> = near
        .iter()
        .map(|(away, _)| (-(away / REACH).powi(2)).exp())
        .collect();
    let mut line = (0.0, 0.0);
    for _ in 0..4 {
        let sum = |f: &dyn Fn(f32, f32) -> f32| -> f32 {
            let all = near.iter().zip(&weights);
            all.map(|((x, y), w)| w * f(*x, *y)).sum()
        };
        let (w, x, y) = (sum(&|_, _| 1.0), sum(&|x, _| x), sum(&|_, y| y));
        let (xx, xy) = (sum(&|x, _| x * x), sum(&|x, y| x * y));
        let spread = w * xx - x * x;
        let slope = if spread > 1e-3 * w * w {
            (w * xy - x * y) / spread
        } else {
            0.0
        };
        line = ((y - slope * x) / w, slope);
        for ((away, value), weight) in near.iter().zip(&mut weights) {
            let off = (value - line.0 - line.1 * away) / ODD_DB;
            *weight = (-(away / REACH).powi(2)).exp() / (1.0 + off * off);
        }
    }
    Some(line.0)
}

// ---------------------------------------------------------------------------------------- loudness

/// How loud the first half second of a note is to the ear, in dB with its gain applied. The loudest
/// moment alone says little about a string: some notes are all knock, others all ring.
pub fn loudness(zone: &Zone) -> f32 {
    let count = zone.len().min((0.55 * zone.sample_rate) as usize);
    let side = |s: &[i16]| -> Vec<f32> {
        let frames = s.iter().take(count);
        frames.map(|x| *x as f32 / 32_768.0).collect()
    };
    let mut sides = zone.sides().map(side);
    let left = sides.next().unwrap_or_default();
    let right = sides.next().unwrap_or_else(|| left.clone());
    rh_lab::loudness(&left, &right, zone.sample_rate) + db(zone.gain)
}

/// Velocities either side of the border between two layers that are compared.
const BELOW: u8 = 4;
const ABOVE: u8 = 5;

/// The recordings of one key and layer.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    keys: [u8; 2],
    vels: [u8; 2],
    root: f32,
    level: f32,
}

impl Place {
    fn of(zone: &Zone) -> Self {
        Self {
            keys: zone.keys,
            vels: zone.vels,
            root: zone.root,
            level: zone.loudness,
        }
    }
    fn holds(&self, zone: &Zone) -> bool {
        zone.part == Part::Note && zone.keys == self.keys && zone.vels == self.vels
    }
    fn centre(&self) -> f32 {
        0.5 * (self.vels[0] as f32 + self.vels[1] as f32)
    }
}

/// Make sure that a note played a little harder is also a little louder where two layers meet.
///
/// The voice bends two recordings towards each other so that they meet in the middle, but how much
/// louder a string gets by being made brighter it can only estimate. Here the result is played and
/// measured. What is left over is added to the loudness noted down for the softer layer: that moves
/// both sides of the border and leaves the recordings as they are in the middle of their layers.
pub fn join_layers(set: &mut SampleSet) {
    let id = format!("{}-being-joined", set.info.id);
    for _ in 0..3 {
        let mut places: Vec<Place> = vec![];
        for zone in set.zones.iter().filter(|z| z.part == Part::Note) {
            if !places.iter().any(|p| p.holds(zone)) {
                places.push(Place::of(zone));
            }
        }
        let mut copy = set.clone();
        copy.info.id = id.clone();
        rh_dsp::samples::install(copy);
        let voice = VoiceParams::Sampled(SampledParams {
            instrument: id.clone(),
            ..SampledParams::default()
        });
        let patch = build::patch(voice, set.info.category);
        let loud = |key: f32, vel: u8| {
            // No two notes are quite the same.
            let takes = (1..=3).map(|note| {
                let mut sound = TrackSound::new(48_000.0, &patch);
                sound.note_on(note, key.round() as u8, vel);
                let (l, r) = build::render(&mut sound, 0.55);
                rh_lab::loudness(&l, &r, 48_000.0)
            });
            takes.sum::<f32>() / 3.0
        };
        for place in &places {
            let mut shift = 0.0;
            // Everything between here and the hardest layer adds up.
            let mut below = *place;
            while let Some(above) = next_layer(&places, &below) {
                let edge = below.vels[1];
                let step = loud(below.root, edge + ABOVE) - loud(below.root, edge - BELOW);
                let slope = (above.level - below.level) / (above.centre() - below.centre());
                shift += slope * (ABOVE + BELOW) as f32 - step;
                below = above;
            }
            for zone in set.zones.iter_mut().filter(|z| place.holds(z)) {
                zone.loudness += shift.clamp(-4.0, 4.0);
            }
        }
    }
    rh_dsp::samples::uninstall(&id);
}

/// The nearest recording of the next harder layer.
fn next_layer(places: &[Place], from: &Place) -> Option<Place> {
    let harder = places.iter().filter(|p| p.vels[0] > from.vels[1]);
    let rank = |p: &Place| (p.vels[0], ((p.root - from.root).abs() * 100.0) as u32);
    harder.min_by_key(|p| rank(p)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const RATE: f32 = 44_100.0;

    fn string(key: f32, secs: f32, t60: f32) -> Vec<f32> {
        let hz = key_hz(key);
        (0..(secs * RATE) as usize)
            .map(|i| {
                let t = i as f32 / RATE;
                let wave: f32 = (1..=6)
                    .map(|h| (TAU * hz * h as f32 * t).sin() / h as f32)
                    .sum();
                0.3 * wave * gain(-60.0 * t / t60)
            })
            .collect()
    }

    #[test]
    fn the_body_does_not_put_a_note_out_of_tune() {
        for key in [28.0, 33.13, 45.0, 55.2, 64.0, 76.9, 88.1] {
            // The body rings 70 cents lower, louder than the string at first, and dies away at once.
            let body = string(key - 0.7, 2.0, 0.5);
            let mix: Vec<f32> = string(key, 2.0, 3.0)
                .iter()
                .zip(&body)
                .map(|(a, b)| a + 1.3 * b)
                .collect();
            let heard = settled(&mix, RATE, key.round()).unwrap();
            assert!((heard - key).abs() < 0.06, "{key}: {heard}");
            let alone = settled(&string(key, 2.0, 3.0), RATE, key.round()).unwrap();
            assert!((alone - key).abs() < 0.01, "{key}: {alone}");
        }
    }

    #[test]
    fn too_short_to_tell_falls_back() {
        assert_eq!(settled(&[0.1; 10], RATE, 60.0), None);
    }

    #[test]
    fn a_fade_by_hand_is_noticed_and_a_natural_end_is_not() {
        let audio = |side: Vec<f32>| Audio {
            rate: RATE,
            sides: vec![side],
        };
        let whole = string(50.0, 3.0, 12.0);
        assert_eq!(faded_from(&audio(whole.clone())), None);
        assert_eq!(faded_from(&audio(string(50.0, 3.0, 2.5))), None);
        let start = 2.0 * RATE;
        let faded = whole.iter().enumerate().map(|(i, x)| {
            let left = 1.0 - ((i as f32 - start) / RATE).max(0.0);
            x * left * left
        });
        let from = faded_from(&audio(faded.collect())).expect("a fade") as f32 / RATE;
        assert!((1.85..2.15).contains(&from), "{from}");
    }

    #[test]
    fn peaks_that_jumped_are_put_back() {
        let clean: Vec<f32> = (0..2_000)
            .map(|i| (0.9 * (i as f32 * 0.01).sin()).clamp(-0.7, 0.7))
            .collect();
        let mut torn = clean.clone();
        for i in [150, 152, 460, 467] {
            torn[i] = -torn[i];
        }
        let mut audio = Audio {
            rate: RATE,
            sides: vec![torn],
        };
        assert_eq!(mend(&mut audio), 2);
        let off = |(a, b): (&f32, &f32)| (a - b).abs();
        let worst = audio.sides[0].iter().zip(&clean).map(off);
        assert!(worst.fold(0.0, f32::max) < 0.02);
        assert_eq!(mend(&mut audio), 0);
    }

    #[test]
    fn creaks_go_and_the_note_stays() {
        let clean = string(64.0, 2.0, 6.0);
        let start = (1.0 * RATE) as usize;
        let creak: Vec<f32> = (0..start / 5)
            .map(|i| (i as f32 * TAU * 90.0 / RATE).sin())
            .map(|x| 0.04 * x)
            .collect();
        let mut side = clean.clone();
        for (x, c) in side[start..].iter_mut().zip(&creak) {
            *x += c;
        }
        let mut audio = Audio {
            rate: RATE,
            sides: vec![side],
        };
        quiet_below(&mut Note {
            layer: 0,
            root: 64.0,
            audio: &mut audio,
        });
        let off = |range: std::ops::Range<usize>| {
            let apart = audio.sides[0][range.clone()].iter().zip(&clean[range]);
            rh_lab::rms(&apart.map(|(a, b)| a - b).collect::<Vec<_>>())
        };
        // Half a decibel of the note itself is what it costs.
        let left = off(start..start + creak.len());
        assert!(left < 0.25 * rh_lab::rms(&creak), "{left}");
        let changed = off(0..start - 2_000);
        assert!(changed < 0.06 * rh_lab::rms(&clean[..start]), "{changed}");
    }
}
