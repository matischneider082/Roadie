//! What a recorded instrument must do, measured on made-up recordings whose content is known
//! exactly.

use rh_dsp::{
    bank::key_hz,
    samples::{self, Habits, Part, SampleSet, Zone},
    TrackSound, MAX_BLOCK,
};
use rh_lab as lab;
use rh_model::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    f64::consts::TAU,
    sync::Arc,
};

const SR: f32 = 48_000.0;
/// What most recordings come in.
const TAPE: f32 = 44_100.0;

/// Counts memory traffic per thread, to prove that playing causes none.
struct Counting;
thread_local!(static TRAFFIC: Cell<usize> = const { Cell::new(0) });

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = TRAFFIC.try_with(|c| c.set(c.get() + 1));
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let _ = TRAFFIC.try_with(|c| c.set(c.get() + 1));
        System.dealloc(ptr, layout)
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

// ------------------------------------------------------------------------- made-up recordings

/// `wave(seconds, side)` recorded at [`TAPE`].
fn record(secs: f64, channels: u8, wave: impl Fn(f64, u8) -> f64) -> Box<[i16]> {
    let count = (secs * TAPE as f64) as usize;
    (0..channels)
        .flat_map(|side| (0..count).map(move |i| (i, side)))
        .map(|(i, side)| (wave(i as f64 / TAPE as f64, side).clamp(-1.0, 1.0) * 32767.0) as i16)
        .collect()
}

/// A string: harmonics falling at `slope` dB per octave, dying away with a 60 dB time of `t60`.
fn string(key: f32, secs: f64, slope: f64, t60: f64, turn: f64) -> impl Fn(f64, u8) -> f64 {
    let hz = key_hz(key) as f64;
    move |t, _| {
        let body: f64 = (1..=12)
            .filter(|h| hz * *h as f64 <= 16_000.0)
            .map(|h| {
                let level = 10f64.powf(slope * (h as f64).log2() / 20.0);
                level * (TAU * (hz * h as f64 * t + turn * (h * h) as f64)).sin()
            })
            .sum();
        let edge = (t / 0.001).min(1.0) * ((secs - t) / 0.02).clamp(0.0, 1.0);
        0.25 * body * edge * 10f64.powf(-3.0 * t / t60)
    }
}

fn zone(root: f32, keys: [u8; 2], vels: [u8; 2], frames: Box<[i16]>) -> Zone {
    let mut zone = Zone {
        keys,
        vels,
        root,
        sample_rate: TAPE,
        frames,
        ..Zone::default()
    };
    zone.measure();
    zone
}

fn set(id: &str, category: Category, zones: Vec<Zone>) -> SampleSet {
    SampleSet {
        info: InstrumentInfo {
            id: id.into(),
            name: id.into(),
            category,
            blurb: String::new(),
            low_key: 0,
            high_key: 127,
            size_mb: 1.0,
            credit: String::new(),
        },
        habits: Habits::default(),
        zones,
    }
}

/// Put it on the shelf and make a sound that plays nothing else.
fn sound(set: SampleSet, params: SampledParams, play: PlayStyle) -> Patch {
    let instrument = set.info.id.clone();
    let category = set.info.category;
    samples::install(set);
    Patch {
        id: "test".into(),
        name: "Test".into(),
        category,
        blurb: String::new(),
        layers: vec![rh_model::Layer {
            voice: VoiceParams::Sampled(SampledParams {
                instrument,
                ..params
            }),
            level: 1.0,
            transpose: 0,
            pan: 0.0,
        }],
        dirt: Default::default(),
        bypass: Default::default(),
        shape: Shape::default(),
        motion: MotionKind::None,
        macros: [0.5, 0.0, 0.0, 0.0, 0.0, 0.5],
        play,
        gain_db: 0.0,
    }
}

fn plain() -> PlayStyle {
    PlayStyle {
        velocity_curve: 1.0,
        ..PlayStyle::default()
    }
}

fn mono() -> PlayStyle {
    PlayStyle {
        mono: true,
        ..plain()
    }
}

/// Renders in blocks of a chosen size.
struct Rig {
    sound: TrackSound,
    block: usize,
    l: Vec<f32>,
    r: Vec<f32>,
}

impl Rig {
    fn new(patch: &Patch) -> Self {
        Self {
            sound: TrackSound::new(SR, patch),
            block: 64,
            l: vec![],
            r: vec![],
        }
    }
    fn on(&mut self, note: NoteId, key: u8, vel: u8) -> &mut Self {
        self.sound.note_on(note, key, vel);
        self
    }
    fn off(&mut self, note: NoteId) -> &mut Self {
        self.sound.note_off(note);
        self
    }
    fn run(&mut self, secs: f32) -> &mut Self {
        let mut left = (secs * SR) as usize;
        while left > 0 {
            let n = left.min(self.block);
            let [mut a, mut b, mut c, mut d] = [[0.0; MAX_BLOCK]; 4];
            self.sound
                .render(&mut a[..n], &mut b[..n], &mut c[..n], &mut d[..n]);
            self.l.extend(&a[..n]);
            self.r.extend(&b[..n]);
            left -= n;
        }
        self
    }
    /// The left side between two moments in seconds.
    fn part(&self, from: f32, to: f32) -> &[f32] {
        let at = |t: f32| ((t * SR) as usize).min(self.l.len());
        &self.l[at(from)..at(to)]
    }
}

// --------------------------------------------------------------------------------- measuring

/// How far the partial near `hz` is off, in cents, from how its phase moves over time.
fn cents_off(x: &[f32], hz: f64) -> f64 {
    let half = x.len() / 2;
    let phase = |x: &[f32], from: usize| {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let window = 0.5 - 0.5 * (TAU * i as f64 / x.len() as f64).cos();
            let angle = TAU * hz * (from + i) as f64 / SR as f64;
            re += *v as f64 * window * angle.cos();
            im -= *v as f64 * window * angle.sin();
        }
        im.atan2(re)
    };
    let mut turn = (phase(&x[half..], half) - phase(&x[..half], 0)) / TAU;
    turn -= turn.round();
    let off = turn / (half as f64 / SR as f64);
    1200.0 * ((hz + off) / hz).log2()
}

/// Largest sudden bend in a signal compared to its level: a click stands out from the wave.
fn roughness(x: &[f32]) -> f32 {
    let bend = |w: &[f32]| (w[0] - 3.0 * w[1] + 3.0 * w[2] - w[3]).abs();
    x.windows(4).map(bend).fold(0.0, f32::max) / lab::peak(x).max(1e-6)
}

/// What lies above 1.5 kHz, in dB below everything.
fn highs(x: &[f32]) -> f32 {
    let s = lab::spectrum(x);
    let from = (1_500.0 * 2.0 * s.len() as f32 / SR) as usize;
    lab::db(lab::rms(&s[from..])) - lab::db(lab::rms(&s))
}

/// Level in 10 ms steps, in dB.
fn envelope(x: &[f32]) -> Vec<f32> {
    x.chunks(480).map(|c| lab::db(lab::rms(c))).collect()
}

/// The strongest line in the spectrum outside the given ones, in dB below the strongest inside.
fn stray(x: &[f32], wanted: &[f64]) -> f32 {
    let s = lab::spectrum(x);
    let bin = SR as f64 / (s.len() * 2) as f64;
    let near = |i: usize| {
        wanted
            .iter()
            .any(|hz| (i as f64 * bin - hz).abs() < 40.0 * bin)
    };
    let most = |inside: bool| {
        let bins = s.iter().enumerate().filter(|(i, _)| near(*i) == inside);
        bins.map(|(_, m)| *m).fold(0.0, f32::max)
    };
    let worst = (0..s.len())
        .filter(|i| !near(*i))
        .max_by(|a, b| s[*a].total_cmp(&s[*b]));
    println!(
        "    strongest stray at {:.0} Hz",
        worst.unwrap_or(0) as f64 * bin
    );
    lab::db(most(false)) - lab::db(most(true))
}

// ------------------------------------------------------------------------------------- tests

#[test]
fn every_key_is_in_tune_to_the_cent() {
    // Recorded 23 cents sharp and 41 cents flat, as real instruments are.
    let zones = [(48.23f32, [0, 53]), (59.59, [54, 63]), (71.98, [64, 127])].map(|(root, keys)| {
        zone(
            root,
            keys,
            [0, 127],
            record(3.0, 1, string(root, 3.0, -8.0, 9.0, 0.0)),
        )
    });
    let patch = sound(
        set("tuning", Category::Keys, zones.into()),
        Default::default(),
        plain(),
    );
    let mut worst = 0.0f64;
    for key in (40..=84).step_by(3) {
        let mut rig = Rig::new(&patch);
        rig.on(1, key, 100).run(1.2);
        let off = cents_off(rig.part(0.1, 1.1), key_hz(key as f32) as f64);
        worst = worst.max(off.abs());
    }
    println!("worst tuning error: {worst:.2} cents");
    assert!(worst < 1.0, "{worst:.2} cents");
}

#[test]
fn bends_are_exact_and_smooth() {
    let zones = vec![zone(
        57.0,
        [0, 127],
        [0, 127],
        record(3.0, 1, |t, _| 0.5 * (TAU * 220.0 * t).sin()),
    )];
    let patch = sound(
        set("bends", Category::Guitar, zones),
        Default::default(),
        plain(),
    );
    let mut rig = Rig::new(&patch);
    rig.on(1, 57, 100).run(0.2);
    // A slow bend the way the guitar sends it: 40 small steps a second.
    for i in 1..=20 {
        rig.sound.bend(1, i as f32 * 0.1);
        rig.run(0.025);
    }
    rig.run(1.0);
    let off = cents_off(rig.part(0.9, 1.6), key_hz(59.0) as f64);
    assert!(off.abs() < 1.0, "{off} cents");
    assert!(
        roughness(rig.part(0.1, 1.6)) < 0.001,
        "{}",
        roughness(rig.part(0.1, 1.6))
    );
}

#[test]
fn transposing_adds_no_false_tones() {
    // Bright partials all the way up: played higher, some must vanish rather than fold back.
    let partials = [1_000.0, 5_000.0, 9_000.0, 13_000.0, 17_000.0];
    let frames = record(4.0, 1, |t, _| {
        partials.iter().map(|hz| 0.15 * (TAU * hz * t).sin()).sum()
    });
    let zones = vec![zone(60.0, [0, 127], [0, 127], frames)];
    let patch = sound(
        set("alias", Category::Guitar, zones),
        Default::default(),
        plain(),
    );
    let mut worst = -200.0f32;
    for shift in [-12i32, -7, -5, -2, 0, 2, 3, 5, 7, 12, 19] {
        let mut rig = Rig::new(&patch);
        rig.on(1, (60 + shift) as u8, 100).run(0.8);
        let ratio = (shift as f64 / 12.0).exp2();
        let wanted: Vec<f64> = partials
            .iter()
            .map(|hz| hz * ratio)
            .filter(|hz| *hz < 23_900.0)
            .collect();
        let x = rig.part(0.05, 0.75);
        let low = &lab_low_pass(x, 19_000.0);
        let stray = stray(low, &wanted);
        println!("{shift:+} semitones: strongest false tone {stray:.0} dB");
        worst = worst.max(stray);
    }
    assert!(worst < -75.0, "{worst:.1} dB");
}

/// Nobody hears what is above; steep enough to leave everything below alone.
fn lab_low_pass(x: &[f32], hz: f64) -> Vec<f32> {
    let taps: Vec<f64> = (-200i32..=200)
        .map(|i| {
            let t = i as f64;
            let sinc = if i == 0 {
                2.0 * hz / SR as f64
            } else {
                (TAU * hz / SR as f64 * t).sin() / (t * TAU / 2.0)
            };
            sinc * (0.42 + 0.5 * (TAU * t / 402.0).cos() + 0.08 * (2.0 * TAU * t / 402.0).cos())
        })
        .collect();
    x.windows(taps.len())
        .map(|w| w.iter().zip(&taps).map(|(a, b)| *a as f64 * b).sum::<f64>() as f32)
        .collect()
}

/// Five layers whose loudness and brightness grow, but unevenly.
fn layered(id: &str) -> Patch {
    let layers = [
        ([0, 25], -34.0, -16.0),
        ([26, 50], -26.0, -12.0),
        ([51, 80], -21.0, -10.0),
        ([81, 110], -12.0, -6.0),
        ([111, 127], -7.0, -3.0),
    ];
    let zones = layers
        .map(|(vels, db, slope)| {
            let level = 10f64.powf((db + 7.0) / 20.0);
            let wave = string(57.0, 1.5, slope, 6.0, vels[0] as f64 / 77.0);
            zone(
                57.0,
                [0, 127],
                vels,
                record(1.5, 1, move |t, s| level * wave(t, s)),
            )
        })
        .into();
    sound(set(id, Category::Keys, zones), Default::default(), plain())
}

#[test]
fn five_layers_feel_like_fifty() {
    let patch = layered("layers");
    // Level, and some partials from the bottom to the top.
    let heard: Vec<[f32; 5]> = (1..=127)
        .map(|vel| {
            let mut rig = Rig::new(&patch);
            rig.on(1, 57, vel).run(0.4);
            let x = rig.part(0.0, 0.35);
            let partial = |h: f32| lab::level_at(x, SR, 220.0 * h);
            [
                lab::db(lab::rms(x)),
                partial(1.0),
                partial(4.0),
                partial(8.0),
                partial(12.0),
            ]
        })
        .collect();
    let mut worst = [0.0f32; 5];
    // The very softest touches are a world of their own.
    for pair in heard[5..].windows(2) {
        for ((worst, a), b) in worst.iter_mut().zip(pair[0]).zip(pair[1]) {
            *worst = worst.max((b - a).abs());
        }
    }
    println!("largest step from one velocity to the next: {worst:.1?} dB");
    assert!(
        worst[0] < 2.2 && worst[1] < 3.0,
        "the recordings themselves are up to 11 dB apart"
    );
    assert!(worst[2..].iter().all(|w| *w < 7.5), "and 14 dB at the top");
    let range = heard[126][0] - heard[0][0];
    assert!(
        (30.0..60.0).contains(&range),
        "{range} dB from softest to loudest"
    );
    let top = |i: usize| heard[i][4] - heard[i][1];
    assert!(top(126) > top(0) + 20.0, "loud is brighter");
    // Averaged over five velocities, to even out the variety, it only ever goes up.
    let mean = |c: &[[f32; 5]]| c.iter().map(|h| h[0]).sum::<f32>() / c.len() as f32;
    let means: Vec<f32> = heard.chunks(5).map(mean).collect();
    assert!(means.windows(2).all(|m| m[1] > m[0]), "{means:.1?}");
}

/// A held tone with a loop that fits a whole number of cycles.
fn held(root: f32, loop_at: [f64; 2], turn: f64) -> Zone {
    // Shift the pitch a hair so that the loop is a whole number of cycles and of frames.
    let hz = key_hz(root) as f64;
    let start = (loop_at[0] * TAPE as f64) as u32;
    let cycles = ((loop_at[1] - loop_at[0]) * hz).round();
    let len = (cycles * TAPE as f64 / hz).round();
    let exact = cycles * TAPE as f64 / len;
    let root = 69.0 + 12.0 * (exact / 440.0).log2() as f32;
    let wave = string(root, 99.0, -9.0, 1e9, turn);
    let mut zone = zone(root, [0, 127], [0, 127], record(loop_at[1] + 0.05, 1, wave));
    zone.looped = Some([start, start + len as u32]);
    zone
}

#[test]
fn loops_cannot_be_heard() {
    let patch = sound(
        set("loops", Category::Leads, vec![held(62.0, [0.3, 0.7], 0.0)]),
        Default::default(),
        plain(),
    );
    for key in [55u8, 62, 66] {
        let mut rig = Rig::new(&patch);
        rig.on(1, key, 100).run(4.0);
        let hz = key_hz(key as f32) as f64;
        let harmonics: Vec<f64> = (1..=12).map(|h| h as f64 * hz).collect();
        let x = rig.part(0.5, 3.3);
        let stray = stray(x, &harmonics);
        println!("key {key}: seams at {stray:.0} dB");
        assert!(stray < -65.0, "key {key}: {stray} dB");
        let level = envelope(rig.part(0.2, 4.0));
        let (low, high) = level
            .iter()
            .fold((99.0f32, -99.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(high - low < 1.0, "the level stays: {low}..{high}");
    }
}

#[test]
fn a_plucked_string_rings_on_in_its_loop() {
    let mut z = held(50.0, [0.5, 0.9], 0.0);
    z.fall = 12.0;
    let patch = sound(
        set("fall", Category::Guitar, vec![z]),
        Default::default(),
        plain(),
    );
    let mut rig = Rig::new(&patch);
    rig.on(1, 50, 100).run(12.0);
    let level = envelope(&rig.l);
    let slope = (level[600] - level[100]) / 5.0;
    assert!((slope + 12.0).abs() < 0.5, "{slope} dB per second");
    assert_eq!(rig.sound.active_voices(), 0, "and it ends by itself");
}

#[test]
fn letting_go_rings_out_in_two_stages() {
    let frames = record(8.0, 1, string(50.0, 8.0, -8.0, 30.0, 0.0));
    let patch = sound(
        set(
            "ringout",
            Category::Keys,
            vec![zone(50.0, [0, 127], [0, 127], frames)],
        ),
        Default::default(),
        plain(),
    );
    let tail = |sustain: f32, pedal: bool| {
        let mut patch = patch.clone();
        patch.macros[5] = sustain;
        let mut rig = Rig::new(&patch);
        rig.sound.pedal(pedal);
        rig.on(1, 50, 100).run(0.5).off(1).run(3.0);
        assert!(
            roughness(rig.part(0.3, 1.0)) < 0.02,
            "no click at sustain {sustain}"
        );
        envelope(&rig.l)
            .into_iter()
            .map(|v| v.max(-140.0))
            .collect::<Vec<_>>()
    };
    let normal = tail(0.5, false);
    // Quick at first, then a faint rest that takes its time.
    let (first, later) = (normal[50] - normal[65], normal[110] - normal[125]);
    assert!(
        first > 15.0 && later < 12.0 && later > 1.0,
        "{first} then {later} dB in 150 ms"
    );
    let falls = |level: &[f32]| {
        level[50..]
            .iter()
            .position(|v| *v < level[45] - 40.0)
            .unwrap_or(999)
    };
    let (short, usual, long) = (
        falls(&tail(0.0, false)),
        falls(&normal),
        falls(&tail(1.0, false)),
    );
    assert!(
        short * 3 < usual && usual * 4 < long,
        "{short} {usual} {long}"
    );
    let pedal = tail(0.5, true);
    assert!(pedal[200] > pedal[45] - 6.0, "the pedal keeps it ringing");
}

/// Give each instrument the same finite A3 recording so any later sound must come from its body.
fn sympathetic_take(id: &str, category: Category, undamped: Option<u8>, pedal: bool) -> Rig {
    // Stop the recording itself well before the first tail measurement.
    let frames = record(0.5, 1, string(57.0, 0.5, -8.0, 5.0, 0.0));
    let note = zone(57.0, [0, 127], [0, 127], frames);
    let mut pack = set(id, category, vec![note]);
    pack.habits.undamped_from = undamped;
    // Lift the finger before the recording ends so the bank sees the note-off.
    let patch = sound(pack, Default::default(), plain());
    let mut rig = Rig::new(&patch);
    rig.sound.pedal(pedal);
    rig.on(1, 57, 100).run(0.4).off(1).run(1.6);
    assert!(lab::finite(&rig.l) && lab::finite(&rig.r));
    rig
}

/// Listen beyond the recording to distinguish the pedal tail from a longer sample release.
#[test]
fn the_pedal_lets_the_other_strings_of_a_piano_ring_on() {
    // A single held key should add only a little colour to the recorded attack.
    let dry = sympathetic_take("sympathy-dry", Category::Keys, None, false);
    let damped = sympathetic_take("sympathy-damped", Category::Keys, Some(90), false);
    let open = sympathetic_take("sympathy-open", Category::Keys, Some(90), true);
    // Include both channels so a string's pan cannot bias its measured level.
    let attack = |rig: &Rig| {
        // Stop at key-up so the dry release cannot mask the sympathetic response.
        let n = (0.4 * SR) as usize;
        [&rig.l[..n], &rig.r[..n]].concat()
    };
    // Subtract the dry take to hear just what the held string added.
    let original = attack(&dry);
    let added: Vec<_> = attack(&damped)
        .iter()
        .zip(&original)
        .map(|(a, b)| a - b)
        .collect();
    let touched = lab::db(lab::rms(&added) / lab::rms(&original));
    assert!(
        touched < -20.0,
        "held string at {touched:.1} dB relative to dry"
    );
    assert!(lab::peak(damped.part(0.8, 2.0)) < 1e-5);
    // The pedal tail should remain audible while losing energy over the next second.
    let none = lab::db(lab::rms(damped.part(0.8, 1.0)));
    let bloom = lab::db(lab::rms(open.part(0.8, 1.0)));
    let later = lab::db(lab::rms(open.part(1.8, 2.0)));
    println!("held {touched:.1} dB relative to dry, damped {none:.1} dB, pedal {bloom:.1} then {later:.1} dB");
    assert!(
        bloom > -75.0 && bloom > none + 30.0,
        "{bloom:.1} vs {none:.1} dB"
    );
    assert!(
        later < bloom && later > bloom - 20.0,
        "{bloom:.1} then {later:.1} dB"
    );
    // The shorter upright should still ring but lose energy faster than the grand.
    let upright = sympathetic_take("sympathy-upright", Category::Keys, Some(90), true);
    let early = lab::db(lab::rms(upright.part(0.8, 1.0)));
    let late = lab::db(lab::rms(upright.part(1.8, 2.0)));
    assert!(
        early > -75.0 && early - late > bloom - later,
        "{early:.1} then {late:.1} dB"
    );
}

/// Check the harp's free strings without giving other plucked instruments the same tail.
#[test]
fn only_the_harp_rings_freely_among_plucked_recordings() {
    // The same pluck should leave a tail only on the harp, even with no pedal.
    let harp = sympathetic_take("concert-harp", Category::Guitar, None, false);
    let guitar = sympathetic_take("concert-guitar", Category::Guitar, None, false);
    let harpsichord = sympathetic_take("harpsichord", Category::Keys, None, false);
    assert!(lab::db(lab::rms(harp.part(0.8, 1.0))) > -75.0);
    for dry in [guitar, harpsichord] {
        assert!(lab::peak(dry.part(0.8, 2.0)) < 1e-5);
    }
}

/// Separate the change in spectral balance from the gain ramp shared by every instrument.
#[test]
fn expression_opens_a_held_sound_and_leaves_a_struck_one_alone() {
    // Use identical audio in both categories so only the instrument's response differs.
    for (id, category) in [("breath", Category::Leads), ("strike", Category::Keys)] {
        // Enable full expression depth to measure both gain and timbre on the same note.
        let pack = set(id, category, vec![held(57.0, [0.3, 0.6], 0.1)]);
        let patch = sound(
            pack,
            Default::default(),
            PlayStyle {
                expression: 1.0,
                ..plain()
            },
        );
        // Change expression after the attack to exercise a sounding voice.
        let listen = |expr| {
            // Measure the held tone after the expression ramp has settled.
            let mut rig = Rig::new(&patch);
            rig.on(1, 57, 100).run(0.2);
            rig.sound.expression(1, expr);
            rig.run(0.8);
            // Use the same steady interval for both spectral and level measurements.
            let body = rig.part(0.4, 0.9);
            (highs(body), lab::db(lab::rms(body)))
        };
        // Compare level-normalised highs as well as the absolute level.
        let (bright, full) = listen(1.0);
        let (dark, soft) = listen(0.3);
        println!(
            "{id} gains {:.1} dB of highs and {:.1} dB overall",
            bright - dark,
            full - soft
        );
        assert!(full > soft + 6.0, "{id}: {full:.1} vs {soft:.1} dB");
        if category == Category::Leads {
            assert!(bright > dark + 4.0, "{bright:.1} vs {dark:.1} dB");
        } else {
            assert!((bright - dark).abs() < 0.5, "{bright:.1} vs {dark:.1} dB");
        }
    }
}

#[test]
fn release_recordings_follow_how_the_note_ended() {
    let build = |id: &str| {
        let note = zone(
            60.0,
            [0, 127],
            [0, 127],
            record(4.0, 1, string(60.0, 4.0, -8.0, 1.5, 0.0)),
        );
        // The release speaks at a pitch of its own, so that it can be told apart.
        let mut thump = zone(
            60.0,
            [0, 127],
            [0, 127],
            record(0.3, 1, |t, _| {
                0.3 * (TAU * 3_000.0 * t).sin() * (1.0 - t / 0.3)
            }),
        );
        thump.part = Part::Release;
        set(id, Category::Keys, vec![note, thump])
    };
    let heard = |vel: u8, hold: f32, noise: f32| {
        let patch = sound(
            build("release"),
            SampledParams {
                noise,
                ..Default::default()
            },
            plain(),
        );
        let mut rig = Rig::new(&patch);
        rig.on(1, 60, vel).run(hold).off(1).run(0.4);
        lab::level_at(rig.part(hold, hold + 0.17), SR, 3_000.0)
    };
    let early = heard(110, 0.2, 0.5);
    assert!(early > -50.0);
    assert!(heard(110, 2.0, 0.5) < early - 4.0, "less after a long note");
    assert!(heard(30, 0.2, 0.5) < early - 4.0, "less after a soft note");
    assert!(
        heard(110, 0.2, 1.0) > early + 7.0,
        "close to the microphone"
    );
    assert!(heard(110, 0.2, 0.0) < early - 30.0, "none at all");

    let mut open = build("undamped");
    open.habits.undamped_from = Some(60);
    let patch = sound(open, Default::default(), plain());
    let mut rig = Rig::new(&patch);
    rig.on(1, 60, 110).run(0.2).off(1).run(0.6);
    let level = envelope(&rig.l);
    assert!(
        level[70] > level[15] - 25.0,
        "strings without dampers ring on: {} {}",
        level[15],
        level[70]
    );
}

#[test]
fn rounds_take_turns_and_a_lonely_recording_borrows() {
    // Each recording has a high partial of its own as a signature.
    let marks = [4_000.0, 5_000.0, 6_000.0, 7_000.0];
    let signed = |i: usize, keys, round| {
        let base = string(60.0, 0.5, -12.0, 2.0, 0.0);
        let frames = record(0.5, 1, move |t, s| {
            base(t, s) + 0.1 * (TAU * marks[i] * t).sin()
        });
        Zone {
            round,
            ..zone(60.0, keys, [0, 127], frames)
        }
    };
    let order = |patch: &Patch, notes: usize| -> Vec<usize> {
        let mut rig = Rig::new(patch);
        (0..notes)
            .map(|n| {
                let at = rig.l.len() as f32 / SR;
                rig.on(n as u32 + 1, 60, 100)
                    .run(0.1)
                    .off(n as u32 + 1)
                    .run(0.5);
                let x = rig.part(at, at + 0.09);
                (0..4)
                    .max_by(|a, b| {
                        lab::level_at(x, SR, marks[*a] as f32).total_cmp(&lab::level_at(
                            x,
                            SR,
                            marks[*b] as f32,
                        ))
                    })
                    .unwrap()
            })
            .collect()
    };
    let rounds = (0..4).map(|i| signed(i, [0, 127], i as u8)).collect();
    let heard = order(
        &sound(
            set("rounds", Category::Guitar, rounds),
            Default::default(),
            plain(),
        ),
        16,
    );
    assert!(
        heard.windows(2).all(|w| w[0] != w[1]),
        "never twice in a row: {heard:?}"
    );
    assert!(
        (0..4).all(|i| heard.contains(&i)),
        "all are used: {heard:?}"
    );

    let single = vec![
        signed(0, [0, 58], 0),
        signed(1, [59, 61], 0),
        signed(2, [62, 127], 0),
    ];
    let heard = order(
        &sound(
            set("single", Category::Guitar, single),
            Default::default(),
            plain(),
        ),
        12,
    );
    assert!(
        heard.windows(2).all(|w| w[0] != w[1]),
        "neighbours help out: {heard:?}"
    );
}

#[test]
fn striking_a_ringing_string_blends_into_the_new_note() {
    let frames = record(6.0, 1, string(45.0, 6.0, -8.0, 20.0, 0.0));
    let patch = sound(
        set(
            "again",
            Category::Keys,
            vec![zone(45.0, [0, 127], [0, 127], frames)],
        ),
        Default::default(),
        plain(),
    );
    let mut rig = Rig::new(&patch);
    rig.sound.pedal(true);
    for n in 0..12 {
        rig.on(n + 1, 45, 90).run(0.1).off(n + 1).run(0.15);
    }
    assert!(
        rig.sound.active_voices() < 8,
        "old strikes give way: {}",
        rig.sound.active_voices()
    );
    assert!(
        lab::peak(rig.part(2.0, 3.0)) < lab::peak(rig.part(0.0, 0.2)) * 2.0,
        "they do not pile up"
    );
    assert!(roughness(rig.part(0.0, 3.0)) < 0.05);
}

#[test]
fn a_slurred_phrase_does_not_attack_again() {
    // Zones start their waves at different points, and each opens with a loud chiff.
    let with_chiff = |root: f32, keys, turn| {
        let mut z = held(root, [0.4, 0.8], turn);
        z.keys = keys;
        let mut frames = z.frames.to_vec();
        for (i, x) in frames.iter_mut().take(2_000).enumerate() {
            let chiff = (TAU * 7_000.0 * i as f64 / TAPE as f64).sin() * (1.0 - i as f64 / 2_000.0);
            *x = (*x as f64 * 0.7 + 8_000.0 * chiff) as i16;
        }
        z.frames = frames.into();
        z
    };
    let zones = vec![
        with_chiff(60.0, [0, 61], 0.0),
        with_chiff(64.0, [62, 65], 0.31),
        with_chiff(67.0, [66, 127], 0.77),
    ];
    let patch = sound(
        set("slur", Category::Leads, zones),
        Default::default(),
        mono(),
    );
    let mut rig = Rig::new(&patch);
    rig.on(1, 60, 100).run(0.6);
    rig.on(2, 64, 100).run(0.3).off(1).run(0.2);
    rig.on(3, 67, 100).run(0.3).off(3).run(0.5);
    let chiff = |from: f32| lab::level_at(rig.part(from, from + 0.043), SR, 7_000.0);
    let first = chiff(0.0);
    for (at, what) in [
        (0.6, "hammer-on"),
        (1.1, "second hammer-on"),
        (1.4, "pull-off"),
    ] {
        assert!(
            chiff(at) < first - 25.0,
            "{what}: chiff at {:.0} dB against {first:.0}",
            chiff(at)
        );
    }
    let level = envelope(rig.part(0.55, 1.85));
    let steady = level[0];
    for (i, v) in level.iter().enumerate() {
        assert!(
            (v - steady).abs() < 2.5,
            "{v:.1} dB against {steady:.1}, {} ms in",
            i * 10
        );
    }
    assert!(roughness(rig.part(0.5, 1.85)) < 0.05);
    let off = cents_off(rig.part(1.5, 1.88), key_hz(64.0) as f64);
    assert!(
        off.abs() < 1.0,
        "pulled off to the note before: {off} cents"
    );
    // The same on separate notes does attack.
    rig.off(2).run(0.5).on(4, 60, 100).run(0.2);
    let at = rig.l.len() as f32 / SR - 0.2;
    assert!(lab::level_at(rig.part(at, at + 0.043), SR, 7_000.0) > first - 6.0);
}

#[test]
fn drums_play_to_the_end_unless_choked() {
    let hit = |key: u8, hz: f64, secs: f64| {
        let frames = record(secs, 1, move |t, _| {
            0.5 * (TAU * hz * t).sin() * 10f64.powf(-2.0 * t / secs)
        });
        zone(key as f32, [key, key], [0, 127], frames)
    };
    let mut kit = set(
        "kit",
        Category::Drums,
        vec![
            hit(36, 90.0, 0.5),
            hit(42, 7_000.0, 0.1),
            hit(46, 5_000.0, 1.5),
        ],
    );
    kit.habits.chokes = vec![vec![42, 44, 46]];
    let patch = sound(kit, Default::default(), plain());
    let mut rig = Rig::new(&patch);
    rig.on(1, 46, 110).run(0.01).off(1).run(0.3);
    let ringing = lab::level_at(rig.part(0.2, 0.3), SR, 5_000.0);
    assert!(
        ringing > -30.0,
        "a drum does not end when the key goes up: {ringing}"
    );
    rig.on(2, 42, 110).run(0.3);
    let choked = lab::level_at(rig.part(0.45, 0.6), SR, 5_000.0);
    assert!(
        choked < ringing - 40.0,
        "closed hi-hat cuts the open one: {choked}"
    );
    rig.on(3, 36, 110).run(1.0);
    assert_eq!(rig.sound.active_voices(), 0);
    // A drum that is missing from the kit is a relative or a modelled one, never something else.
    let spectrum = |key: u8| {
        let mut rig = Rig::new(&patch);
        rig.on(1, key, 110).run(0.1);
        assert!(lab::rms(rig.part(0.0, 0.1)) > 1e-3, "key {key}");
        [90.0, 7_000.0].map(|hz| lab::level_at(rig.part(0.0, 0.1), SR, hz))
    };
    let (relative, modelled) = (spectrum(35), spectrum(38));
    assert!(
        relative[0] > -30.0 && relative[1] < relative[0] - 40.0,
        "a lower kick: {relative:?}"
    );
    assert!(modelled[1] > relative[1] + 20.0, "a snare: {modelled:?}");
}

#[test]
fn softness_swell_size_and_tone_do_what_they_say() {
    samples::uninstall("character");
    let base = |params: SampledParams, tone: f32| {
        let mut zones = vec![];
        for root in (45..=75).step_by(3) {
            for (vels, level, slope) in [([0, 60], 0.2, -14.0), ([61, 127], 0.8, -5.0)] {
                // A body that rings at one place, whatever the note.
                let hz = key_hz(root as f32) as f64;
                let body = move |f: f64| 1.0 + 6.0 * (-((f - 200.0 - hz) / 150.0).powi(2)).exp();
                let wave = move |t: f64, _| {
                    let sum: f64 = (1..=14)
                        .map(|h| h as f64)
                        .map(|h| {
                            10f64.powf(slope * h.log2() / 20.0)
                                * body(h * hz)
                                * (TAU * hz * h * t).sin()
                        })
                        .sum();
                    0.08 * level * sum * (t / 0.002).min(1.0) * 10f64.powf(-0.5 * t)
                };
                let keys = [
                    if root == 45 { 0 } else { root as u8 - 1 },
                    if root == 75 { 127 } else { root as u8 + 1 },
                ];
                zones.push(zone(root as f32, keys, vels, record(1.2, 1, wave)));
            }
        }
        let mut patch = sound(set("character", Category::Keys, zones), params, plain());
        patch.macros[0] = tone;
        let mut rig = Rig::new(&patch);
        rig.on(1, 60, 110).run(1.0);
        rig.l
    };
    let normal = base(SampledParams::default(), 0.5);
    let bright = |x: &[f32]| lab::centroid(&x[2_400..40_000], SR);
    let level = |x: &[f32]| lab::db(lab::rms(&x[..24_000]));

    let soft = base(
        SampledParams {
            softness: 1.0,
            ..Default::default()
        },
        0.5,
    );
    assert!(
        bright(&soft) < bright(&normal) * 0.75,
        "softer is rounder: {} {}",
        bright(&soft),
        bright(&normal)
    );
    assert!(
        level(&soft) > level(&normal) - 9.0,
        "but still heard: {} {}",
        level(&soft),
        level(&normal)
    );

    let swell = base(
        SampledParams {
            swell: 0.6,
            ..Default::default()
        },
        0.5,
    );
    assert!(
        lab::rms(&swell[..960]) < 0.05 * lab::rms(&normal[..960]),
        "no attack left"
    );
    assert!(
        lab::rms(&swell[36_000..48_000]) > 0.5 * lab::rms(&normal[36_000..48_000]),
        "but it gets there"
    );

    let big = base(
        SampledParams {
            size: 0.1,
            ..Default::default()
        },
        0.5,
    );
    let small = base(
        SampledParams {
            size: 0.9,
            ..Default::default()
        },
        0.5,
    );
    println!(
        "size: {} {} {}",
        bright(&big),
        bright(&normal),
        bright(&small)
    );
    assert!(
        cents_off(&big[4_800..43_200], key_hz(60.0) as f64).abs() < 1.0,
        "the pitch stays"
    );
    assert!(cents_off(&small[4_800..43_200], key_hz(60.0) as f64).abs() < 1.0);

    let (dark, open) = (base(Default::default(), 0.0), base(Default::default(), 1.0));
    let first = |x: &[f32]| highs(&x[..1_024]) - highs(&x[24_000..28_096]);
    let highs = |x: &[f32]| highs(&x[2_400..40_000]);
    println!(
        "highs: {} {} {}",
        highs(&dark),
        highs(&normal),
        highs(&open)
    );
    assert!(highs(&dark) < highs(&normal) - 8.0 && highs(&open) > highs(&normal) + 4.0);
    assert!(
        (level(&dark) - level(&open)).abs() < 5.0,
        "{} {}",
        level(&dark),
        level(&open)
    );
    assert!(
        first(&dark) > first(&normal) + 4.0,
        "dark keeps the life in the attack: {} {}",
        first(&dark),
        first(&normal)
    );
}

/// Repeat identical events across device block sizes to catch buffer-dependent playback.
#[test]
fn the_block_size_changes_nothing() {
    for (id, play, piano) in [
        ("blocks", plain(), false),
        ("blocks-mono", mono(), false),
        ("blocks-piano", plain(), true),
    ] {
        // Split the keyboard so each note drives the bank from a different recording.
        let mut zones = vec![held(57.0, [0.3, 0.6], 0.1), held(64.0, [0.3, 0.6], 0.6)];
        zones[0].keys = [0, 60];
        zones[1].keys = [61, 127];
        // Keep expression constant so the comparison isolates playback and damper timing.
        let category = if piano {
            Category::Keys
        } else {
            Category::Leads
        };
        let mut pack = set(id, category, zones);
        pack.habits.undamped_from = piano.then_some(90);
        let patch = sound(pack, Default::default(), play);
        // Keep every event at an exact block boundary to compare just the rendering.
        let play = |block: usize| {
            // Repeat both pedal edges at exactly the same frames in every take.
            let mut rig = Rig::new(&patch);
            rig.block = block;
            rig.sound.pedal(piano);
            rig.on(1, 57, 90)
                .run(0.4)
                .on(2, 64, 70)
                .run(0.4)
                .off(2)
                .run(0.4)
                .off(1);
            rig.sound.pedal(false);
            rig.run(0.4);
            rig.l
        };
        let whole = play(128);
        for block in [64, 32, 16, 100] {
            let other = play(block);
            let worst = whole
                .iter()
                .zip(&other)
                .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            println!(
                "{id}, blocks of {block}: {:.0} dB apart (peak {worst:.3e})",
                lab::db(worst)
            );
            if patch.play.mono {
                // The bank eases pitch once per block, so waves drift apart; the level does not.
                let apart = envelope(&whole).into_iter().zip(envelope(&other)).take(155);
                let apart = apart.fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
                println!("{id}, blocks of {block}: envelope differs by {apart:.3} dB");
                assert!(apart < 1.0, "{id} at {block}: {apart} dB");
            } else {
                assert!(worst < 1e-5, "{id} at {block}: {worst}");
            }
        }
    }
}

/// Count allocations through changes of expression, legato handovers and sympathetic resonance.
#[test]
fn playing_never_touches_the_heap() {
    // Use partial depth so both the gain and tone ramps must track each pressure change.
    let expressive = PlayStyle {
        expression: 0.7,
        ..plain()
    };
    for (id, play, piano) in [
        ("heap", expressive, false),
        (
            "heap-mono",
            PlayStyle {
                mono: true,
                ..expressive
            },
            false,
        ),
        ("heap-piano", plain(), true),
    ] {
        // Exercise recording changes across a wide enough range to steal voices.
        let zones: Vec<Zone> = (0..6)
            .map(|i| {
                let mut z = held(45.0 + 6.0 * i as f32, [0.3, 0.6], 0.1 * i as f64);
                z.keys = [42 + 6 * i, 47 + 6 * i];
                z
            })
            .collect();
        // Construct the sympathetic body before tracking real-time heap traffic.
        let category = if piano {
            Category::Keys
        } else {
            Category::Leads
        };
        let mut pack = set(id, category, zones);
        pack.habits.undamped_from = piano.then_some(90);
        let patch = sound(pack, Default::default(), play);
        let mut sound = TrackSound::new(SR, &patch);
        let before = TRAFFIC.get();
        let [mut a, mut b, mut c, mut d] = [[0.0; MAX_BLOCK]; 4];
        for i in 0..4_000u32 {
            if i % 7 == 0 {
                sound.note_on(i, 42 + (i * 11 % 36) as u8, 20 + (i % 100) as u8);
            }
            if i % 9 == 0 {
                sound.note_off(i.saturating_sub(18) / 7 * 7);
            }
            sound.bend(i / 7 * 7, (i % 5) as f32 * 0.4);
            sound.expression(i / 7 * 7, (i % 10) as f32 / 10.0);
            sound.pedal(i % 400 > 300);
            sound.render(&mut a, &mut b, &mut c, &mut d);
            assert!(lab::finite(&a) && lab::finite(&b));
        }
        sound.kill();
        sound.render(&mut a, &mut b, &mut c, &mut d);
        assert_eq!(TRAFFIC.get(), before, "{id}");
    }
}

/// Exercise malformed pack data under moving controls so bad samples cannot poison later audio.
#[test]
fn nonsense_does_no_harm() {
    let mut z = zone(
        60.0,
        [0, 127],
        [0, 127],
        record(0.5, 1, string(60.0, 0.5, -8.0, 2.0, 0.0)),
    );
    z.root = f32::NAN;
    z.gain = f32::INFINITY;
    z.looped = Some([90, 10]);
    z.fall = f32::NAN;
    z.loudness = f32::NAN;
    let empty = Zone {
        keys: [70, 70],
        ..Zone::default()
    };
    let params = SampledParams {
        softness: f32::NAN,
        swell: -5.0,
        noise: 9.0,
        size: f32::INFINITY,
        ..Default::default()
    };
    let mut broken = set("nonsense", Category::Keys, vec![z, empty]);
    broken.habits = Habits {
        release_secs: Some(f32::NAN),
        gain_db: f32::NAN,
        chokes: vec![vec![200; 40]; 40],
        undamped_from: Some(255),
    };
    // Enable expression so finite extremes reach the gain ramp alongside pedal changes.
    let patch = sound(
        broken,
        params,
        PlayStyle {
            expression: 1.0,
            ..plain()
        },
    );
    let mut rig = Rig::new(&patch);
    for (i, key) in [0u8, 60, 70, 127].into_iter().enumerate() {
        rig.sound.pedal(i % 2 == 0);
        rig.on(i as u32, key, 127).run(0.2);
        rig.sound.bend(i as u32, 48.0);
        rig.sound
            .expression(i as u32, [f32::NAN, -2.0, f32::INFINITY, 3.0][i]);
        rig.run(0.2).off(i as u32);
    }
    assert!(lab::finite(&rig.l) && lab::peak(&rig.l) < 200.0);
    // A pack without a single note is as good as none.
    let patch = sound(
        set("no-notes", Category::Keys, vec![]),
        Default::default(),
        plain(),
    );
    let mut rig = Rig::new(&patch);
    rig.on(1, 60, 100).run(0.3);
    assert!(lab::rms(&rig.l) > 1e-3);
}

#[test]
fn a_missing_instrument_is_never_silent() {
    for name in [
        "no-such-grand",
        "nylon-guitar-x",
        "finger-bass-x",
        "string-ensemble-x",
        "alto-flute-x",
        "brush-kit-x",
    ] {
        samples::uninstall(name);
        let mut patch = layered("stand-in-base");
        patch.layers[0].voice = VoiceParams::Sampled(SampledParams {
            instrument: name.into(),
            ..Default::default()
        });
        let mut rig = Rig::new(&patch);
        rig.on(1, if name.contains("kit") { 38 } else { 57 }, 100)
            .run(0.5);
        assert!(lab::db(lab::rms(&rig.l)) > -45.0, "{name}");
    }
}

#[test]
fn a_sound_keeps_its_recordings_until_it_is_dropped() {
    let patch = layered("lifetime");
    let held = Arc::downgrade(&samples::installed("lifetime").unwrap());
    let mut rig = Rig::new(&patch);
    samples::uninstall("lifetime");
    rig.on(1, 57, 100).run(0.3);
    assert!(lab::rms(&rig.l) > 1e-3 && held.strong_count() == 1);
    drop(rig);
    assert_eq!(held.strong_count(), 0, "and then they are gone");
}

#[test]
fn damaged_packs_are_refused_and_never_a_panic() {
    // Two made-up notes, written by rh-pack.
    const TINY: &[u8] = include_bytes!("data/tiny.rhpack");
    let whole = samples::read_pack(TINY).unwrap();
    assert_eq!(whole.zones.len(), 2);
    assert!(whole.zones.iter().all(|z| z.channels == 2 && !z.is_empty()));
    assert!((whole.zones[1].root - 69.0).abs() < 0.01);
    for cut in (0..TINY.len()).step_by(97) {
        assert!(samples::read_pack(&TINY[..cut]).is_err(), "cut at {cut}");
    }
    let mut seed = 5u32;
    for _ in 0..2_000 {
        let mut pack = TINY.to_vec();
        for _ in 0..3 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            // Mostly in the header, where the numbers are that everything else believes.
            let at = (seed >> 8) as usize % if seed & 64 == 0 { TINY.len() } else { 1_200 };
            pack[at] = (seed >> 3) as u8;
        }
        // Whatever still opens has to be playable.
        if let Ok(set) = samples::read_pack(&pack) {
            let set = SampleSet {
                info: InstrumentInfo {
                    id: "damaged".into(),
                    ..set.info
                },
                ..set
            };
            let mut rig = Rig::new(&sound(set, Default::default(), plain()));
            rig.on(1, 60, 100).run(0.02).off(1).run(0.02);
            assert!(lab::finite(&rig.l));
        }
    }
}

/// Keep the 24-voice baseline for comparing the cost of mono and stereo playback.
#[test]
#[ignore = "measures speed"]
fn speed_of_24_voices() {
    measure_speed("speed", 40..=63, false);
}

/// Measure a full piano bank held by the pedal so sympathetic processing is included.
#[test]
#[ignore = "measures speed"]
fn speed_of_48_pedalled_piano_voices() {
    measure_speed("speed-piano", 36..=83, true);
}

/// Time the same steady passage in each configuration so recording setup is excluded.
fn measure_speed(id: &str, keys: std::ops::RangeInclusive<u8>, piano: bool) {
    // Count the notes to ensure voice stealing cannot make the benchmark appear faster.
    let voices = keys.len();
    for channels in [1u8, 2] {
        // Use a separate, slightly detuned recording per key to exercise interpolation.
        let zones: Vec<Zone> = keys
            .clone()
            .map(|i| {
                // Keep each recording longer than the warm-up and the entire timed passage.
                let key = i as f32 + 0.3;
                let mut z = Zone {
                    channels,
                    ..zone(key, [i, i], [0, 127], Box::default())
                };
                z.frames = record(8.0, channels, string(key, 8.0, -6.0, 20.0, 0.0));
                z.measure();
                z
            })
            .collect();
        // Enable sympathetic strings only for the pedalled piano measurement.
        let mut pack = set(id, Category::Keys, zones);
        pack.habits.undamped_from = piano.then_some(90);
        let patch = sound(pack, Default::default(), plain());
        let mut rig = Rig::new(&patch);
        rig.block = 128;
        rig.sound.pedal(piano);
        for (i, key) in keys.clone().enumerate() {
            rig.on(i as u32, key, 100);
            if piano {
                rig.off(i as u32);
            }
        }
        rig.run(0.5);
        assert_eq!(rig.sound.active_voices(), voices);
        rig.l.reserve(480_000);
        rig.r.reserve(480_000);
        // The best of many short stretches, as other programs get in the way.
        let share = (0..600)
            .map(|_| {
                // Express elapsed time as a fraction of the audio duration on one core.
                let start = std::time::Instant::now();
                rig.run(0.008);
                start.elapsed().as_secs_f32() / 0.008
            })
            .fold(f32::MAX, f32::min);
        assert_eq!(rig.sound.active_voices(), voices);
        // Distinguish the two configurations when the test runner interleaves their output.
        let kind = if piano {
            "pedalled piano voices"
        } else {
            "voices"
        };
        println!(
            "{voices} {kind}, {channels} channel(s): {:.2} % of one core",
            share * 100.0
        );
    }
}
