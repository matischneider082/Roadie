//! Picked phrases on instruments that hold their notes, with made-up recordings.

use super::*;
use crate::samples::Habits;
use rh_model::InstrumentInfo;
use std::f64::consts::TAU;

const SR: f32 = 48_000.0;
/// Every recording opens with this, and has nothing of it later.
const CHIFF_HZ: f64 = 7_000.0;
const CHIFF_SECS: f64 = 0.04;

/// A steady tone after a chiff, held for ever, or dying away by `fall` dB per second.
fn tone(root: f32, keys: [u8; 2], fall: f32) -> Zone {
    let hz = key_hz(root) as f64;
    // Whole periods, so that nobody hears the seam.
    let period = SR as f64 / hz;
    let (start, end) = (
        (0.4 * hz).round() * period,
        ((0.4 * hz).round() + (0.5 * hz).round()) * period,
    );
    let frames = (0..end as usize + 200).map(|i| {
        let t = i as f64 / SR as f64;
        let chiff = 0.25 * (1.0 - t / CHIFF_SECS).max(0.0) * (TAU * CHIFF_HZ * t).sin();
        let body = 0.3 * (t / 0.01).min(1.0) * (TAU * hz * t).sin();
        let level = 10f64.powf(-fall as f64 * t / 20.0);
        ((chiff + body * level) * 32_767.0) as i16
    });
    let mut zone = Zone {
        keys,
        root,
        sample_rate: SR,
        frames: frames.collect(),
        looped: Some([start as u32, end as u32]),
        fall,
        ..Zone::default()
    };
    zone.measure();
    zone
}

struct Rig {
    sampler: Sampler,
    out: Vec<f32>,
}

impl Rig {
    fn new(fall: f32, mono: bool) -> Self {
        let set = SampleSet {
            info: InstrumentInfo {
                id: "test".into(),
                name: "Test".into(),
                category: Category::Leads,
                blurb: String::new(),
                low_key: 0,
                high_key: 127,
                size_mb: 1.0,
                credit: String::new(),
            },
            habits: Habits::default(),
            zones: vec![
                tone(60.0, [0, 61], fall),
                tone(64.0, [62, 65], fall),
                tone(67.0, [66, 127], fall),
            ],
        };
        let play = PlayStyle {
            mono,
            ..PlayStyle::default()
        };
        Self {
            sampler: Sampler::new(SR, Arc::new(set), &SampledParams::default(), play),
            out: vec![],
        }
    }

    fn on(&mut self, note: NoteId, key: f32, vel: f32) -> &mut Self {
        self.sampler.note_on(note, key, vel);
        self
    }

    fn off(&mut self, note: NoteId) -> &mut Self {
        self.sampler.note_off(note);
        self
    }

    fn run(&mut self, secs: f32) -> &mut Self {
        let mut left = (secs * SR).round() as usize;
        while left > 0 {
            let n = left.min(MAX_BLOCK);
            let (mut l, mut r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
            self.sampler.render_add(&mut l[..n], &mut r[..n], 1.0, 1.0);
            self.out.extend(&l[..n]);
            left -= n;
        }
        self
    }

    /// Decibels at one frequency in the last `secs`.
    fn last(&self, secs: f32, hz: f64) -> f32 {
        let part = &self.out[self.out.len() - (secs * SR) as usize..];
        let (mut re, mut im) = (0.0, 0.0);
        for (i, x) in part.iter().enumerate() {
            let window = 0.5 - 0.5 * (TAU * i as f64 / part.len() as f64).cos();
            let angle = TAU * hz * i as f64 / SR as f64;
            re += *x as f64 * window * angle.cos();
            im += *x as f64 * window * angle.sin();
        }
        20.0 * (re.hypot(im) * 4.0 / part.len() as f64).max(1e-9).log10() as f32
    }

    /// How much of an attack the last 40 ms had. The recording may be one from a few keys away.
    fn chiff(&self) -> f32 {
        let at = |away: f64| self.last(CHIFF_SECS as f32, CHIFF_HZ * (away / 12.0).exp2());
        [-4.0, -3.0, -1.0, 0.0, 3.0, 4.0]
            .map(at)
            .into_iter()
            .fold(-180.0, f32::max)
    }
}

/// Peak in steps of 10 ms, in decibels.
fn envelope(x: &[f32]) -> Vec<f32> {
    let peak = |part: &[f32]| part.iter().fold(1e-6f32, |m, v| m.max(v.abs()));
    x.as_chunks::<480>()
        .0
        .iter()
        .map(|p| 20.0 * peak(p).log10())
        .collect()
}

/// The same after a gap of this many seconds, for one key after another.
fn picked(fall: f32, gap: f32, keys: [f32; 2]) -> (Rig, f32, f32) {
    let mut rig = Rig::new(fall, true);
    rig.on(1, keys[0], 0.8).run(0.04);
    let first = rig.chiff();
    rig.run(0.36).off(1).run(gap).on(2, keys[1], 0.8).run(0.04);
    let second = rig.chiff();
    (rig, first, second)
}

#[test]
fn a_picked_phrase_is_one_breath() {
    for gap in [0.0, 0.001, 0.02, 0.0399] {
        let (mut rig, first, second) = picked(0.0, gap, [60.0, 64.0]);
        assert!(
            second < first - 25.0,
            "{gap}: {second:.0} against {first:.0} dB"
        );
        rig.run(0.3);
        // It arrives, in tune and as loud as a note that was struck by itself.
        let there = key_hz(64.0) as f64;
        let mut alone = Rig::new(0.0, true);
        alone.on(1, 64.0, 0.8).run(0.4);
        let (level, struck) = (rig.last(0.2, there), alone.last(0.2, there));
        assert!(
            (level - struck).abs() < 1.0,
            "{gap}: {level:.1} and {struck:.1}"
        );
        // No louder on the way than at either end, and never a hole.
        let steps = envelope(&rig.out[(0.3 * SR) as usize..]);
        let (low, high) = steps
            .iter()
            .fold((0.0f32, -99.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(high - low < 9.0, "{gap}: {low:.1} to {high:.1} dB");
        assert!(
            high < struck + 1.5,
            "{gap}: a bump of {:.1} dB",
            high - struck
        );
        let jump = |w: &[f32]| (w[0] - 3.0 * w[1] + 3.0 * w[2] - w[3]).abs();
        let click = rig.out[(0.3 * SR) as usize..].windows(4).map(jump);
        assert!(click.fold(0.0, f32::max) < 0.01, "{gap}: a click");
        rig.off(2).run(3.0);
        assert_eq!(rig.sampler.active_voices(), 0);
    }
}

#[test]
fn a_pause_a_repeat_and_a_plucked_string_start_anew() {
    let (_, first, second) = picked(0.0, 0.06, [60.0, 64.0]);
    assert!(
        second > first - 6.0,
        "after a pause: {second:.0} of {first:.0}"
    );
    let (_, first, second) = picked(0.0, 0.02, [60.0, 60.0]);
    assert!(second > first - 6.0, "again: {second:.0} of {first:.0}");
    let (_, first, second) = picked(12.0, 0.02, [60.0, 64.0]);
    assert!(second > first - 6.0, "plucked: {second:.0} of {first:.0}");
    // Bent up to the note that is picked next.
    let mut rig = Rig::new(0.0, true);
    rig.on(1, 62.0, 0.8);
    rig.sampler.bend(1, 2.0);
    rig.run(0.4).off(1).run(0.01).on(2, 64.0, 0.8).run(0.04);
    assert!(rig.chiff() > first - 6.0, "again, after a bend");
}

#[test]
fn a_note_that_nothing_follows_ends_as_ever() {
    let mut ends = [true, false].map(|mono| {
        let mut rig = Rig::new(0.0, mono);
        rig.on(1, 60.0, 0.8).run(0.3).off(1).run(0.5);
        rig.on(2, 64.0, 0.8).run(0.1).off(2).run(3.0);
        assert_eq!(rig.sampler.active_voices(), 0);
        rig.out
    });
    let until = (0.8 * SR) as usize;
    ends.iter_mut().for_each(|out| out.truncate(until));
    assert_eq!(ends[0], ends[1]);
}

#[test]
fn a_picked_note_is_as_loud_as_it_was_played() {
    let level = |vel: f32| {
        let mut rig = Rig::new(0.0, true);
        rig.on(1, 60.0, 0.9).run(0.3);
        // On a guitar that reports it, the string has died away by the time it is picked again.
        rig.sampler.expression(1, 0.1);
        rig.run(0.1).off(1).run(0.02).on(2, 64.0, vel).run(0.5);
        rig.last(0.2, key_hz(64.0) as f64)
    };
    let (loud, soft) = (level(0.9), level(0.3));
    assert!(loud > soft + 3.0, "{loud:.1} and {soft:.1}");
    let mut alone = Rig::new(0.0, true);
    alone.on(1, 64.0, 0.3).run(0.5);
    let struck = alone.last(0.2, key_hz(64.0) as f64);
    assert!((soft - struck).abs() < 1.0, "{soft:.1} and {struck:.1}");
}

#[test]
fn nothing_hangs_whatever_the_fingers_and_the_pedal_do() {
    let mut seed = 5u32;
    let mut below = |n: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) % n
    };
    for round in 0..200 {
        let mut rig = Rig::new(0.0, true);
        for _ in 0..40 {
            let note = below(4);
            match below(12) {
                0..=4 => rig.sampler.note_on(note, 58.0 + below(12) as f32, 0.7),
                5..=8 => rig.sampler.note_off(note),
                9 => rig.sampler.pedal(below(2) == 0),
                10 => rig.sampler.bend(note, below(3) as f32),
                _ if below(4) == 0 => rig.sampler.release_all(),
                _ => {}
            }
            rig.run(below(60) as f32 * 0.001);
        }
        rig.sampler.pedal(false);
        (0..4).for_each(|note| rig.sampler.note_off(note));
        rig.run(4.0);
        assert_eq!(rig.sampler.active_voices(), 0, "round {round}");
        assert!(rig.out.iter().all(|x| x.abs() < 1.0));
    }
}

/// Non-looped zone of fixed length so the recording finishes while the note is still held.
fn oneshot(root: f32, keys: [u8; 2], secs: f32) -> Zone {
    let hz = key_hz(root) as f64;
    let len = (secs * SR) as usize;
    let frames = (0..len).map(|i| {
        let t = i as f64 / SR as f64;
        (0.3 * (TAU * hz * t).sin() * 32_767.0) as i16
    });
    let mut zone = Zone {
        keys,
        root,
        sample_rate: SR,
        frames: frames.collect(),
        looped: None,
        ..Zone::default()
    };
    zone.measure();
    zone
}

#[test]
fn legato_after_non_looped_zone_ends_still_sounds() {
    // A long noise zone keeps the mono voice alive after the short note recording finishes.
    let mut noise = oneshot(60.0, [0, 127], 1.0);
    noise.part = Part::Noise;
    noise.frames = vec![1; noise.frames.len()].into();
    let set = SampleSet {
        info: InstrumentInfo {
            id: "oneshot".into(),
            name: "Oneshot".into(),
            category: Category::Leads,
            blurb: String::new(),
            low_key: 0,
            high_key: 127,
            size_mb: 1.0,
            credit: String::new(),
        },
        habits: Habits::default(),
        zones: vec![
            oneshot(60.0, [0, 61], 0.08),
            oneshot(64.0, [62, 127], 0.08),
            noise,
        ],
    };
    for next_key in [60.0, 64.0] {
        let mut rig = Rig {
            sampler: Sampler::new(
                SR,
                Arc::new(set.clone()),
                &SampledParams::default(),
                PlayStyle {
                    mono: true,
                    ..PlayStyle::default()
                },
            ),
            out: vec![],
        };
        rig.on(1, 60.0, 0.8).run(0.15);
        // The first take has ended while the voice stays alive through noise.
        assert!(rig.sampler.active_voices() > 0);
        let mark = rig.out.len();
        rig.on(2, next_key, 0.8).run(0.05);
        let peak = rig.out[mark..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(
            peak > 0.05,
            "key {next_key} stayed silent after ended take: {peak}"
        );
    }
}
