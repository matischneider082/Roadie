//! Behaviour of the plucked, synth and drum instruments and their factory sounds, measured on the
//! dry voices (before track effects).
//!
//! `cargo test --release -p rh-dsp --test strings_synth_drums -- --nocapture` also prints CPU use.

use rh_dsp::bank::{key_hz, Bank, Poly, VoiceCore};
use rh_dsp::voices::{drums::DrumVoice, plucked::PluckedVoice, synth::SynthVoice};
use rh_dsp::{TrackSound, MAX_BLOCK};
use rh_lab as lab;
use rh_model::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

const SR: f32 = 48000.0;

// ---------------------------------------------------------------- helpers

/// Counts heap use on threads that ask for it, to prove that playing never allocates.
struct Counting;
thread_local! {
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    static HEAP_CALLS: Cell<u32> = const { Cell::new(0) };
}
fn count_heap_call() {
    if WATCHING.try_with(Cell::get).unwrap_or(false) {
        HEAP_CALLS.with(|c| c.set(c.get() + 1));
    }
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count_heap_call();
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count_heap_call();
        System.dealloc(ptr, layout)
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn heap_calls_during(f: impl FnOnce()) -> u32 {
    HEAP_CALLS.set(0);
    WATCHING.set(true);
    f();
    WATCHING.set(false);
    HEAP_CALLS.get()
}

enum Do {
    On(NoteId, f32, f32),
    Off(NoteId),
    Bend(NoteId, f32),
}
use Do::*;

/// Play timed events (sorted, in seconds) and return left and right.
fn play(bank: &mut dyn Bank, secs: f32, events: &[(f32, Do)]) -> (Vec<f32>, Vec<f32>) {
    let frames = (secs * SR) as usize;
    let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
    let mut next = events.iter().peekable();
    for (i, (l, r)) in l
        .chunks_mut(MAX_BLOCK)
        .zip(r.chunks_mut(MAX_BLOCK))
        .enumerate()
    {
        while let Some((_, event)) = next.next_if(|(t, _)| *t * SR < ((i + 1) * MAX_BLOCK) as f32) {
            match *event {
                On(note, key, vel) => bank.note_on(note, key, vel),
                Off(note) => bank.note_off(note),
                Bend(note, semis) => bank.bend(note, semis),
            }
        }
        bank.render_add(l, r, 1.0, 1.0);
    }
    (l, r)
}

fn mono(stereo: (Vec<f32>, Vec<f32>)) -> Vec<f32> {
    stereo
        .0
        .iter()
        .zip(&stereo.1)
        .map(|(a, b)| (a + b) * 0.5)
        .collect()
}

fn part(x: &[f32], from: f32, to: f32) -> &[f32] {
    &x[(from * SR) as usize..(to * SR) as usize]
}

fn poly<V: VoiceCore + 'static>(params: V::Params) -> Box<Poly<V>> {
    Box::new(Poly::new(SR, 12, params, PlayStyle::default()))
}

fn string(material: StringMaterial) -> PluckedParams {
    PluckedParams {
        material,
        decay_secs: 8.0,
        ..Default::default()
    }
}

/// One held note, mixed to mono.
fn pluck(params: PluckedParams, key: f32, vel: f32, secs: f32) -> Vec<f32> {
    mono(play(
        &mut *poly::<PluckedVoice>(params),
        secs,
        &[(0.0, On(1, key, vel))],
    ))
}

fn tone(params: SynthParams, key: f32, secs: f32) -> Vec<f32> {
    mono(play(
        &mut *poly::<SynthVoice>(params),
        secs,
        &[(0.0, On(1, key, 0.8))],
    ))
}

fn drum(kit: Kit, key: f32, vel: f32, secs: f32) -> Vec<f32> {
    let params = DrumParams {
        kit,
        ..Default::default()
    };
    mono(play(
        &mut *poly::<DrumVoice>(params),
        secs,
        &[(0.0, On(1, key, vel))],
    ))
}

/// Largest second difference: slow-moving sound keeps it small, clicks do not.
fn roughness(x: &[f32]) -> f32 {
    x.windows(3)
        .fold(0.0, |m, w| m.max((w[0] - 2.0 * w[1] + w[2]).abs()))
}

const FILES: [(&str, &str); 4] = [
    ("guitar", include_str!("../presets/guitar.json")),
    ("bass", include_str!("../presets/bass.json")),
    ("synth", include_str!("../presets/synth.json")),
    ("drums", include_str!("../presets/drums.json")),
];

fn patches() -> Vec<Patch> {
    FILES
        .iter()
        .flat_map(|(_, text)| serde_json::from_str::<Vec<Patch>>(text).unwrap())
        .collect()
}

/// The patch's voices without anything behind them.
struct Dry(Vec<(Box<dyn Bank>, f32, f32)>);

impl Dry {
    fn new(patch: &Patch, sustain: f32) -> Self {
        let bank = |layer: &Layer| {
            let mut bank = rh_dsp::voices::make_bank(SR, &layer.voice, patch.play);
            bank.set_macros(patch.macros[0], sustain);
            (bank, layer.level, layer.transpose as f32)
        };
        Self(patch.layers.iter().map(bank).collect())
    }
    fn on(&mut self, note: NoteId, key: f32, vel: f32) {
        self.0
            .iter_mut()
            .for_each(|(b, _, transpose)| b.note_on(note, key + *transpose, vel));
    }
    fn off(&mut self, note: NoteId) {
        self.0.iter_mut().for_each(|(b, ..)| b.note_off(note));
    }
    fn active(&self) -> usize {
        self.0.iter().map(|(b, ..)| b.active_voices()).sum()
    }
    fn render(&mut self, secs: f32) -> (Vec<f32>, Vec<f32>) {
        let frames = (secs * SR) as usize;
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        for (l, r) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
            self.0
                .iter_mut()
                .for_each(|(b, gain, _)| b.render_add(l, r, *gain, *gain));
        }
        (l, r)
    }
}

/// xorshift, so failures repeat.
struct Dice(u64);
impl Dice {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    /// 0..=1, landing on the very ends a third of the time.
    fn param(&mut self) -> f32 {
        (self.unit() * 1.5 - 0.25).clamp(0.0, 1.0)
    }
}

// ---------------------------------------------------------------- strings

const MATERIALS: [StringMaterial; 4] = [
    StringMaterial::Nylon,
    StringMaterial::Steel,
    StringMaterial::BassFlat,
    StringMaterial::BassRound,
];

#[test]
fn strings_are_in_tune_from_e1_to_e6() {
    for material in MATERIALS {
        let cents = |key: u8| {
            let key = key as f32;
            let x = pluck(string(material), key, 0.7, 0.9);
            lab::cents_off(part(&x, 0.1, 0.9), SR, key_hz(key))
        };
        let errors: Vec<f32> = (28..=88).step_by(5).map(cents).collect();
        let most = errors.iter().fold(0.0f32, |m, c| m.max(c.abs()));
        let mean = errors.iter().sum::<f32>() / errors.len() as f32;
        println!("{material:?}: {errors:.1?}");
        // Frets are never quite where they should be, but the whole is in tune.
        assert!(most < 3.0, "{material:?}: {errors:.1?} cents");
        assert!(
            mean.abs() < 1.0,
            "{material:?}: {mean:+.2} cents on average"
        );
    }
}

#[test]
fn a_hard_pluck_starts_sharp_and_settles() {
    let params = PluckedParams {
        attack: 0.8,
        body: 0.0,
        ..string(StringMaterial::Steel)
    };
    let at = |vel: f32, from: f32| {
        let x = pluck(params, 45.0, vel, 1.0);
        lab::cents_off(part(&x, from, from + 0.12), SR, key_hz(45.0))
    };
    let (hard, settled) = (at(1.0, 0.01), at(1.0, 0.6));
    let gentle = at(0.3, 0.01) - at(0.3, 0.6);
    assert!(
        (2.0..14.0).contains(&(hard - settled)) && gentle < 2.0,
        "{hard:.1}, then {settled:.1} cents; gently {gentle:.1}"
    );
}

#[test]
fn fingers_squeak_on_wound_strings_only_when_they_slide() {
    let noise = |key: f32, semis: f32| {
        let params = string(StringMaterial::Steel);
        let mut events = vec![(0.0, On(1, key, 0.8))];
        // A tenth of a second, as quick as a hand moves along the neck.
        events.extend((0..=20).map(|i| (1.4 + i as f32 * 0.005, Bend(1, semis * i as f32 / 20.0))));
        let x = mono(play(&mut *poly::<PluckedVoice>(params), 1.7, &events));
        let s = lab::spectrum(part(&x, 1.45, 1.6));
        let bin = SR / (s.len() * 2) as f32;
        let high = &s[(2_500.0 / bin) as usize..(6_000.0 / bin) as usize];
        lab::db(high.iter().map(|v| v * v).sum::<f32>().sqrt())
    };
    let (slide, bend) = (noise(45.0, 7.0), noise(45.0, 2.0));
    assert!(slide > bend + 6.0, "slide {slide:.0} dB, bend {bend:.0} dB");
    let plain = noise(71.0, 7.0);
    assert!(plain < slide - 15.0, "plain string {plain:.0} dB");
}

#[test]
fn wood_and_open_strings_answer() {
    let after = |body: f32, key: f32| {
        let params = PluckedParams {
            body,
            ..string(StringMaterial::Steel)
        };
        let events = [(0.0, On(1, key, 0.9)), (0.5, Off(1))];
        let x = mono(play(&mut *poly::<PluckedVoice>(params), 1.6, &events));
        lab::db(lab::rms(part(&x, 1.3, 1.5)))
    };
    // An E two octaves up wakes the open low E; an F has no open string to talk to.
    let (e, f) = (after(0.7, 64.0), after(0.7, 65.0));
    assert!(e > f + 3.0 && e > -75.0, "E {e:.0} dB, F {f:.0} dB");
}

#[test]
fn the_tone_macro_does_not_detune_strings() {
    for tone in [0.0, 1.0] {
        let mut bank = poly::<PluckedVoice>(string(StringMaterial::Nylon));
        bank.set_macros(tone, 0.5);
        play(&mut *bank, 0.2, &[]);
        let x = mono(play(&mut *bank, 0.8, &[(0.0, On(1, 64.0, 0.7))]));
        let off = lab::cents_off(part(&x, 0.1, 0.8), SR, key_hz(64.0));
        assert!(off.abs() < 2.0, "tone {tone}: {off:+.2} cents");
    }
}

#[test]
fn held_bends_land_in_tune() {
    for (key, semis) in [
        (40.0, 2.0),
        (57.0, 7.0),
        (76.0, 12.0),
        (45.0, -5.0),
        (28.0, -12.0),
        (64.0, 0.37),
    ] {
        let mut bank = poly::<PluckedVoice>(string(StringMaterial::Steel));
        let x = mono(play(
            &mut *bank,
            1.2,
            &[(0.0, On(1, key, 0.7)), (0.1, Bend(1, semis))],
        ));
        let off = lab::cents_off(part(&x, 0.3, 1.2), SR, key_hz(key + semis));
        assert!(off.abs() < 2.0, "key {key} bent {semis}: {off:+.2} cents");
    }
}

#[test]
fn moving_bends_follow_the_finger() {
    // Two semitones a second, slow enough to measure the pitch in short windows.
    let mut events = vec![(0.0, On(1, 57.0, 0.8))];
    events.extend((0..=250).map(|i| (0.3 + i as f32 * 0.004, Bend(1, i as f32 * 0.008))));
    let one_oscillator = SynthParams {
        spread: 0.0,
        ..Default::default()
    };
    let instruments: [(&str, Box<dyn Bank>); 2] = [
        (
            "string",
            poly::<PluckedVoice>(string(StringMaterial::Steel)),
        ),
        ("synth", poly::<SynthVoice>(one_oscillator)),
    ];
    for (name, mut bank) in instruments {
        let x = mono(play(&mut *bank, 1.4, &events));
        for at in [0.5, 0.7, 0.9, 1.1] {
            let expected = 57.0 + (at - 0.3) * 2.0;
            let off = lab::cents_off(part(&x, at - 0.05, at + 0.05), SR, key_hz(expected));
            assert!(off.abs() < 12.0, "{name} at {at} s: {off:+.1} cents");
        }
    }
}

#[test]
fn every_device_sample_rate_works() {
    for sr in [44_100.0, 96_000.0, 192_000.0] {
        let style = PlayStyle::default();
        let one_oscillator = SynthParams {
            spread: 0.0,
            ..Default::default()
        };
        let banks: [Box<dyn Bank>; 2] = [
            Box::new(Poly::<PluckedVoice>::new(
                sr,
                4,
                string(StringMaterial::BassRound),
                style,
            )),
            Box::new(Poly::<SynthVoice>::new(sr, 4, one_oscillator, style)),
        ];
        for mut bank in banks {
            bank.note_on(1, 28.0, 0.8);
            let mut x = vec![0.0; (0.9 * sr) as usize];
            for l in x.chunks_mut(MAX_BLOCK) {
                bank.render_add(l, &mut [0.0; MAX_BLOCK], 1.0, 1.0);
            }
            let off = lab::cents_off(&x[(0.1 * sr) as usize..], sr, key_hz(28.0));
            assert!(off.abs() < 3.0, "{sr} Hz: {off:+.2} cents");
        }
        let mut drums = Poly::<DrumVoice>::new(sr, 4, DrumParams::default(), style);
        let (mut l, mut r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
        for key in [36, 38, 46, 49] {
            drums.note_on(key, key as f32, 1.0);
        }
        for _ in 0..200 {
            drums.render_add(&mut l, &mut r, 1.0, 1.0);
        }
        assert!(lab::finite(&l) && lab::finite(&r));
    }
}

/// Bend a held note by `semis` between 0.4 and 0.6 s, in steps as a guitar sends them. High enough
/// that no wound string squeaks.
fn slide(mut bank: Box<dyn Bank>, semis: f32) -> Vec<f32> {
    let mut events = vec![(0.0, On(1, 64.0, 0.8))];
    events.extend((0..=40).map(|i| (0.4 + i as f32 * 0.005, Bend(1, semis * i as f32 / 40.0))));
    mono(play(&mut *bank, 1.0, &events))
}

#[test]
fn bends_do_not_click() {
    let nylon = || poly::<PluckedVoice>(string(StringMaterial::Nylon));
    let mellow = SynthParams {
        shape: 0.3,
        cutoff: 0.4,
        attack_ms: 30.0,
        ..Default::default()
    };
    let pad = || poly::<SynthVoice>(mellow);
    for semis in [7.0f32, -7.0, 2.0] {
        for (name, still, moved) in [
            ("string", slide(nylon(), 0.0), slide(nylon(), semis)),
            ("synth", slide(pad(), 0.0), slide(pad(), semis)),
        ] {
            // Curvature grows with the square of pitch; allow that and a margin, but no spikes.
            let allowed = 2.5 * (semis.max(0.0) / 6.0).exp2() * roughness(part(&still, 0.35, 0.6));
            let got = roughness(part(&moved, 0.38, 0.8));
            assert!(got < allowed, "{name} bent {semis}: {got} vs {allowed}");
        }
    }
}

#[test]
fn high_partials_die_first() {
    for (material, key) in MATERIALS.into_iter().zip([45.0, 45.0, 33.0, 33.0]) {
        let hz = key_hz(key);
        // Pick near the bridge, so no partial we look at is missing. Several partials together, as
        // single ones beat.
        let x = pluck(
            PluckedParams {
                pick_position: 0.0,
                ..string(material)
            },
            key,
            0.9,
            2.5,
        );
        let fall = |from: f32, to: f32| {
            let power = |t: f32| {
                let s = lab::spectrum(part(&x, t, t + 0.35));
                let bin = SR / (s.len() * 2) as f32;
                s[(from * hz / bin) as usize..(to * hz / bin) as usize]
                    .iter()
                    .map(|v| v * v)
                    .sum::<f32>()
            };
            10.0 * (power(0.05) / power(1.5)).log10()
        };
        let (low, mid, high) = (fall(0.5, 2.5), fall(4.5, 7.5), fall(11.5, 16.5));
        assert!(
            mid > low + 1.0 && high > mid + 4.0,
            "{material:?} fell {low:.1} / {mid:.1} / {high:.1} dB"
        );
    }
}

#[test]
fn materials_and_velocity_shape_brightness() {
    let bright = |material, key, vel| {
        lab::centroid(part(&pluck(string(material), key, vel, 0.6), 0.05, 0.5), SR)
    };
    assert!(
        bright(StringMaterial::Steel, 52.0, 0.8) > 1.2 * bright(StringMaterial::Nylon, 52.0, 0.8)
    );
    assert!(
        bright(StringMaterial::BassRound, 33.0, 0.8)
            > 1.3 * bright(StringMaterial::BassFlat, 33.0, 0.8)
    );
    for material in MATERIALS {
        let (soft, hard) = (bright(material, 45.0, 0.3), bright(material, 45.0, 1.0));
        assert!(
            hard > 1.15 * soft,
            "{material:?}: {soft:.0} -> {hard:.0} Hz"
        );
    }
}

#[test]
fn ring_time_follows_the_patch_and_the_sustain_macro() {
    let ring = |decay_secs, sustain| {
        let params = PluckedParams {
            decay_secs,
            body: 0.0,
            ..string(StringMaterial::Steel)
        };
        let mut bank = poly::<PluckedVoice>(params);
        bank.set_macros(0.5, sustain);
        play(&mut *bank, 0.2, &[]);
        let x = mono(play(&mut *bank, 2.2, &[(0.0, On(1, 57.0, 0.8))]));
        lab::t60(&x, SR, 0.5, 2.0)
    };
    for decay in [3.0, 8.0] {
        let got = ring(decay, 0.5);
        assert!(
            (got / decay - 1.0).abs() < 0.35,
            "asked {decay} s, rang {got:.1} s"
        );
    }
    assert!(ring(4.0, 0.0) < 0.5 * ring(4.0, 0.5));
    assert!(ring(4.0, 1.0) > 2.0 * ring(4.0, 0.5));
}

// ---------------------------------------------------------------- synth

#[test]
fn every_shape_is_in_tune_and_free_of_aliasing() {
    for shape in [0.0, 0.33, 0.5, 0.66, 0.85, 1.0] {
        let params = SynthParams {
            shape,
            spread: 0.0,
            sub: 0.0,
            cutoff: 1.0,
            env_amount: 0.0,
            resonance: 0.0,
            attack_ms: 5.0,
            sustain: 1.0,
            ..Default::default()
        };
        for key in [28.0, 57.0, 88.0, 100.3] {
            let x = tone(params, key, 1.2);
            let hz = key_hz(key);
            let off = lab::cents_off(part(&x, 0.2, 1.2), SR, hz);
            assert!(off.abs() < 1.0, "shape {shape} key {key}: {off:+.2} cents");

            // Anything between the harmonics, beyond the reach of the analysis window, is an alias.
            let s = lab::spectrum(&part(&x, 0.2, 1.2)[..32768]);
            let bin = SR / 32768.0;
            let top = s.iter().copied().fold(0.0, f32::max);
            let stray =
                s.iter()
                    .enumerate()
                    .skip((hz / bin * 0.5) as usize)
                    .fold(0.0f32, |m, (i, v)| {
                        let n = i as f32 * bin / hz;
                        let bins_away = (n - n.round()).abs() * hz / bin;
                        if bins_away > 12.0 {
                            m.max(*v)
                        } else {
                            m
                        }
                    });
            let level = lab::db(stray / top);
            assert!(
                level < -65.0,
                "shape {shape} key {key}: stray tone at {level:.0} dB"
            );
        }
    }
}

#[test]
fn the_shape_morph_is_level() {
    let level = |shape| {
        let p = SynthParams {
            shape,
            spread: 0.0,
            sub: 0.0,
            cutoff: 0.8,
            sustain: 1.0,
            ..Default::default()
        };
        lab::db(lab::rms(part(&tone(p, 57.0, 0.6), 0.2, 0.6)))
    };
    let levels: Vec<f32> = (0..=12).map(|i| level(i as f32 / 12.0)).collect();
    let loudest = levels.iter().copied().fold(f32::MIN, f32::max);
    let quietest = levels.iter().copied().fold(f32::MAX, f32::min);
    assert!(loudest - quietest < 3.0, "{levels:?}");
}

#[test]
fn tone_opens_the_filter_and_sustain_stretches_the_release() {
    let params = SynthParams {
        attack_ms: 10.0,
        release_ms: 400.0,
        ..Default::default()
    };
    let render = |tone, sustain| {
        let mut bank = poly::<SynthVoice>(params);
        bank.set_macros(tone, sustain);
        play(&mut *bank, 0.2, &[]);
        mono(play(
            &mut *bank,
            1.2,
            &[(0.0, On(1, 52.0, 0.8)), (0.5, Off(1))],
        ))
    };
    let bright = |tone| lab::centroid(part(&render(tone, 0.5), 0.1, 0.5), SR);
    let (dark, neutral, open) = (bright(0.0), bright(0.5), bright(1.0));
    assert!(
        dark < 0.75 * neutral && neutral < 0.75 * open,
        "{dark:.0} / {neutral:.0} / {open:.0} Hz"
    );
    let tail = |sustain| lab::db(lab::rms(part(&render(0.5, sustain), 0.7, 0.8)));
    let (short, normal, long) = (tail(0.0), tail(0.5), tail(1.0));
    assert!(
        short + 15.0 < normal && normal + 8.0 < long,
        "{short:.0} / {normal:.0} / {long:.0} dB"
    );
}

#[test]
fn unison_is_wide_but_safe_in_mono() {
    let params = SynthParams {
        spread: 0.8,
        ..Default::default()
    };
    let (l, r) = play(
        &mut *poly::<SynthVoice>(params),
        2.0,
        &[(0.0, On(1, 60.0, 0.8))],
    );
    let side: Vec<f32> = l.iter().zip(&r).map(|(a, b)| (a - b) * 0.5).collect();
    let mid = lab::rms(part(&mono((l, r)), 0.3, 2.0));
    let ratio = lab::db(lab::rms(part(&side, 0.3, 2.0)) / mid);
    assert!(
        (-16.0..-1.0).contains(&ratio),
        "side is at {ratio:.1} dB of mid"
    );
}

#[test]
fn mono_legato_glides_without_a_new_attack() {
    let style = PlayStyle {
        mono: true,
        glide_ms: 60.0,
        ..Default::default()
    };
    let params = SynthParams {
        spread: 0.0,
        attack_ms: 200.0,
        sustain: 1.0,
        ..Default::default()
    };
    let mut bank = Poly::<SynthVoice>::new(SR, 10, params, style);
    let events = [
        (0.0, On(1, 57.0, 0.8)),
        (0.6, On(2, 64.0, 0.8)),
        (0.61, Off(1)),
    ];
    let x = mono(play(&mut bank, 1.4, &events));
    let (before, after) = (
        lab::db(lab::rms(part(&x, 0.5, 0.6))),
        lab::db(lab::rms(part(&x, 0.65, 0.75))),
    );
    assert!(
        (after - before).abs() < 3.0,
        "a second attack would dip: {before:.1} -> {after:.1} dB"
    );
    let off = lab::cents_off(part(&x, 0.9, 1.4), SR, key_hz(64.0));
    assert!(off.abs() < 2.0, "landed {off:+.1} cents off");
    assert!(roughness(part(&x, 0.58, 0.9)) < 6.0 * roughness(part(&x, 0.4, 0.58)));
}

/// Level of the same note struck `times` times on one bank: left, right and their sum, between 0.05 and
/// 0.45 s, and the sums themselves.
fn strikes(params: SynthParams, key: f32, times: u32) -> (Vec<[f32; 3]>, Vec<Vec<f32>>) {
    let mut bank = poly::<SynthVoice>(params);
    (0..times)
        .map(|note| {
            let (l, r) = play(&mut *bank, 0.5, &[(0.0, On(note, key, 0.7))]);
            bank.kill();
            play(&mut *bank, 0.02, &[]);
            let level = |x: &[f32]| lab::db(lab::rms(part(x, 0.05, 0.45)));
            let sum = mono((l.clone(), r.clone()));
            ([level(&l), level(&r), level(&sum)], sum)
        })
        .unzip()
}

#[test]
fn a_repeated_note_is_as_loud_as_before_and_never_quite_the_same() {
    for shape in [0.0, 0.33, 0.66, 1.0] {
        for spread in [0.02, 0.06, 0.12, 0.3, 0.44, 0.5, 0.8, 1.0] {
            for key in [33.0, 45.0, 64.0, 81.0] {
                let params = SynthParams {
                    shape,
                    spread,
                    sub: 0.0,
                    attack_ms: 5.0,
                    sustain: 1.0,
                    ..Default::default()
                };
                let (levels, notes) = strikes(params, key, 12);
                let what = format!("shape {shape} spread {spread} key {key}");
                let span = |of: &dyn Fn(&[f32; 3]) -> f32| {
                    let all = levels.iter().map(of);
                    all.clone().fold(f32::MIN, f32::max) - all.fold(f32::MAX, f32::min)
                };
                let power = |l: &[f32; 3]| {
                    10.0 * ((10f32.powf(l[0] / 10.0) + 10f32.powf(l[1] / 10.0)) / 2.0).log10()
                };
                let (sum, both, left) = (span(&|l| l[2]), span(&power), span(&|l| l[0]));
                assert!(
                    sum < 1.5 && both < 1.5,
                    "{what}: {sum:.1} dB in mono, {both:.1} in stereo"
                );
                // What moves from one ear to the other is what makes it wide.
                assert!(left < 4.0, "{what}: {left:.1} dB on the left");
                if shape > 0.5 {
                    let change: Vec<f32> =
                        notes[0].iter().zip(&notes[1]).map(|(a, b)| a - b).collect();
                    let change = lab::rms(&change) / lab::rms(&notes[0]);
                    assert!(change > 0.03, "{what}: a machine repeats itself");
                }
            }
        }
    }
}

#[test]
fn wide_unison_shimmers_above_a_steady_first_harmonic() {
    let params = SynthParams {
        spread: 0.7,
        sub: 0.0,
        cutoff: 0.8,
        sustain: 1.0,
        ..Default::default()
    };
    let x = tone(params, 57.0, 4.0);
    let swing = |n: f32| {
        let at = (0..34).map(|i| {
            let from = 0.2 + i as f32 * 0.1;
            lab::level_at(part(&x, from, from + 0.2), SR, n * key_hz(57.0))
        });
        at.clone().fold(f32::MIN, f32::max) - at.fold(f32::MAX, f32::min)
    };
    let (first, above) = (swing(1.0), (swing(5.0) + swing(7.0) + swing(9.0)) / 3.0);
    assert!(first < 1.0, "the note itself sways by {first:.1} dB");
    assert!(above > 5.0, "the shimmer is only {above:.1} dB");
}

#[test]
fn a_note_sounds_the_same_in_blocks_of_any_size() {
    let params = SynthParams {
        shape: 0.9,
        spread: 0.6,
        sub: 0.4,
        noise: 0.2,
        resonance: 0.4,
        env_amount: 0.6,
        vibrato: 0.6,
        drop: 0.4,
        glass: 0.5,
        glass_ratio: 3.0,
        ..Default::default()
    };
    let render = |sizes: &[usize]| -> Vec<f32> {
        let mut bank = poly::<SynthVoice>(params);
        bank.note_on(1, 50.0, 0.8);
        let mut out = vec![];
        for n in sizes.iter().cycle() {
            let (mut l, mut r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
            bank.render_add(&mut l[..*n], &mut r[..*n], 1.0, 1.0);
            out.extend(&l[..*n]);
            if out.len() >= 40_000 {
                break;
            }
        }
        out.truncate(40_000);
        out
    };
    let whole = render(&[128]);
    for sizes in [&[1][..], &[64], &[37], &[100, 3, 128, 17]] {
        let off = whole
            .iter()
            .zip(render(sizes))
            .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(
            off < 1e-4,
            "blocks of {sizes:?} differ by {off} of {}",
            lab::peak(&whole)
        );
    }
}

/// A sine that drops onto its note: the bones of a tuned kick or a log drum.
fn dropping(drop: f32, drop_ms: f32) -> SynthParams {
    SynthParams {
        shape: 0.0,
        spread: 0.0,
        sub: 0.0,
        cutoff: 0.6,
        attack_ms: 1.0,
        sustain: 1.0,
        drop,
        drop_ms,
        ..Default::default()
    }
}

/// Pitch in hertz from the time between upward zero crossings around `at` seconds.
fn pitch_at(x: &[f32], at: f32) -> f32 {
    let crossing = |i: &usize| x[*i] <= 0.0 && x[i + 1] > 0.0;
    let exact = |i: usize| i as f32 + x[i] / (x[i] - x[i + 1]);
    let from = (at * SR) as usize;
    let mut next = (from..x.len() - 1).filter(crossing);
    let (a, b) = (next.next().unwrap(), next.next().unwrap());
    SR / (exact(b) - exact(a))
}

#[test]
fn a_drop_starts_above_the_note_and_lands_on_it() {
    for (drop, drop_ms) in [(0.25, 30.0), (0.5, 120.0), (1.0, 400.0)] {
        let x = tone(dropping(drop, drop_ms), 45.0, drop_ms / 1000.0 + 1.0);
        let semis = |at: f32| 12.0 * (pitch_at(&x, at) / key_hz(45.0)).log2();
        let above = semis(0.0);
        // The first cycle already leans down a little.
        let expected = 24.0 * drop;
        assert!(
            (0.4 * expected..=expected).contains(&above),
            "drop {drop}: starts {above:.1} semitones up"
        );
        let half = semis(0.35 * drop_ms / 1000.0);
        assert!(half < 0.6 * above, "drop {drop}: {half:.1} after a third");
        let landed = drop_ms / 1000.0;
        let off = lab::cents_off(part(&x, landed, landed + 1.0), SR, key_hz(45.0));
        assert!(off.abs() < 1.0, "drop {drop}: lands {off:+.2} cents off");
    }
}

#[test]
fn a_drop_goes_with_bends_and_not_with_slides() {
    let style = PlayStyle {
        mono: true,
        glide_ms: 80.0,
        ..Default::default()
    };
    let mut bank = Poly::<SynthVoice>::new(SR, 10, dropping(0.6, 60.0), style);
    let events = [
        (0.0, On(1, 33.0, 0.8)),
        (0.1, Bend(1, 2.0)),
        (1.0, On(2, 40.0, 0.8)),
        (1.01, Off(1)),
    ];
    let x = mono(play(&mut bank, 2.2, &events));
    let bent = lab::cents_off(part(&x, 0.3, 1.0), SR, key_hz(35.0));
    assert!(bent.abs() < 2.0, "bent {bent:+.1} cents off");
    let highest = (0..12)
        .map(|i| pitch_at(&x, 1.0 + i as f32 * 0.02))
        .fold(0.0, f32::max);
    assert!(
        highest < key_hz(40.3),
        "a slide must not drop again, but reached {highest:.0} Hz"
    );
    let slid = lab::cents_off(part(&x, 1.5, 2.2), SR, key_hz(40.0));
    assert!(slid.abs() < 2.0, "slid {slid:+.1} cents off");
}

#[test]
fn drops_do_not_click() {
    // Twice the pitch curves four times as much; two octaves, sixteen times.
    for drop_ms in [5.0, 40.0] {
        let still = tone(dropping(0.0, drop_ms), 40.0, 0.4);
        let x = tone(dropping(0.5, drop_ms), 40.0, 0.4);
        let after = drop_ms / 1000.0 + 0.004;
        let (a, b) = (
            roughness(part(&x, after, 0.4)),
            roughness(part(&still, after, 0.4)),
        );
        assert!(a < 1.3 * b, "{drop_ms} ms: {a} against {b}");
        let all = roughness(part(&x, 0.003, 0.4));
        assert!(all < 6.0 * b, "{drop_ms} ms: {all} against {b}");
    }
}

/// A bell-like key: a sine with glass on it.
fn glassy(glass: f32, glass_ratio: f32) -> SynthParams {
    SynthParams {
        shape: 0.0,
        spread: 0.0,
        sub: 0.0,
        cutoff: 0.8,
        env_amount: 0.0,
        attack_ms: 1.0,
        decay_ms: 2500.0,
        sustain: 0.0,
        glass,
        glass_ratio,
        ..Default::default()
    }
}

fn struck(params: SynthParams, key: f32, vel: f32, secs: f32) -> Vec<f32> {
    mono(play(
        &mut *poly::<SynthVoice>(params),
        secs,
        &[(0.0, On(1, key, vel))],
    ))
}

#[test]
fn glass_rings_brightest_when_struck_hard_and_fades() {
    for ratio in [1.0, 2.0, 3.5, 7.0] {
        // All overtones together against the note.
        let glass = |vel: f32, at: f32| {
            let x = struck(glassy(0.6, ratio), 60.0, vel, 2.0);
            let s = lab::spectrum(part(&x, at, at + 0.2));
            let bin = SR / (2 * s.len()) as f32;
            let note = (key_hz(60.0) / bin).round() as usize;
            let power = |s: &[f32]| s.iter().map(|v| v * v).sum::<f32>();
            10.0 * (power(&s[note + 4..]) / power(&s[note - 3..note + 4])).log10()
        };
        let (soft, hard, later) = (glass(0.3, 0.02), glass(1.0, 0.02), glass(1.0, 1.6));
        assert!(
            hard > soft + 2.5,
            "ratio {ratio}: {soft:.1} to {hard:.1} dB"
        );
        assert!(
            hard > later + 6.0,
            "ratio {ratio}: {hard:.1}, later {later:.1} dB"
        );
        assert!(hard > -25.0, "ratio {ratio}: {hard:.1} dB is hard to hear");
    }
}

#[test]
fn glass_is_in_tune_and_leaves_no_offset() {
    for ratio in [0.5, 1.0, 2.0, 7.0] {
        for key in [40.0, 57.0, 76.0] {
            let params = SynthParams {
                sustain: 1.0,
                ..glassy(0.8, ratio)
            };
            let x = struck(params, key, 0.9, 1.3);
            // Half a ratio repeats every second cycle.
            let hz = key_hz(key) * if ratio < 1.0 { 0.5 } else { 1.0 };
            let off = lab::cents_off(part(&x, 0.2, 1.3), SR, hz);
            assert!(off.abs() < 1.0, "ratio {ratio} key {key}: {off:+.2} cents");
            let dc = lab::dc(part(&x, 0.3, 1.3)) / lab::rms(&x);
            assert!(dc.abs() < 0.01, "ratio {ratio} key {key}: offset {dc:.3}");
        }
    }
}

#[test]
fn glass_follows_slides_and_bends_without_a_click() {
    let style = PlayStyle {
        mono: true,
        glide_ms: 60.0,
        ..Default::default()
    };
    let play_at = |from: f32, to: f32, bend: f32| {
        let params = SynthParams {
            sustain: 1.0,
            ..glassy(0.7, 3.0)
        };
        let mut bank = Poly::<SynthVoice>::new(SR, 10, params, style);
        let mut events = vec![(0.0, On(1, from, 0.8)), (0.4, On(2, to, 0.8))];
        events.extend((0..=20).map(|i| (0.7 + i as f32 * 0.005, Bend(2, bend * i as f32 / 20.0))));
        mono(play(&mut bank, 1.4, &events))
    };
    for (from, to) in [(52.0, 64.0), (64.0, 47.0)] {
        let x = play_at(from, to, 2.0);
        let off = lab::cents_off(part(&x, 0.9, 1.4), SR, key_hz(to + 2.0));
        assert!(off.abs() < 1.5, "{off:+.2} cents");
        // On the way it is never rougher than where it comes from or goes to.
        let moving = roughness(part(&x, 0.39, 0.9));
        let still = roughness(part(&x, 0.2, 0.39)).max(roughness(part(&x, 0.9, 1.4)));
        assert!(moving < 1.15 * still, "{moving} against {still}");
    }
}

#[test]
fn glass_has_no_aliases_that_can_be_heard() {
    for ratio in [1.0, 2.0, 5.0, 9.0] {
        for key in [64.0, 76.3, 88.3, 100.3] {
            let params = SynthParams {
                cutoff: 1.0,
                sustain: 1.0,
                ..glassy(1.0, ratio)
            };
            let x = struck(params, key, 1.0, 1.1);
            let s = lab::spectrum(&part(&x, 0.1, 1.1)[..32768]);
            let (hz, bin) = (key_hz(key), SR / 32768.0);
            let top = s.iter().copied().fold(0.0, f32::max);
            // Up to 18 kHz, between the harmonics.
            let stray = s
                .iter()
                .enumerate()
                .take((18_000.0 / bin) as usize)
                .skip((0.5 * hz / bin) as usize)
                .filter(|(i, _)| {
                    let n = *i as f32 * bin / hz;
                    (n - n.round()).abs() * hz / bin > 12.0
                })
                .fold(0.0f32, |m, (_, v)| m.max(*v));
            let level = lab::db(stray / top);
            assert!(level < -55.0, "ratio {ratio} key {key}: {level:.0} dB");
        }
    }
}

#[test]
fn an_overloaded_filter_adds_nothing_harsh() {
    for cutoff in [0.45, 0.6, 0.8] {
        for key in [45.0, 64.0, 81.3, 93.3] {
            let params = SynthParams {
                spread: 0.0,
                sub: 0.0,
                cutoff,
                env_amount: 0.0,
                resonance: 0.0,
                sustain: 1.0,
                ..Default::default()
            };
            let x = struck(params, key, 1.0, 1.1);
            let s = lab::spectrum(&part(&x, 0.1, 1.1)[..32768]);
            let (hz, bin) = (key_hz(key), SR / 32768.0);
            let top = s.iter().copied().fold(0.0, f32::max);
            let stray = s
                .iter()
                .enumerate()
                .skip((0.5 * hz / bin) as usize)
                .filter(|(i, _)| {
                    let n = *i as f32 * bin / hz;
                    (n - n.round()).abs() * hz / bin > 12.0
                })
                .fold(0.0f32, |m, (_, v)| m.max(*v));
            let level = lab::db(stray / top);
            assert!(level < -62.0, "cutoff {cutoff} key {key}: {level:.0} dB");
        }
    }
}

#[test]
fn a_square_breathes_but_stays_hollow() {
    let params = SynthParams {
        shape: 1.0,
        spread: 0.0,
        sub: 0.0,
        cutoff: 0.9,
        env_amount: 0.0,
        sustain: 1.0,
        ..Default::default()
    };
    let x = tone(params, 45.0, 6.0);
    let level = |n: f32, at: f32| lab::level_at(part(&x, at, at + 0.35), SR, n * key_hz(45.0));
    let second: Vec<f32> = (0..14)
        .map(|i| level(2.0, 0.3 + 0.4 * i as f32) - level(1.0, 0.3 + 0.4 * i as f32))
        .collect();
    let (least, most) = (
        second.iter().copied().fold(f32::MAX, f32::min),
        second.iter().copied().fold(f32::MIN, f32::max),
    );
    assert!(most < -12.0, "{second:.1?}");
    assert!(most > least + 3.0, "{second:.1?}");
}

#[test]
fn ten_full_voices_leave_the_cpu_plenty_of_room() {
    let params = SynthParams {
        shape: 0.9,
        spread: 0.8,
        noise: 0.3,
        resonance: 0.5,
        glass: 0.6,
        vibrato: 0.4,
        sustain: 1.0,
        ..Default::default()
    };
    let mut bank = Poly::<SynthVoice>::new(SR, 10, params, PlayStyle::default());
    (0..10).for_each(|i| bank.note_on(i, 40.0 + 4.0 * i as f32, 0.9));
    let best = (0..20)
        .map(|_| {
            let start = std::time::Instant::now();
            std::hint::black_box(play(&mut bank, 0.05, &[]));
            start.elapsed().as_secs_f32() / 0.05
        })
        .fold(f32::MAX, f32::min);
    println!("ten full synth voices: {:.1} % of one core", best * 100.0);
    let limit = if cfg!(debug_assertions) { 0.8 } else { 0.2 };
    assert!(best < limit, "{:.0} % of one core", best * 100.0);
}

// ---------------------------------------------------------------- drums

const KITS: [Kit; 4] = [Kit::Brushes, Kit::Studio, Kit::Vinyl, Kit::Machine];

#[test]
fn every_key_plays_a_drum_that_ends() {
    for kit in KITS {
        for key in 0..=127u8 {
            let mut bank = poly::<DrumVoice>(DrumParams {
                kit,
                ..Default::default()
            });
            let (l, r) = play(
                &mut *bank,
                5.0,
                &[(0.0, On(1, key as f32, 0.9)), (0.1, Off(1))],
            );
            let level = lab::db(lab::peak(&l).max(lab::peak(&r)));
            assert!(
                (-20.0..-6.5).contains(&level),
                "{kit:?} key {key}: {level:.1} dB"
            );
            assert_eq!(bank.active_voices(), 0, "{kit:?} key {key} never ended");
            // It fades rather than being cut off.
            let end = l.iter().rposition(|x| x.abs() > 1e-3).unwrap_or(0);
            assert!(
                lab::max_step(&l[end + 1..]) < 2e-3,
                "{kit:?} key {key} ends with a click"
            );
        }
    }
}

#[test]
fn drums_ignore_note_off() {
    for key in [36.0, 46.0, 49.0] {
        let tail = |events: &[(f32, Do)]| {
            let x = mono(play(
                &mut *poly::<DrumVoice>(DrumParams::default()),
                0.5,
                events,
            ));
            lab::rms(part(&x, 0.05, 0.5))
        };
        let held = tail(&[(0.0, On(1, key, 0.9))]);
        let tapped = tail(&[(0.0, On(1, key, 0.9)), (0.01, Off(1))]);
        assert_eq!(held, tapped, "key {key}");
    }
}

#[test]
fn kicks_and_snares_peak_near_minus_eight() {
    for kit in KITS {
        for key in [36.0, 38.0] {
            let mut bank = poly::<DrumVoice>(DrumParams {
                kit,
                ..Default::default()
            });
            let hits =
                (0..5).map(|i| lab::peak(&mono(play(&mut *bank, 0.8, &[(0.0, On(i, key, 0.94))]))));
            let loudest = lab::db(hits.fold(0.0, f32::max));
            assert!(
                (-12.0..-7.0).contains(&loudest),
                "{kit:?} {key}: {loudest:.1} dB"
            );
        }
    }
}

#[test]
fn kits_differ_from_one_another() {
    // Brightness and length of kick, snare and closed hat, in octaves.
    let print = |kit: &Kit| -> Vec<f32> {
        let measure = |key: &f32| {
            let x = drum(*kit, *key, 0.8, 1.5);
            let peak = lab::peak(&x);
            let length = x.iter().rposition(|v| v.abs() > 0.03 * peak).unwrap_or(0) as f32 / SR;
            [lab::centroid(&x[..8192], SR).log2(), (length + 0.01).log2()]
        };
        [36.0, 38.0, 42.0].iter().flat_map(measure).collect()
    };
    let prints: Vec<Vec<f32>> = KITS.iter().map(print).collect();
    for a in 0..prints.len() {
        for b in 0..a {
            let distance: f32 = prints[a]
                .iter()
                .zip(&prints[b])
                .map(|(x, y)| (x - y).abs())
                .sum();
            assert!(
                distance > 0.8,
                "{:?} and {:?} are only {distance:.2} apart",
                KITS[a],
                KITS[b]
            );
        }
    }
}

#[test]
fn drum_velocity_changes_tone_as_well_as_level() {
    for kit in KITS {
        for key in [37.0, 38.0, 42.0, 46.0, 49.0, 51.0, 70.0] {
            let (soft, hard) = (drum(kit, key, 0.3, 0.5), drum(kit, key, 1.0, 0.5));
            let louder = lab::db(lab::peak(&hard)) - lab::db(lab::peak(&soft));
            assert!(
                (7.0..28.0).contains(&louder),
                "{kit:?} {key}: {louder:.1} dB"
            );
            let (dark, bright) = (
                lab::centroid(&soft[..8192], SR),
                lab::centroid(&hard[..8192], SR),
            );
            assert!(
                bright > 1.05 * dark,
                "{kit:?} {key}: {dark:.0} -> {bright:.0} Hz"
            );
        }
    }
}

#[test]
fn repeated_strokes_vary_a_little() {
    let mut bank = poly::<DrumVoice>(DrumParams::default());
    for key in [36.0, 38.0, 42.0] {
        let hits: Vec<Vec<f32>> = (0..4)
            .map(|i| mono(play(&mut *bank, 0.6, &[(0.0, On(i, key, 0.8))])))
            .collect();
        for pair in hits.windows(2) {
            let difference: Vec<f32> = pair[0].iter().zip(&pair[1]).map(|(a, b)| a - b).collect();
            assert!(
                lab::rms(&difference) > 0.02 * lab::rms(&pair[0]),
                "key {key} repeats exactly"
            );
            let step = (lab::db(lab::rms(&pair[0])) - lab::db(lab::rms(&pair[1]))).abs();
            assert!(step < 3.0, "key {key} jumps by {step:.1} dB");
        }
    }
}

#[test]
fn a_kick_rattles_the_snare_wires() {
    let rattle = |kit: Kit| {
        let x = drum(kit, 36.0, 0.9, 0.5);
        let s = lab::spectrum(part(&x, 0.05, 0.25));
        let bin = SR / (s.len() * 2) as f32;
        let band = &s[(2_500.0 / bin) as usize..(5_000.0 / bin) as usize];
        lab::db(band.iter().map(|v| v * v).sum::<f32>().sqrt() / lab::peak(&x))
    };
    let (studio, machine) = (rattle(Kit::Studio), rattle(Kit::Machine));
    assert!(studio > -75.0, "wires at {studio:.0} dB");
    assert!(
        machine < studio - 12.0,
        "a machine has none: {machine:.0} dB"
    );
}

#[test]
fn closing_the_hat_silences_the_open_one() {
    let tail = |events: &[(f32, Do)]| {
        let x = mono(play(
            &mut *poly::<DrumVoice>(DrumParams::default()),
            0.8,
            events,
        ));
        lab::db(lab::rms(part(&x, 0.38, 0.5)))
    };
    let open = tail(&[(0.0, On(1, 46.0, 0.9))]);
    for closer in [42.0, 44.0] {
        let choked = tail(&[(0.0, On(1, 46.0, 0.9)), (0.15, On(2, closer, 0.3))]);
        assert!(
            choked < open - 20.0,
            "key {closer}: {open:.1} -> {choked:.1} dB"
        );
    }
}

#[test]
fn hats_on_another_track_do_not_choke() {
    let mut mine = poly::<DrumVoice>(DrumParams::default());
    let mut theirs = poly::<DrumVoice>(DrumParams::default());
    play(&mut *mine, 0.1, &[(0.0, On(1, 46.0, 0.9))]);
    play(&mut *theirs, 0.1, &[(0.0, On(1, 42.0, 0.9))]);
    let ringing = lab::db(lab::rms(part(
        &mono(play(&mut *mine, 0.3, &[])),
        0.05,
        0.15,
    )));
    assert!(ringing > -45.0, "{ringing:.1} dB");
}

// ---------------------------------------------------------------- robustness

/// Play awkward input in odd block sizes and check that nothing breaks.
fn torture<V: VoiceCore + 'static>(params: V::Params, what: &str, dice: &mut Dice) {
    let style = PlayStyle {
        mono: dice.unit() < 0.3,
        glide_ms: dice.unit() * 300.0,
        ..Default::default()
    };
    let mut bank = Poly::<V>::new(SR, 6, params, style);
    for block in 0..400u32 {
        let note = block - block % 40;
        if block == note {
            bank.set_macros(dice.param(), dice.param());
            bank.note_on(note, dice.unit() * 127.0, dice.param());
        }
        if block % 40 == 25 {
            bank.note_off(note);
        }
        if block % 3 == 0 {
            let range = if dice.unit() < 0.1 { 96.0 } else { 14.0 };
            bank.bend(note, (dice.unit() - 0.5) * range);
        }
        let n = 1 + (dice.unit() * (MAX_BLOCK - 1) as f32) as usize;
        let (mut l, mut r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
        bank.render_add(&mut l[..n], &mut r[..n], 1.0, 1.0);
        assert!(lab::finite(&l) && lab::finite(&r), "not a number: {what}");
        let level = lab::peak(&l).max(lab::peak(&r));
        assert!(level < 3.0, "peak {level}: {what}");
    }
}

#[test]
fn random_settings_never_break_the_sound() {
    let mut dice = Dice(0x5EED_CAFE_F00D);
    for _ in 0..150 {
        let p = SynthParams {
            shape: dice.param(),
            spread: dice.param(),
            sub: dice.param(),
            noise: dice.param(),
            cutoff: dice.param(),
            resonance: dice.param(),
            env_amount: dice.param(),
            attack_ms: dice.param() * 3000.0,
            decay_ms: dice.param() * 5000.0,
            sustain: dice.param(),
            release_ms: dice.param() * 8000.0,
            vibrato: dice.param(),
            drop: dice.param(),
            drop_ms: dice.param() * 500.0,
            glass: dice.param(),
            glass_ratio: dice.param() * 10.0,
        };
        torture::<SynthVoice>(p, &format!("{p:?}"), &mut dice);
        let p = PluckedParams {
            material: MATERIALS[(dice.unit() * 3.99) as usize],
            pick_position: dice.param(),
            body: dice.param(),
            decay_secs: dice.param() * 40.0,
            attack: dice.param(),
        };
        torture::<PluckedVoice>(p, &format!("{p:?}"), &mut dice);
        let kit = KITS[(dice.unit() * 3.99) as usize];
        let p = DrumParams {
            kit,
            tune: dice.param(),
            damp: dice.param(),
        };
        torture::<DrumVoice>(p, &format!("{p:?}"), &mut dice);
    }
}

#[test]
fn resonance_stays_musical_at_the_extremes() {
    for cutoff in [0.0, 0.5, 1.0] {
        let p = SynthParams {
            cutoff,
            resonance: 1.0,
            env_amount: 1.0,
            ..Default::default()
        };
        for key in [28.0, 60.0, 96.0] {
            let x = tone(p, key, 0.8);
            assert!(
                lab::finite(&x) && lab::peak(&x) < 0.9,
                "cutoff {cutoff} key {key}: {}",
                lab::peak(&x)
            );
        }
    }
}

#[test]
fn playing_never_touches_the_heap() {
    for patch in patches() {
        let mut sound = Dry::new(&patch, 0.5);
        let (mut l, mut r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
        let calls = heap_calls_during(|| {
            for block in 0..600u32 {
                match block % 30 {
                    0 => sound.on(block, 36.0 + (block / 30) as f32, 0.8),
                    10 => sound
                        .0
                        .iter_mut()
                        .for_each(|(b, ..)| b.bend(block - 10, 1.5)),
                    20 => sound.off(block - 20),
                    _ => {}
                }
                sound
                    .0
                    .iter_mut()
                    .for_each(|(b, gain, _)| b.render_add(&mut l, &mut r, *gain, *gain));
            }
        });
        assert_eq!(calls, 0, "{} used the heap while playing", patch.id);
    }
}

// ---------------------------------------------------------------- factory sounds

#[test]
fn preset_files_hold_the_promised_sounds() {
    // Projects refer to sounds by these names, so none may ever disappear.
    let ids: Vec<String> = patches().into_iter().map(|p| p.id).collect();
    for promised in [
        "nylon-evening",
        "steel-front-porch",
        "soft-electric",
        "flatwound",
        "round-bass",
        "deep-sub-bass",
        "velvet-strings",
        "warm-analog-pad",
        "glass-pad",
        "swell-pad",
        "mellow-lead",
        "breathy-lead",
        "slow-soul-kit",
        "studio-kit",
        "vinyl-kit",
        "machine-kit",
    ] {
        assert!(ids.iter().any(|id| id == promised), "{promised} is missing");
    }
}

/// Collect every name in `ours` that did not survive the trip through the real types.
fn unknown_fields(
    ours: &serde_json::Value,
    known: &serde_json::Value,
    path: &str,
    found: &mut Vec<String>,
) {
    use serde_json::Value::{Array, Object};
    match (ours, known) {
        (Object(ours), Object(known)) => {
            for (name, value) in ours {
                match known.get(name) {
                    Some(k) => unknown_fields(value, k, &format!("{path}.{name}"), found),
                    None => found.push(format!("{path}.{name}")),
                }
            }
        }
        (Array(ours), Array(known)) => {
            for (i, (value, k)) in ours.iter().zip(known).enumerate() {
                unknown_fields(value, k, &format!("{path}[{i}]"), found);
            }
        }
        _ => {}
    }
}

#[test]
fn preset_files_contain_no_misspelled_fields() {
    let check = |text: &str| {
        let ours: serde_json::Value = serde_json::from_str(text).unwrap();
        let patches: Vec<Patch> = serde_json::from_str(text).unwrap();
        let mut found = vec![];
        unknown_fields(
            &ours,
            &serde_json::to_value(patches).unwrap(),
            "",
            &mut found,
        );
        found
    };
    for (name, text) in FILES {
        assert_eq!(
            check(text),
            Vec::<String>::new(),
            "unknown fields in {name}.json"
        );
    }
    // The check itself must notice a slip that serde lets through.
    let slip = FILES[0]
        .1
        .replacen("\"pickPosition\"", "\"pickPositon\"", 1);
    assert_eq!(check(&slip), ["[0].layers[0].voice.pickPositon"]);
}

#[test]
fn preset_values_and_words_are_sensible() {
    for p in patches() {
        assert!((1..=2).contains(&p.layers.len()), "{}", p.id);
        assert!(p.macros.iter().all(|m| (0.0..=1.0).contains(m)), "{}", p.id);
        assert!((0.0..=1.0).contains(&p.play.expression), "{}", p.id);
        assert!(p.gain_db.abs() <= 6.0, "{}", p.id);
        assert!(p.blurb.ends_with('.') && p.blurb.len() < 70, "{}", p.blurb);
        assert_eq!(p.blurb.matches('.').count(), 1, "one sentence: {}", p.blurb);
        let sustained = matches!(p.category, Category::Pads | Category::Leads);
        assert!(
            !sustained || (0.4..=0.7).contains(&p.play.expression),
            "{}: guitar envelope",
            p.id
        );
        assert_eq!(
            p.play.mono,
            p.category == Category::Leads || p.id == "deep-sub-bass",
            "{}",
            p.id
        );
    }
}

/// The finished sound of a patch, with amplifier, room and all.
fn whole(patch: &Patch, notes: &[(u8, u8)], secs: f32) -> (Vec<f32>, Vec<f32>) {
    let mut sound = TrackSound::new(SR, patch);
    for (i, (key, vel)) in notes.iter().enumerate() {
        sound.note_on(i as u32, *key, *vel);
    }
    let frames = (secs * SR) as usize / MAX_BLOCK * MAX_BLOCK;
    let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
    for (l, r) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
        sound.render(l, r, &mut [0.0; MAX_BLOCK], &mut [0.0; MAX_BLOCK]);
    }
    (l, r)
}

#[test]
fn factory_sounds_play_at_sane_levels() {
    for p in patches().iter().filter(|p| p.category != Category::Drums) {
        let (l, r) = whole(p, &[(57, 110)], 1.2);
        let peak = lab::db(lab::peak(&l).max(lab::peak(&r)));
        assert!(
            (-19.0..-2.5).contains(&peak),
            "{} peaks at {peak:.1} dB",
            p.id
        );
        let (l, r) = whole(p, &[45, 52, 60, 67, 71].map(|k| (k, 127)), 2.0);
        let peak = lab::db(lab::peak(&l).max(lab::peak(&r)));
        // Five strings struck with full force at the same instant, which no hand can do. What is
        // left over is the master limiter's business.
        assert!(peak < 3.0, "{}: hard chord peaks at {peak:.1} dB", p.id);
        assert!(lab::dc(&l).abs() < 1e-3, "{} has an offset", p.id);
    }
}

#[test]
fn factory_sounds_stop_after_release_without_a_click() {
    for p in patches().iter().filter(|p| p.category != Category::Drums) {
        for (sustain, limit) in [(p.macros[5], 6.0), (1.0, 18.0)] {
            let mut sound = Dry::new(p, sustain);
            sound.on(1, 52.0, 0.9);
            sound.render(0.5);
            sound.off(1);
            let x = mono(sound.render(limit));
            assert_eq!(
                sound.active(),
                0,
                "{} still sounds {limit} s after release",
                p.id
            );
            let end = x.iter().rposition(|v| *v != 0.0).unwrap_or(0);
            assert!(
                lab::peak(&x[end.saturating_sub(64)..=end]) < 1e-3,
                "{} is cut off",
                p.id
            );
        }
    }
}

#[test]
fn factory_sounds_leave_the_cpu_plenty_of_room() {
    let mut report = vec![];
    for p in patches() {
        let mut sound = Dry::new(&p, 1.0);
        // More long notes at once than six strings can hold.
        for i in 0..8 {
            sound.on(
                i,
                if p.category == Category::Drums {
                    49.0
                } else {
                    40.0 + 5.0 * i as f32
                },
                0.9,
            );
        }
        sound.render(0.2);
        // The best of a few runs, since other work may share the machine.
        let best = (0..5)
            .map(|_| {
                let start = std::time::Instant::now();
                std::hint::black_box(sound.render(0.25));
                start.elapsed().as_secs_f32() / 0.25
            })
            .fold(f32::MAX, f32::min);
        report.push(format!("{} {:.2} %", p.id, best * 100.0));
        let limit = if cfg!(debug_assertions) { 0.5 } else { 0.1 };
        assert!(
            best < limit,
            "{} needs {:.0} % of one core",
            p.id,
            best * 100.0
        );
    }
    println!("CPU of one core, 8 notes: {}", report.join(", "));
}
