//! What the three keyboard instruments and their factory sounds must do, measured on real audio.

use rh_dsp::bank::{key_hz, Bank, Poly, VoiceCore, VoiceMods};
use rh_dsp::voices::{electric::ElectricVoice, grand::GrandVoice, organ::OrganVoice};
use rh_dsp::{TrackSound, MAX_BLOCK};
use rh_lab as lab;
use rh_model::{ElectricParams, GrandParams, OrganParams, Patch, PlayStyle, VoiceParams};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::f64::consts::TAU;

const SR: f32 = 48000.0;
const KEYS_JSON: &str = include_str!("../presets/keys.json");

// ---------------------------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------------------------

/// Counts memory traffic per thread, to prove that playing a note causes none.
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

fn presets() -> Vec<Patch> {
    serde_json::from_str(KEYS_JSON).expect("keys.json is a list of patches")
}

/// One note played directly on a voice.
#[derive(Clone, Copy)]
struct Take {
    key: f32,
    vel: f32,
    /// Seconds until the key is let go.
    hold: f32,
    secs: f32,
    /// Hold a chosen expression level so timbre can be measured independently of bank gain.
    expr: f32,
    tone: f32,
    sustain: f32,
}

impl Take {
    /// Start at full expression so existing keyboard measurements use the original voicing.
    fn new(key: f32, vel: f32) -> Self {
        Self {
            key,
            vel,
            hold: 99.0,
            secs: 2.0,
            expr: 1.0,
            tone: 0.5,
            sustain: 0.5,
        }
    }

    /// Returns left, right, and how many seconds the voice said it was alive.
    fn play<V: VoiceCore>(self, p: &V::Params) -> (Vec<f32>, Vec<f32>, f32) {
        self.play_bent::<V>(p, |_| 0.0)
    }

    /// Follow the bend in semitones over time while keeping the take's other controls fixed.
    fn play_bent<V: VoiceCore>(
        self,
        p: &V::Params,
        bend: impl Fn(f32) -> f32,
    ) -> (Vec<f32>, Vec<f32>, f32) {
        let mut v = V::new(SR);
        v.start(p, self.key, self.vel, 4711);
        let n = (self.secs * SR) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        let mut held = true;
        for at in (0..n).step_by(MAX_BLOCK) {
            let end = (at + MAX_BLOCK).min(n);
            // Hold expression steady so a bend changes pitch alone.
            let mods = VoiceMods {
                expr: self.expr,
                expr_end: self.expr,
                key: self.key + bend(at as f32 / SR),
                key_end: self.key + bend(end as f32 / SR),
                tone: self.tone,
                sustain: self.sustain,
            };
            if held && at as f32 >= self.hold * SR {
                held = false;
                v.release(p, &mods);
            }
            if !v.render(p, &mods, &mut l[at..end], &mut r[at..end]) {
                return (l, r, end as f32 / SR);
            }
        }
        (l, r, self.secs)
    }
}

fn seconds(x: &[f32], from: f32, to: f32) -> &[f32] {
    &x[(from * SR) as usize..(to * SR) as usize]
}

/// How far the fundamental strays from the expected pitch curve, in cents, averaged between
/// roughly `from` and `from + 0.75` seconds. Listens to the fundamental only, so sub-octaves and
/// stretched partials do not matter.
fn pitch_error(x: &[f32], from: f32, key_at: impl Fn(f32) -> f32) -> f32 {
    const WINDOW: usize = 12000;
    const GAP: usize = 24000;
    let start = (from * SR) as usize;
    let mut phase = 0.0f64;
    let mut sums = [(0.0f64, 0.0f64); 2];
    for i in 0..GAP + WINDOW {
        for (w, sum) in sums.iter_mut().enumerate() {
            let at = i as i64 - (w * GAP) as i64;
            if (0..WINDOW as i64).contains(&at) {
                let hann = 0.5 - 0.5 * (TAU * at as f64 / WINDOW as f64).cos();
                let v = x[start + i] as f64 * hann;
                sum.0 += v * phase.cos();
                sum.1 -= v * phase.sin();
            }
        }
        phase += TAU * key_hz(key_at((start + i) as f32 / SR)) as f64 / SR as f64;
    }
    let turn = |(re, im): (f64, f64)| im.atan2(re);
    let mut drift = turn(sums[1]) - turn(sums[0]);
    drift -= TAU * (drift / TAU).round();
    let hz = drift / TAU / (GAP as f64 / SR as f64);
    let expected = key_hz(key_at(from + 0.375)) as f64;
    (1200.0 * (1.0 + hz / expected).log2()) as f32
}

/// Sharpness of the sharpest corner in the waveform. A click is a corner, whatever its size.
fn corner(x: &[f32]) -> f32 {
    x.windows(3)
        .fold(0.0, |m, w| m.max((w[0] - 2.0 * w[1] + w[2]).abs()))
}

fn play_patch(patch: &Patch, notes: &[(u8, u8)], secs: f32) -> (Vec<f32>, Vec<f32>) {
    let mut s = TrackSound::new(SR, patch);
    let n = (secs * SR) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    let (mut send_l, mut send_r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
    for (i, (key, vel)) in notes.iter().enumerate() {
        s.note_on(i as u32 + 1, *key, *vel);
    }
    for at in (0..n).step_by(MAX_BLOCK) {
        let end = (at + MAX_BLOCK).min(n);
        let len = end - at;
        s.render(
            &mut l[at..end],
            &mut r[at..end],
            &mut send_l[..len],
            &mut send_r[..len],
        );
    }
    (l, r)
}

/// Runs the same check on all three instruments with a few typical settings.
macro_rules! for_each_voice {
    ($check:ident) => {{
        $check::<ElectricVoice>("electric", ElectricParams::default());
        $check::<ElectricVoice>(
            "reed",
            ElectricParams {
                reed: 1.0,
                ..Default::default()
            },
        );
        $check::<GrandVoice>("grand", GrandParams::default());
        $check::<GrandVoice>(
            "open grand",
            GrandParams {
                felt: 0.0,
                shimmer: 0.6,
                ..Default::default()
            },
        );
        $check::<OrganVoice>(
            "organ",
            OrganParams {
                percussion: 0.5,
                ..Default::default()
            },
        );
    }};
}

// ---------------------------------------------------------------------------------------------
// Pitch
// ---------------------------------------------------------------------------------------------

#[test]
fn keys_are_in_tune_across_the_guitar_range() {
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        // Every key of a real piano is off by its own small amount, but never by more than anybody
        // could hear in a chord, and on the whole the instrument is in tune.
        let errors: Vec<f32> = (40..=88)
            .step_by(3)
            .map(|key| {
                let key = key as f32;
                let (l, _, _) = Take::new(key, 0.7).play::<V>(&p);
                pitch_error(&l, 0.2, |_| key)
            })
            .collect();
        let most = errors.iter().fold(0.0f32, |m, c| m.max(c.abs()));
        let mean = errors.iter().sum::<f32>() / errors.len() as f32;
        assert!(most < 3.0, "{name}: {errors:.1?} cents");
        assert!(mean.abs() < 0.8, "{name}: {mean:+.2} cents on average");
    }
    for_each_voice!(check);
}

/// Check pitch at common device rates so resampling cannot hide a tuning error.
#[test]
fn other_sample_rates_are_in_tune_too() {
    // Compare each keyboard voice against the same reference note.
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        for sr in [44100.0, 96000.0] {
            let mut v = V::new(sr);
            v.start(&p, 57.0, 0.7, 1);
            // Keep expression neutral so only the sample rate varies.
            let mods = VoiceMods {
                expr: 1.0,
                expr_end: 1.0,
                key: 57.0,
                key_end: 57.0,
                tone: 0.5,
                sustain: 0.5,
            };
            let (mut l, mut r) = (vec![0.0; 51200], vec![0.0; 51200]);
            for (l, r) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
                v.render(&p, &mods, l, r);
            }
            // Read as if it were 48 kHz, the note appears shifted by the ratio of the rates.
            let key = 57.0 + 12.0 * (SR / sr).log2();
            let cents = pitch_error(&l, 0.2, |_| key);
            assert!(cents.abs() < 3.0, "{name} at {sr} Hz: {cents:+.2} cents");
        }
    }
    for_each_voice!(check);
}

#[test]
fn pitch_follows_a_bend_while_it_moves_and_after() {
    // Up a whole tone over a second, like a slow string bend, then held.
    let bend = |t: f32| 2.0 * ((t - 0.2) / 1.0).clamp(0.0, 1.0);
    fn check<V: VoiceCore>(name: &str, p: V::Params, bend: impl Fn(f32) -> f32 + Copy) {
        for key in [45.0, 57.0, 71.0] {
            let take = Take {
                secs: 2.4,
                ..Take::new(key, 0.7)
            };
            let (l, _, _) = take.play_bent::<V>(&p, bend);
            let still = take.play::<V>(&p).0;
            for from in [0.3, 1.4] {
                // Against the same key without a bend, which has its own small error.
                let own = pitch_error(&still, from, |_| key);
                let cents = pitch_error(&l, from, |t| key + bend(t)) - own;
                assert!(
                    cents.abs() < 1.5,
                    "{name} key {key} from {from} s: {cents:+.2} cents"
                );
            }
        }
    }
    check::<ElectricVoice>("electric", ElectricParams::default(), bend);
    check::<GrandVoice>("grand", GrandParams::default(), bend);
    check::<OrganVoice>("organ", OrganParams::default(), bend);
}

#[test]
fn bending_is_smooth() {
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        let take = Take {
            secs: 1.2,
            ..Take::new(64.0, 0.7)
        };
        let still = take.play::<V>(&p).0;
        // Vibrato: a third of a semitone each way, six times a second, on top of a push upwards.
        let moving = take
            .play_bent::<V>(&p, |t| {
                1.0 * t + 0.33 * (std::f32::consts::TAU * 6.0 * t).sin()
            })
            .0;
        let (a, b) = (
            corner(seconds(&still, 0.3, 1.2)),
            corner(seconds(&moving, 0.3, 1.2)),
        );
        // A higher note bends the waveform a little more by itself: 1.3 semitones is 16 % squared.
        assert!(
            b < a * 1.45,
            "{name}: sharpest corner {b:.5} while bending, {a:.5} while still"
        );
    }
    for_each_voice!(check);
}

// ---------------------------------------------------------------------------------------------
// Touch and tone
// ---------------------------------------------------------------------------------------------

fn brightness<V: VoiceCore>(p: &V::Params, take: Take) -> f32 {
    lab::centroid(seconds(&take.play::<V>(p).0, 0.02, 0.4), SR)
}

#[test]
fn harder_playing_is_louder_and_brighter() {
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        for key in [40.0, 57.0, 76.0] {
            let takes = [0.27, 0.6, 1.0].map(|vel| Take::new(key, vel));
            let hz = takes.map(|t| brightness::<V>(&p, t));
            assert!(
                hz[0] < hz[1] && hz[1] < hz[2],
                "{name} key {key}: {hz:?} Hz"
            );
            let level = takes.map(|t| lab::db(lab::peak(&t.play::<V>(&p).0)));
            // Soft picking must stay audible, and hard picking must not jump out.
            assert!(
                (8.0..20.0).contains(&(level[2] - level[0])),
                "{name} key {key}: {level:?} dB"
            );
        }
    }
    check::<ElectricVoice>(
        "electric",
        ElectricParams {
            bark: 0.6,
            ..Default::default()
        },
    );
    check::<ElectricVoice>(
        "reed",
        ElectricParams {
            reed: 1.0,
            ..Default::default()
        },
    );
    check::<GrandVoice>("grand", GrandParams::default());
    check::<GrandVoice>(
        "felt grand",
        GrandParams {
            felt: 0.9,
            ..Default::default()
        },
    );
}

#[test]
fn the_pickup_growls_when_hit_hard_and_mellows_as_the_note_fades() {
    let p = ElectricParams {
        bark: 0.6,
        bell: 0.0,
        ..Default::default()
    };
    let growl = |vel: f32, from: f32| {
        let l = Take {
            secs: 3.0,
            ..Take::new(52.0, vel)
        }
        .play::<ElectricVoice>(&p)
        .0;
        let part = seconds(&l, from, from + 0.35);
        lab::level_at(part, SR, 2.0 * key_hz(52.0)) - lab::level_at(part, SR, key_hz(52.0))
    };
    let (soft, hard, faded) = (growl(0.3, 0.05), growl(1.0, 0.05), growl(1.0, 2.5));
    assert!(
        hard > soft + 6.5,
        "octave above: {soft:.1} dB soft, {hard:.1} dB hard"
    );
    // Soft picking must not sound like a test tone: the octave stays clearly audible.
    assert!(
        soft > -24.0,
        "octave above at {soft:.1} dB when played softly"
    );
    assert!(
        faded < hard - 3.0,
        "octave above: {hard:.1} dB fresh, {faded:.1} dB after 2.5 s"
    );
}

/// A held note, let go and struck again, on a whole instrument.
fn bank_take<V: VoiceCore + 'static>(
    p: V::Params,
    secs: f32,
    mut act: impl FnMut(&mut Poly<V>, usize),
) -> Vec<f32> {
    let mut bank = Poly::<V>::new(SR, 8, p, PlayStyle::default());
    let mut l = vec![0.0; (secs * SR) as usize / MAX_BLOCK * MAX_BLOCK];
    for (i, l) in l.chunks_mut(MAX_BLOCK).enumerate() {
        act(&mut bank, i);
        bank.render_add(l, &mut [0.0; MAX_BLOCK], 1.0, 1.0);
    }
    l
}

#[test]
fn a_ringing_tine_is_struck_again_not_doubled() {
    // With the pedal down the first note still rings when the second one lands.
    let mut most = 0;
    let play = |gap: usize, most: &mut usize| {
        bank_take::<ElectricVoice>(ElectricParams::default(), 1.2, |bank, i| {
            match i {
                0 => {
                    bank.pedal(true);
                    bank.note_on(1, 57.0, 0.7);
                }
                40 => bank.note_off(1),
                _ if i == gap => bank.note_on(2, 57.0, 0.7),
                _ => {}
            }
            *most = (*most).max(bank.active_voices());
        })
    };
    let peaks: Vec<f32> = [150, 151, 153, 156, 160]
        .map(|gap| {
            let x = play(gap, &mut most);
            let at = gap * MAX_BLOCK;
            assert!(corner(&x[at - 100..at + 100]) < 0.02, "no click");
            lab::db(lab::rms(&x[at + 1_000..at + 5_000]))
        })
        .to_vec();
    assert_eq!(most, 1, "one tine, one voice");
    let spread = peaks.iter().fold(f32::MIN, |m, x| m.max(*x))
        - peaks.iter().fold(f32::MAX, |m, x| m.min(*x));
    assert!(
        (0.3..4.5).contains(&spread),
        "repeats differ by {spread:.1} dB, depending on where the tine is caught"
    );
}

#[test]
fn the_pedal_wakes_the_other_strings_of_a_piano() {
    let after = |pedal: bool| {
        let x = bank_take::<GrandVoice>(GrandParams::default(), 2.0, |bank, i| match i {
            // Long enough for the noise of the pedal itself to be gone.
            0 => bank.pedal(pedal),
            200 => bank.note_on(1, 60.0, 0.9),
            275 => bank.pedal(false),
            276 => bank.note_off(1),
            _ => {}
        });
        // While the note is still held.
        let part = &x[250 * MAX_BLOCK..][..4096];
        (part.to_vec(), x)
    };
    let ((open, all), (shut, _)) = (after(true), after(false));
    let extra: Vec<f32> = open.iter().zip(&shut).map(|(a, b)| a - b).collect();
    let level = lab::db(lab::rms(&extra) / lab::rms(&shut));
    assert!(
        (-45.0..-10.0).contains(&level),
        "the other strings add {level:.0} dB"
    );
    assert!(lab::peak(&all[600 * MAX_BLOCK..]) < 3e-3, "dampers end it");
}

#[test]
fn every_key_that_joins_an_organ_chord_takes_from_the_others() {
    let level = |keys: &[f32]| {
        let x = bank_take::<OrganVoice>(OrganParams::default(), 1.0, |bank, i| {
            if i == 0 {
                (0..).zip(keys).for_each(|(n, k)| bank.note_on(n, *k, 0.8));
            }
        });
        lab::level_at(&x[16_000..], SR, key_hz(60.0))
    };
    let taken = level(&[60.0]) - level(&[60.0, 64.0, 67.0, 71.0, 74.0]);
    assert!((0.8..3.0).contains(&taken), "{taken:.1} dB");
}

#[test]
fn sound_settings_do_what_their_names_say() {
    let electric = |p: ElectricParams| Take::new(57.0, 0.8).play::<ElectricVoice>(&p).0;
    let base = ElectricParams {
        bell: 0.0,
        bark: 0.3,
        offset: 0.6,
        felt: 0.4,
        ..Default::default()
    };
    let octave = |x: &[f32]| {
        lab::level_at(seconds(x, 0.05, 0.4), SR, 440.0)
            - lab::level_at(seconds(x, 0.05, 0.4), SR, 220.0)
    };
    let round = octave(&electric(ElectricParams {
        offset: 1.0,
        ..base
    }));
    let hollow = octave(&electric(ElectricParams {
        offset: 0.0,
        ..base
    }));
    assert!(
        hollow > round + 15.0,
        "offset: octave {hollow:.1} dB hollow, {round:.1} dB round"
    );

    let ring = |x: &[f32]| lab::level_at(seconds(x, 0.01, 0.2), SR, 220.0 * 6.35);
    let bell = ring(&electric(ElectricParams { bell: 1.0, ..base })) - ring(&electric(base));
    assert!(bell > 10.0, "bell adds {bell:.1} dB at the overtone");

    // A reed is richer in the nasal range, around the fourth harmonic of this note.
    let nasal = |x: &[f32]| {
        lab::level_at(seconds(x, 0.05, 0.4), SR, 880.0)
            - lab::level_at(seconds(x, 0.05, 0.4), SR, 220.0)
    };
    let reed = nasal(&electric(ElectricParams { reed: 1.0, ..base })) - nasal(&electric(base));
    assert!(reed > 15.0, "reed adds {reed:.1} dB at the fourth harmonic");

    let grand = |felt: f32| {
        brightness::<GrandVoice>(
            &GrandParams {
                felt,
                ..Default::default()
            },
            Take::new(57.0, 0.8),
        )
    };
    assert!(
        grand(0.0) > 1.5 * grand(1.0),
        "felt darkens: {:.0} to {:.0} Hz",
        grand(0.0),
        grand(1.0)
    );
}

#[test]
fn tone_opens_every_instrument() {
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        let hz = [0.0, 0.5, 1.0].map(|tone| {
            brightness::<V>(
                &p,
                Take {
                    tone,
                    ..Take::new(64.0, 0.9)
                },
            )
        });
        assert!(hz[0] < hz[1] && hz[1] < hz[2], "{name}: {hz:?}");
    }
    for_each_voice!(check);
}

// ---------------------------------------------------------------------------------------------
// Decay and release
// ---------------------------------------------------------------------------------------------

#[test]
fn bass_rings_longer_than_treble() {
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        let secs = [40.0, 57.0, 76.0].map(|key| {
            let l = Take {
                secs: 3.0,
                ..Take::new(key, 0.7)
            }
            .play::<V>(&p)
            .0;
            lab::t60(&l, SR, 0.2, 2.5)
        });
        assert!(
            secs[0] > 1.15 * secs[1] && secs[1] > 1.15 * secs[2],
            "{name}: {secs:?} s"
        );
    }
    check::<ElectricVoice>("electric", ElectricParams::default());
    // Without shimmer, because slow beating between strings would disturb the measurement.
    check::<GrandVoice>(
        "grand",
        GrandParams {
            shimmer: 0.0,
            ..Default::default()
        },
    );
}

#[test]
fn notes_fade_in_two_stages_and_match_the_decay_setting() {
    // The late decay of A3 is the documented meaning of `decaySecs`.
    let l = Take {
        secs: 4.0,
        ..Take::new(57.0, 0.5)
    }
    .play::<ElectricVoice>(&ElectricParams::default())
    .0;
    let (early, late) = (lab::t60(&l, SR, 0.05, 0.6), lab::t60(&l, SR, 2.0, 3.8));
    assert!(
        early < 0.85 * late,
        "electric: {early:.1} s then {late:.1} s"
    );
    assert!(
        (late - 9.0).abs() < 1.0,
        "electric late decay {late:.1} s, asked for 9"
    );

    let p = GrandParams {
        shimmer: 0.0,
        felt: 1.0,
        ..Default::default()
    };
    let l = Take {
        secs: 7.0,
        ..Take::new(57.0, 0.5)
    }
    .play::<GrandVoice>(&p)
    .0;
    let (early, late) = (lab::t60(&l, SR, 0.05, 0.6), lab::t60(&l, SR, 4.5, 6.8));
    assert!(early < 0.75 * late, "grand: {early:.1} s then {late:.1} s");
    assert!(
        (late - 12.0).abs() < 2.0,
        "grand late decay {late:.1} s, asked for 12"
    );
}

#[test]
fn sustain_lengthens_ring_and_release() {
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        let gone = [0.0, 0.5, 1.0].map(|sustain| {
            let take = Take {
                hold: 0.5,
                secs: 6.0,
                sustain,
                ..Take::new(57.0, 0.8)
            };
            take.play::<V>(&p).2 - take.hold
        });
        assert!(
            gone[0] < gone[1] && gone[1] < gone[2],
            "{name} release: {gone:?} s"
        );
        // Tight means tight, and the voice always comes back for reuse.
        assert!(gone[0] < 0.6 && gone[2] < 3.0, "{name} release: {gone:?} s");
    }
    for_each_voice!(check);
}

#[test]
fn released_notes_fall_silent_quickly() {
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        for key in [40.0, 57.0, 76.0] {
            let l = Take {
                hold: 0.6,
                secs: 2.5,
                ..Take::new(key, 1.0)
            }
            .play::<V>(&p)
            .0;
            let before = lab::rms(seconds(&l, 0.5, 0.6));
            let after = lab::rms(seconds(&l, 1.2, 1.3));
            assert!(
                after < before * 0.001,
                "{name} key {key}: {:.0} dB 0.6 s after release",
                lab::db(after / before)
            );
        }
    }
    for_each_voice!(check);
}

/// Compare the outer drawbars to separate the swell pedal's high-frequency rolloff from gain.
#[test]
fn the_swell_pedal_takes_the_highs_first() {
    // Isolate the 8' and 1' wheels so neither click nor percussion affects the ratio.
    let organ = OrganParams {
        drawbars: [0, 0, 8, 0, 0, 0, 0, 0, 8],
        percussion: 0.0,
        click: 0.0,
        ..Default::default()
    };
    // Listen after the attack so the two drawbars have reached their steady levels.
    let balance = |expr| {
        // Measure the eighth harmonic relative to the fundamental of A4.
        let take = Take {
            expr,
            ..Take::new(69.0, 0.8)
        };
        let l = take.play::<OrganVoice>(&organ).0;
        let held = seconds(&l, 0.5, 1.5);
        lab::level_at(held, SR, 3520.0) - lab::level_at(held, SR, 440.0)
    };
    // Require a clearly audible change in the relative strength of the high wheel.
    let (full, soft) = (balance(1.0), balance(0.3));
    assert!(full > soft + 3.0, "{full:.2} vs {soft:.2} dB");
}

#[test]
fn an_organ_note_holds_steady_and_its_percussion_fades() {
    let steady = OrganParams {
        drawbars: [0, 0, 8, 0, 0, 0, 0, 0, 0],
        percussion: 0.0,
        ..Default::default()
    };
    let l = Take {
        secs: 5.0,
        ..Take::new(57.0, 0.7)
    }
    .play::<OrganVoice>(&steady)
    .0;
    let (a, b) = (
        lab::rms(seconds(&l, 0.5, 1.0)),
        lab::rms(seconds(&l, 4.5, 5.0)),
    );
    assert!(
        lab::db(b / a).abs() < 0.1,
        "changed by {:.2} dB in 4 s",
        lab::db(b / a)
    );

    let ping = OrganParams {
        percussion: 1.0,
        ..steady
    };
    let l = Take::new(57.0, 0.7).play::<OrganVoice>(&ping).0;
    let third = |from: f32| lab::level_at(seconds(&l, from, from + 0.18), SR, 659.3);
    assert!(
        third(0.0) > third(1.0) + 25.0,
        "percussion {:.0} dB then {:.0} dB",
        third(0.0),
        third(1.0)
    );
}

// ---------------------------------------------------------------------------------------------
// Clean signal
// ---------------------------------------------------------------------------------------------

#[test]
fn notes_start_and_stop_without_clicks() {
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        for key in [40.0, 57.0, 76.0] {
            for vel in [0.3, 1.0] {
                let hold = 0.5013;
                let (l, _, _) = Take {
                    hold,
                    secs: 2.0,
                    ..Take::new(key, vel)
                }
                .play::<V>(&p);
                let peak = lab::peak(&l);
                assert!(
                    l[0].abs() < 0.01 * peak,
                    "{name} key {key}: starts at {:.4} of peak",
                    l[0] / peak
                );
                // The steepest natural slope of a tone with harmonics up to about the tenth.
                let limit = 10.0 * std::f32::consts::TAU * key_hz(key) / SR + 0.02;
                let step = lab::max_step(&l) / peak;
                assert!(
                    step < limit,
                    "{name} key {key} vel {vel}: step {step:.3} of peak"
                );
                // Letting go must not add anything sharper than the ringing note had.
                let (ringing, released) =
                    (corner(seconds(&l, 0.3, 0.5)), corner(seconds(&l, 0.5, 2.0)));
                assert!(
                    released < ringing * 1.1 + 2e-4 * peak,
                    "{name} key {key} vel {vel}: {released:.6} vs {ringing:.6}"
                );
            }
        }
    }
    check::<ElectricVoice>("electric", ElectricParams::default());
    check::<ElectricVoice>(
        "reed",
        ElectricParams {
            reed: 1.0,
            ..Default::default()
        },
    );
    check::<GrandVoice>("grand", GrandParams::default());
    check::<OrganVoice>(
        "organ",
        OrganParams {
            click: 0.0,
            ..Default::default()
        },
    );
}

#[test]
fn loud_high_notes_do_not_alias() {
    // Worst case: everything that makes harmonics turned up, two octaves above the open high string.
    for reed in [0.0, 1.0] {
        let p = ElectricParams {
            bell: 0.0,
            bark: 1.0,
            offset: 0.2,
            felt: 0.0,
            reed,
            ..Default::default()
        };
        let hz = key_hz(91.3);
        let l = Take {
            tone: 1.0,
            ..Take::new(91.3, 1.0)
        }
        .play::<ElectricVoice>(&p)
        .0;
        let part = &l[14400..14400 + 32768];
        let spectrum = lab::spectrum(part);
        let bin = SR / 32768.0;
        // Everything between the harmonics is something the instrument did not play.
        let stray = spectrum
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                let f = *i as f32 * bin;
                f > 200.0 && (f - hz * (f / hz).round()).abs() > 40.0
            })
            .fold(0.0f32, |m, (_, v)| m.max(*v));
        let below = lab::db(stray) - lab::level_at(part, SR, hz);
        assert!(
            below < -75.0,
            "reed {reed}: loudest stray tone {below:.0} dB"
        );
    }
}

/// Stress every control so malformed notes cannot leave non-finite audio behind.
#[test]
fn hostile_input_never_breaks_the_sound() {
    // Sweep invalid control pairs for each voice to catch persistent filter damage.
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        let odd = [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -5.0,
            0.0,
            1.0,
            300.0,
        ];
        for sr in [8000.0, 44100.0, 192000.0] {
            let mut v = V::new(sr);
            let (mut l, mut r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
            for (i, a) in odd.iter().enumerate() {
                for b in odd {
                    v.start(&p, *a, b, i as u32);
                    for n in [1, 7, 128, 33, 0, 64] {
                        // Stress interpolation with the same hostile endpoints as pitch.
                        let mods = VoiceMods {
                            expr: *a,
                            expr_end: b,
                            key: *a,
                            key_end: b,
                            tone: *a,
                            sustain: b,
                        };
                        v.render(&p, &mods, &mut l[..n], &mut r[..n]);
                        if n == 128 {
                            v.release(&p, &mods);
                        }
                        let ok = l.iter().chain(&r).all(|x| x.is_finite() && x.abs() < 4.0);
                        assert!(ok, "{name} at {sr} Hz, key {a}, other {b}");
                    }
                }
            }
        }
    }
    for_each_voice!(check);
    let bad = f32::NAN;
    check::<ElectricVoice>(
        "electric, broken patch",
        ElectricParams {
            bell: bad,
            bark: 99.0,
            offset: bad,
            felt: -9.0,
            decay_secs: bad,
            reed: 7.0,
        },
    );
    check::<GrandVoice>(
        "grand, broken patch",
        GrandParams {
            felt: bad,
            noise: 50.0,
            shimmer: bad,
            width: -8.0,
            decay_secs: 0.0,
        },
    );
    check::<OrganVoice>(
        "organ, broken patch",
        OrganParams {
            drawbars: [255; 9],
            percussion: bad,
            click: 9.0,
            attack_ms: bad,
        },
    );
}

/// Compare the same take across block sizes so device buffers cannot change the music.
#[test]
fn block_size_does_not_change_the_sound() {
    // The browser and the desktop app ask for different block sizes.
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        let render = |block: usize| {
            let mut v = V::new(SR);
            v.start(&p, 57.0, 0.8, 9);
            // Hold expression steady to isolate block-size effects.
            let mods = VoiceMods {
                expr: 1.0,
                expr_end: 1.0,
                key: 57.0,
                key_end: 57.0,
                tone: 0.5,
                sustain: 0.5,
            };
            let (mut l, mut r) = (vec![0.0; 9600], vec![0.0; 9600]);
            for at in (0..9600).step_by(block) {
                let end = (at + block).min(9600);
                v.render(&p, &mods, &mut l[at..end], &mut r[at..end]);
            }
            l
        };
        let (a, b) = (render(128), render(48));
        let gap: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a - b).collect();
        let below = lab::db(lab::rms(&gap) / lab::rms(&a));
        assert!(below < -35.0, "{name}: differs by {below:.0} dB");
    }
    for_each_voice!(check);
}

/// Count memory traffic during playback to guard the real-time thread.
#[test]
fn playing_never_touches_the_allocator() {
    // Measure each voice after construction to exclude legitimate setup allocations.
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        let mut v = V::new(SR);
        let (mut l, mut r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
        let before = TRAFFIC.with(Cell::get);
        for note in 0..4 {
            v.start(&p, 45.0 + 9.0 * note as f32, 0.9, note);
            for i in 0..40 {
                // Use neutral expression while checking playback allocations.
                let mods = VoiceMods {
                    expr: 1.0,
                    expr_end: 1.0,
                    key: 57.0,
                    key_end: 57.0 + 0.01 * i as f32,
                    tone: 0.4,
                    sustain: 0.6,
                };
                if i == 20 {
                    v.release(&p, &mods);
                }
                v.render(&p, &mods, &mut l, &mut r);
            }
        }
        assert_eq!(TRAFFIC.with(Cell::get), before, "{name} allocated or freed");
    }
    for_each_voice!(check);
}

// ---------------------------------------------------------------------------------------------
// Speed
// ---------------------------------------------------------------------------------------------

#[test]
fn twelve_bending_voices_are_much_faster_than_real_time() {
    fn check<V: VoiceCore>(name: &str, p: V::Params) {
        let mut bank = Poly::<V>::new(SR, 12, p, PlayStyle::default());
        (0..12).for_each(|i| bank.note_on(i, 40.0 + 3.0 * i as f32, 0.8));
        let (mut l, mut r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
        // The best of several short runs, because other programs share this computer.
        let best = (0..8)
            .map(|run| {
                let start = std::time::Instant::now();
                for i in 0..60 {
                    (0..12).for_each(|n| bank.bend(n, 0.3 * ((run * 60 + i) as f32 * 0.1).sin()));
                    bank.render_add(&mut l, &mut r, 1.0, 1.0);
                }
                start.elapsed().as_secs_f32()
            })
            .fold(f32::MAX, f32::min);
        assert_eq!(bank.active_voices(), 12);
        let ratio = 60.0 * MAX_BLOCK as f32 / SR / best;
        println!("{name}: 12 bending voices render {ratio:.0}x faster than real time");
        assert!(
            ratio > if cfg!(debug_assertions) { 2.0 } else { 8.0 },
            "{name}: only {ratio:.1}x"
        );
    }
    for_each_voice!(check);
}

// ---------------------------------------------------------------------------------------------
// Factory sounds
// ---------------------------------------------------------------------------------------------

/// Lists every place where `file` has something that `known` does not, or a different value.
fn differences(
    at: &str,
    file: &serde_json::Value,
    known: &serde_json::Value,
    out: &mut Vec<String>,
) {
    use serde_json::Value::{Array, Number, Object};
    match (file, known) {
        (Object(a), Object(b)) => {
            for (k, v) in a {
                match b.get(k) {
                    Some(w) => differences(&format!("{at}.{k}"), v, w, out),
                    None => out.push(format!("{at}.{k} is not a field")),
                }
            }
            b.keys()
                .filter(|k| !a.contains_key(*k))
                .for_each(|k| out.push(format!("{at}.{k} is missing")));
        }
        (Array(a), Array(b)) if a.len() == b.len() => {
            a.iter()
                .zip(b)
                .enumerate()
                .for_each(|(i, (v, w))| differences(&format!("{at}[{i}]"), v, w, out));
        }
        (Number(a), Number(b)) if (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-5 => {}
        (a, b) if a == b => {}
        _ => out.push(format!("{at}: {file} was read as {known}")),
    }
}

#[test]
fn every_preset_field_is_understood() {
    let file: Vec<serde_json::Value> = serde_json::from_str(KEYS_JSON).unwrap();
    let mut wrong = vec![];
    for (raw, patch) in file.iter().zip(presets()) {
        differences(
            &patch.id,
            raw,
            &serde_json::to_value(&patch).unwrap(),
            &mut wrong,
        );
    }
    assert!(wrong.is_empty(), "{wrong:#?}");

    // The check itself has to notice a typo.
    let mut typo = file[0].clone();
    typo["layers"][0]["voice"]["felty"] = 1.into();
    let read: Patch = serde_json::from_value(typo.clone()).unwrap();
    differences(
        "typo",
        &typo,
        &serde_json::to_value(read).unwrap(),
        &mut wrong,
    );
    assert_eq!(wrong, ["typo.layers[0].voice.felty is not a field"]);
}

#[test]
fn presets_are_complete_and_sensible() {
    let all = presets();
    assert_eq!(
        all[0].id, "velvet-room",
        "the signature sound is the default"
    );
    for id in [
        "candlelight-grand",
        "midnight-tines",
        "suitcase-soul",
        "reed-and-smoke",
        "satin-keys",
        "slow-burn-organ",
        "sunday-organ",
    ] {
        assert!(all.iter().any(|p| p.id == id), "{id} is missing");
    }
    for (i, p) in all.iter().enumerate() {
        assert!(
            all[..i].iter().all(|q| q.id != p.id && q.name != p.name),
            "{} appears twice",
            p.id
        );
        assert!((1..=2).contains(&p.layers.len()), "{}", p.id);
        assert!(p.macros.iter().all(|m| (0.0..=1.0).contains(m)), "{}", p.id);
        assert!(
            (15..=70).contains(&p.blurb.len()) && p.blurb.ends_with('.'),
            "{}: {}",
            p.id,
            p.blurb
        );
        let organ = p
            .layers
            .iter()
            .any(|l| matches!(l.voice, VoiceParams::Organ(_)));
        assert_eq!(organ, p.category == rh_model::Category::Organ, "{}", p.id);
    }
}

#[test]
fn presets_play_at_sane_levels() {
    for patch in presets() {
        let peak = |notes: &[(u8, u8)]| {
            let (l, r) = play_patch(&patch, notes, 1.2);
            assert!(lab::finite(&l) && lab::finite(&r), "{}", patch.id);
            assert!(
                lab::dc(&l).abs() < 0.002,
                "{} has an offset of {}",
                patch.id,
                lab::dc(&l)
            );
            lab::db(lab::peak(&l).max(lab::peak(&r)))
        };
        // An organ holds its level where a piano dies away, so equally loud means a lower peak.
        let organ = patch.category == rh_model::Category::Organ;
        let quietest = if organ { -22.0 } else { -16.0 };
        for key in [40, 52, 64, 76, 88] {
            let forte = peak(&[(key, 110)]);
            assert!(
                (quietest..-3.0).contains(&forte),
                "{} key {key}: {forte:.1} dBFS",
                patch.id
            );
            // The softest a guitar sends still has to be heard.
            let soft = peak(&[(key, 20)]);
            assert!(
                soft > -38.0 && soft < forte,
                "{} key {key}: softest {soft:.1} dBFS",
                patch.id
            );
        }
        for chord in [
            [40, 52, 59, 64, 67],
            [57, 60, 64, 67, 71],
            [40, 45, 50, 55, 59],
        ] {
            let level = peak(&chord.map(|k| (k, 127)));
            // Five keys hit with full force at the same instant. What is left over is the master
            // limiter's business.
            assert!(level < 1.5, "{} chord {chord:?}: {level:.1} dBFS", patch.id);
        }
    }
}
