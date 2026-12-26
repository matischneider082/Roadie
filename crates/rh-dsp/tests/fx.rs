//! The effects and the track chain, heard from outside: levels, tails, clicks and real-time safety.

use rh_dsp::fx::{
    amp::Amp, cab::Cab, echo::Echo, motion::Motion, room::Room, squash::Squash, swap::Swap,
};
use rh_dsp::{find_patch, Click, Limiter, Reverb, TrackSound, MAX_BLOCK};
use rh_lab as lab;
use rh_model::{
    AmpKind, AmpMod, Bypass, CabKind, CompKind, Dirt, DirtKind, EchoKind, LiveParams, MicKind,
    MotionKind, Patch, Shape, SpaceKind, VoiceParams, MACRO_NAMES,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

const SR: f32 = 48_000.0;
const CEILING: f32 = 0.966_1; // -0.3 dBFS
/// Every modulation path must survive live changes and silent blocks.
const MOTIONS: [MotionKind; 10] = [
    MotionKind::None,
    MotionKind::Tremolo,
    MotionKind::AutoPan,
    MotionKind::Chorus,
    MotionKind::Rotary,
    MotionKind::Phaser,
    MotionKind::Flanger,
    MotionKind::Wah,
    MotionKind::Vibrato,
    MotionKind::MicroPitch,
];

// ---------------------------------------------------------------- helpers

/// Counts heap use on this thread, to prove that the audio path has none.
struct Counting;

thread_local! {
    static HEAP_CALLS: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    let _ = HEAP_CALLS.try_with(|c| c.set(c.get() + 1));
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        System.alloc(layout)
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        System.alloc_zeroed(layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        System.realloc(ptr, layout, new_size)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        System.dealloc(ptr, layout)
    }
}

#[global_allocator]
static HEAP: Counting = Counting;

fn sine(hz: f32, level: f32, frames: usize) -> Vec<f32> {
    let step = hz as f64 / SR as f64 * std::f64::consts::TAU;
    (0..frames)
        .map(|i| level * (i as f64 * step).sin() as f32)
        .collect()
}

fn noise(level: f32, frames: usize, seed: u32) -> Vec<f32> {
    let mut x = seed | 1;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as i32 as f32 / 2_147_483_648.0
    };
    (0..frames).map(|_| next() * level).collect()
}

/// Loudest 5 ms above 9 kHz, where clicks and zipper noise show and soft keys do not.
fn fizz(x: &[f32]) -> f32 {
    let mut y = x.to_vec();
    for _ in 0..4 {
        let (mut last_x, mut last_y) = (y[0], 0.0);
        for v in &mut y {
            let x = *v;
            last_y = 0.35 * (last_y + x - last_x);
            last_x = x;
            *v = last_y;
        }
    }
    lab::db(y[4800..].chunks(240).map(lab::rms).fold(0.0, f32::max))
}

struct Take {
    l: Vec<f32>,
    r: Vec<f32>,
    send: Vec<f32>,
}

/// Render `secs` in blocks of `block`, calling `act` with the start frame before each one.
fn take(
    patch: &Patch,
    secs: f32,
    block: usize,
    mut act: impl FnMut(&mut TrackSound, usize),
) -> Take {
    let mut sound = TrackSound::new(SR, patch);
    let frames = (secs * SR) as usize;
    let [mut l, mut r, mut a, mut b] = [(); 4].map(|_| vec![0.0; frames]);
    for at in (0..frames).step_by(block) {
        act(&mut sound, at);
        let part = at..(at + block).min(frames);
        sound.render(
            &mut l[part.clone()],
            &mut r[part.clone()],
            &mut a[part.clone()],
            &mut b[part],
        );
    }
    Take { l, r, send: a }
}

const AMPS: [AmpKind; 19] = [
    AmpKind::None,
    AmpKind::Suitcase,
    AmpKind::Tweed,
    AmpKind::Clean,
    AmpKind::Chime,
    AmpKind::Stack,
    AmpKind::Modern,
    AmpKind::Bass,
    AmpKind::Tape,
    AmpKind::Radio,
    AmpKind::SmallStudio,
    AmpKind::Plexi,
    AmpKind::Boutique,
    AmpKind::JazzSolid,
    AmpKind::California,
    AmpKind::BritishHigh,
    AmpKind::Rectifier,
    AmpKind::Stoner,
    AmpKind::Acoustic,
];

/// The default sound straight into the desk, with this effect and these knobs.
fn velvet(motion: MotionKind, macros: [f32; 6]) -> Patch {
    Patch {
        motion,
        macros,
        shape: Shape::default(),
        ..find_patch("velvet-room").unwrap().clone()
    }
}

/// The same with every part of the shape in use.
fn shaped(amp: AmpKind, macros: [f32; 6]) -> Patch {
    let shape = Shape {
        amp,
        low: 0.4,
        mid: -0.5,
        mid_hz: 700.0,
        high: 0.3,
        squash: 0.6,
        room: 0.6,
        width: 0.8,
        ..Shape::default()
    };
    Patch {
        shape,
        ..velvet(MotionKind::None, macros)
    }
}

/// Exercise all seven dirt circuits as well as the empty slot.
const DIRTS: [DirtKind; 8] = [
    DirtKind::None,
    DirtKind::Overdrive,
    DirtKind::Distortion,
    DirtKind::Fuzz,
    DirtKind::Boost,
    DirtKind::Transparent,
    DirtKind::Rodent,
    DirtKind::OctaveFuzz,
];

/// Every part of the pedalboard in use, on a smooth sound.
fn board(dirt: DirtKind, amp: AmpKind, motion: MotionKind) -> Patch {
    Patch {
        motion,
        dirt: Dirt {
            kind: dirt,
            amount: 0.4,
            tone: 0.4,
        },
        ..shaped(amp, [0.4, 0.4, 0.5, 0.5, 0.4, 0.8])
    }
}

/// The six footswitches one at a time, in the order of the board.
fn switches() -> [Bypass; 6] {
    let on = Bypass::default();
    [
        Bypass {
            leveler: true,
            ..on
        },
        Bypass { dirt: true, ..on },
        Bypass { amp: true, ..on },
        Bypass { motion: true, ..on },
        Bypass { echo: true, ..on },
        Bypass { space: true, ..on },
    ]
}

/// Play a chord and turn the sound into each of `steps` in turn, every `every` seconds.
fn retuned(first: &Patch, steps: &[Patch], every: f32) -> Take {
    let mut coming: Vec<TrackSound> = steps.iter().map(|p| TrackSound::new(SR, p)).collect();
    let every = ((every * SR) as usize).next_multiple_of(128);
    take(
        first,
        every as f32 / SR * (steps.len() + 1) as f32,
        128,
        |s, at| {
            if at == 0 {
                [45, 57, 64]
                    .iter()
                    .for_each(|k| s.note_on(*k as u32, *k, 90));
            } else if at % every == 0 {
                let before = s.active_voices();
                let i = at / every - 1;
                assert!(TrackSound::can_retune(
                    if i == 0 { first } else { &steps[i - 1] },
                    &steps[i]
                ));
                s.retune(&mut coming[i]);
                assert_eq!(s.active_voices(), before, "no note is cut");
            }
        },
    )
}

fn echo_room(x: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
    let mut room = Reverb::new(SR);
    for ((x, l), r) in x
        .chunks(MAX_BLOCK)
        .zip(l.chunks_mut(MAX_BLOCK))
        .zip(r.chunks_mut(MAX_BLOCK))
    {
        room.process_add(x, x, l, r);
    }
    (l, r)
}

// ---------------------------------------------------------------- track chain

#[test]
fn turning_any_knob_while_a_note_sounds_is_clean() {
    for motion in MOTIONS {
        let patch = velvet(motion, [0.4, 0.0, 0.0, 0.0, 0.0, 0.8]);
        for (knob, name) in MACRO_NAMES.iter().enumerate() {
            let y = take(&patch, 1.6, MAX_BLOCK, |s, at| {
                if at == 0 {
                    s.note_on(1, 57, 100);
                }
                // The worst case: full swings, several times a second.
                if at > 24_000 && at % 6_400 == 0 {
                    s.set_macro(knob, ((at / 6_400) % 2) as f32);
                }
            });
            // The note itself is around -20 dB.
            for (what, x) in [("left", &y.l), ("right", &y.r), ("send", &y.send)] {
                assert!(
                    fizz(&x[14_400..]) < -72.0,
                    "{motion:?}, {name}, {what}: {} dB",
                    fizz(&x[14_400..])
                );
            }
        }
    }
}

#[test]
fn a_neutral_shape_changes_not_one_bit() {
    let mut patch = velvet(MotionKind::None, [0.5, 0.0, 0.0, 0.3, 0.0, 0.5]);
    patch.layers.truncate(1);
    patch.layers[0].level = 1.0;
    patch.gain_db = 0.0;
    let track = take(&patch, 1.0, 128, |s, at| {
        if at == 0 {
            s.note_on(1, 57, 100);
        }
    });
    // The bare voice, without any track around it.
    let mut bank = rh_dsp::voices::make_bank(SR, &patch.layers[0].voice, patch.play);
    bank.set_macros(0.5, 0.5);
    let vel = (100.0f32 / 127.0).powf(patch.play.velocity_curve);
    bank.note_on(1, 57.0, vel);
    let (mut l, mut r) = (vec![0.0; track.l.len()], vec![0.0; track.l.len()]);
    for (l, r) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
        // Panned to the centre is unity, up to rounding.
        let centre = std::f32::consts::SQRT_2 * std::f32::consts::FRAC_PI_4.cos();
        let side = std::f32::consts::SQRT_2 * std::f32::consts::FRAC_PI_4.sin();
        bank.render_add(l, r, centre, side);
    }
    assert!(lab::peak(&l) > 0.01);
    assert_eq!(track.l, l);
    assert_eq!(track.r, r);
}

#[test]
fn every_shape_sounds_and_stays_as_loud() {
    let play = |patch: &Patch| {
        let y = take(patch, 2.0, 128, |s, at| {
            if at == 0 {
                [45, 52, 60, 64, 67]
                    .iter()
                    .for_each(|k| s.note_on(*k as u32, *k, 80));
            }
        });
        assert!(lab::finite(&y.l) && lab::finite(&y.r));
        lab::loudness(&y.l, &y.r, SR)
    };
    // Preserve the exact legacy steady-chord bounds on the original 10 amp heads,
    // and check the 9 new guitar-calibrated historic heads are finite and audible on dark keys.
    let legacy = &AMPS[..10];
    for drive in [0.0, 0.5, 1.0] {
        let knobs = [0.5, drive, 0.0, 0.0, 0.0, 0.5];
        let plain = play(&velvet(MotionKind::None, knobs));
        for &amp in &AMPS {
            let patch = Patch {
                shape: Shape {
                    amp,
                    ..Shape::default()
                },
                ..velvet(MotionKind::None, knobs)
            };
            let change = play(&patch) - plain;
            let slack = if legacy.contains(&amp) {
                // A radio has no bass to give back, so a chord loses more.
                if amp == AmpKind::Radio {
                    6.0
                } else {
                    4.0
                }
            } else {
                // High-gain guitar heads cut pre-gain bass and boost upper mids, where dark keys sit low.
                9.0
            };
            assert!(change.abs() < slack, "{amp:?} at {drive}: {change:+.1} dB");
        }
    }
    // Verify all 19 heads stay tightly matched on an electric guitar chord across drives.
    let guitar_base = find_patch("soft-electric").unwrap().clone();
    for drive in [0.0, 0.5, 1.0] {
        let knobs = [0.5, drive, 0.0, 0.0, 0.0, 0.5];
        let dry = Patch {
            motion: MotionKind::None,
            macros: knobs,
            shape: Shape::default(),
            ..guitar_base.clone()
        };
        let plain = play(&dry);
        for amp in AMPS {
            let patch = Patch {
                shape: Shape {
                    amp,
                    ..Shape::default()
                },
                ..dry.clone()
            };
            let change = play(&patch) - plain;
            let slack = if amp == AmpKind::Radio { 6.0 } else { 4.0 };
            assert!(
                change.abs() < slack,
                "guitar {amp:?} at {drive}: {change:+.1} dB"
            );
        }
    }
}

#[test]
fn turning_drive_on_every_amplifier_is_clean() {
    for amp in AMPS {
        let y = take(
            &shaped(amp, [0.4, 0.0, 0.0, 0.0, 0.0, 0.8]),
            1.6,
            128,
            |s, at| {
                if at == 0 {
                    s.note_on(1, 57, 100);
                }
                if at > 24_000 && at % 6_400 == 0 {
                    s.set_macro(1, ((at / 6_400) % 2) as f32);
                }
            },
        );
        assert!(
            fizz(&y.l[14_400..]) < -64.0,
            "{amp:?}: {} dB",
            fizz(&y.l[14_400..])
        );
    }
}

#[test]
fn every_dirt_and_amp_keeps_the_loudness_of_the_track() {
    let play = |patch: &Patch| {
        let y = take(patch, 2.0, 128, |s, at| {
            if at == 0 {
                [45, 52, 60, 64, 67]
                    .iter()
                    .for_each(|k| s.note_on(*k as u32, *k, 80));
            }
        });
        lab::loudness(&y.l, &y.r, SR)
    };
    for amp in [
        AmpKind::None,
        AmpKind::Clean,
        AmpKind::Stack,
        AmpKind::Modern,
    ] {
        let of = |kind| {
            let mut patch = board(kind, amp, MotionKind::None);
            patch.shape = Shape {
                amp,
                ..Shape::default()
            };
            patch.macros = [0.5, 0.4, 0.0, 0.0, 0.0, 0.5];
            play(&patch)
        };
        let plain = of(DirtKind::None);
        for kind in DIRTS {
            let change = of(kind) - plain;
            // Matched for guitars; a piano has more bass to lose.
            assert!(change.abs() < 5.0, "{kind:?} into {amp:?}: {change:+.1} dB");
        }
    }
}

#[test]
fn footswitches_never_click_and_change_the_level_smoothly() {
    let on = board(DirtKind::Overdrive, AmpKind::Tweed, MotionKind::Chorus);
    for bypass in switches() {
        let off = Patch {
            bypass,
            ..on.clone()
        };
        let y = retuned(&on, &[off.clone(), on.clone(), off, on.clone()], 0.4);
        let same = retuned(&on, &[on.clone(), on.clone(), on.clone(), on.clone()], 0.4);
        for (what, x, plain) in [
            ("left", &y.l, &same.l),
            ("right", &y.r, &same.r),
            ("send", &y.send, &same.send),
        ] {
            let (now, usual) = (fizz(&x[9_600..]), fizz(&plain[9_600..]));
            assert!(
                now < usual.max(-74.0) + 3.0,
                "{bypass:?}, {what}: {now:.0} dB, usually {usual:.0}"
            );
        }
        // Loudness of 20 ms never leaps, neither up nor down.
        let level: Vec<f32> = y.l[4_800..]
            .chunks(960)
            .map(|c| lab::db(lab::rms(c)))
            .collect();
        for (i, w) in level.windows(2).enumerate() {
            assert!((w[1] - w[0]).abs() < 5.0, "{bypass:?} at {i}: {w:?}");
        }
    }
}

#[test]
fn all_switched_off_is_the_bare_instrument() {
    let on = board(DirtKind::Fuzz, AmpKind::Stack, MotionKind::Flanger);
    let all = Bypass {
        leveler: true,
        dirt: true,
        amp: true,
        motion: true,
        echo: true,
        space: true,
    };
    let mut off = Patch {
        bypass: all,
        ..on.clone()
    };
    // Width has no switch.
    off.shape.width = 0.5;
    let mut on = on;
    on.shape.width = 0.5;
    let bare = Patch {
        gain_db: off.gain_db,
        ..velvet(MotionKind::None, [0.4, 0.0, 0.0, 0.0, 0.0, 0.8])
    };
    let play = |patch: &Patch, change: Option<&Patch>| {
        let mut new = change.map(|p| TrackSound::new(SR, p));
        take(patch, 9.0, 128, |s, at| {
            if at == 0 {
                s.set_tempo(200.0);
                s.note_on(1, 45, 100);
            }
            if at == 12_800 {
                if let Some(new) = &mut new {
                    s.retune(new);
                }
            }
        })
    };
    let (plain, from_the_start, later) =
        (play(&bare, None), play(&off, None), play(&on, Some(&off)));
    assert_eq!(plain.l, from_the_start.l);
    assert_eq!(lab::peak(&from_the_start.send), 0.0);
    // Echo and room ring out first, and then it is the same bit for bit.
    let end = 8 * 48_000;
    assert!(lab::peak(&plain.l[end..]) > 1e-4, "still sounding");
    assert_eq!(plain.l[end..], later.l[end..]);
    assert_eq!(lab::peak(&later.send[end..]), 0.0);
}

#[test]
fn exchanging_dirt_amp_or_motion_while_playing_is_clean() {
    let first = board(DirtKind::None, AmpKind::None, MotionKind::None);
    let dirts = DIRTS.map(|k| board(k, AmpKind::None, MotionKind::None));
    let amps = AMPS.map(|k| board(DirtKind::None, k, MotionKind::None));
    let motions = MOTIONS.map(|k| board(DirtKind::None, AmpKind::None, k));
    for steps in [&dirts[..], &amps[..], &motions[..]] {
        // Forwards, backwards, and in a hurry: a hundred and more exchanges per second.
        let there_and_back: Vec<Patch> = steps.iter().chain(steps.iter().rev()).cloned().collect();
        for every in [0.25, 0.005] {
            let y = retuned(&first, &there_and_back, every);
            assert!(lab::finite(&y.l) && lab::finite(&y.r));
            // Distortion has some top of its own.
            let most = steps
                .iter()
                .map(|p| fizz(&retuned(p, std::slice::from_ref(p), 0.3).l))
                .fold(-74.0, f32::max);
            if y.l.len() > 9_600 {
                let now = fizz(&y.l);
                let what = steps.iter().map(|p| (p.dirt.kind, p.shape.amp, p.motion));
                assert!(
                    now < most + 3.0,
                    "{now:.0} against {most:.0} dB, every {every} s: {:?}",
                    what.collect::<Vec<_>>()
                );
            }
        }
    }
}

#[test]
fn a_retuned_sound_ends_up_like_a_new_one() {
    let first = board(DirtKind::Fuzz, AmpKind::Radio, MotionKind::None);
    let mut plain = velvet(MotionKind::None, [0.5, 0.3, 0.0, 0.2, 0.0, 0.8]);
    plain.gain_db = -3.0;
    let mut soft = board(DirtKind::Overdrive, AmpKind::Tweed, MotionKind::None);
    (soft.shape.room, soft.shape.squash, soft.shape.width) = (0.2, 0.3, 0.3);
    (soft.layers[0].level, soft.layers[0].pan) = (0.4, 0.6);
    soft.macros[4] = 0.0;
    for goal in [plain, soft, first.clone()] {
        // Its voices do not matter.
        let mut other_voices = goal.clone();
        for layer in &mut other_voices.layers {
            layer.voice = VoiceParams::Organ(Default::default());
        }
        let mut new = TrackSound::new(SR, &other_voices);
        let changed = take(&first, 6.0, 128, |s, at| match at {
            0 => s.note_on(1, 45, 100),
            12_800 => s.retune(&mut new),
            _ => {}
        });
        let fresh = take(&goal, 6.0, 128, |s, at| {
            if at == 0 {
                s.note_on(1, 45, 100);
            }
        });
        // Echoes of the fuzz are still around if there is an echo; everything else has settled.
        let from = 5 * 48_000;
        let apart = lab::loudness(&changed.l[from..], &changed.r[from..], SR)
            - lab::loudness(&fresh.l[from..], &fresh.r[from..], SR);
        assert!(apart.abs() < 0.6, "{:?}: {apart:+.2} dB", goal.shape.amp);
    }
}

#[test]
fn a_guitar_at_the_input_goes_through_the_pedalboard() {
    let mut patch = board(DirtKind::Overdrive, AmpKind::Chime, MotionKind::Wah);
    patch.layers.truncate(1);
    patch.layers[0].voice = VoiceParams::Live(LiveParams {
        gain_db: 0.0,
        gate: 0.3,
    });
    let string = |i: usize| {
        let t = (i % 24_000) as f32 / SR;
        0.3 * (t * 146.8 * std::f32::consts::TAU).sin() * (-3.0 * t).exp()
    };
    let y = take(&patch, 3.0, 128, |s, at| {
        assert!(s.wants_input());
        let x: Vec<f32> = (at..at + 128)
            .map(|i| if i < 72_000 { string(i) } else { 0.0 })
            .collect();
        s.input(&x, &x);
        if !(72_000..96_000).contains(&at) {
            assert_eq!(s.active_voices(), (at < 72_000) as usize, "at {at}");
        }
        if at == 48_000 / 128 * 128 {
            // Everything goes quiet, and comes back with the string: nobody plays notes here.
            s.kill();
        }
    });
    let level = |at: f32| lab::db(lab::rms(&y.l[(at * SR) as usize..][..4_800]));
    assert!(
        level(0.6) > -36.0 && level(1.1) > -36.0,
        "{} {}",
        level(0.6),
        level(1.1)
    );
    // Without an input it is silent, and notes do nothing.
    let silent = take(&patch, 0.5, 128, |s, _| s.note_on(1, 60, 100));
    assert_eq!(lab::peak(&silent.l), 0.0);
}

#[test]
fn shapes_do_not_depend_on_the_block_size() {
    for amp in AMPS {
        let patch = shaped(amp, [0.5, 0.5, 0.0, 0.0, 0.0, 0.5]);
        let play = |block| {
            take(&patch, 0.6, block, |s, at| {
                if at == 0 {
                    s.note_on(1, 45, 90);
                    s.note_on(2, 64, 90);
                }
            })
        };
        let whole = play(128);
        for block in [7, 64] {
            let part = play(block);
            let gap: Vec<f32> = whole.l.iter().zip(&part.l).map(|(a, b)| a - b).collect();
            let gap = lab::db(lab::rms(&gap) / lab::rms(&whole.l));
            assert!(
                gap < -36.0,
                "{amp:?} in blocks of {block}: {gap:.0} dB apart"
            );
        }
    }
}

#[test]
fn block_size_does_not_change_the_sound() {
    for motion in MOTIONS {
        let patch = velvet(motion, [0.5, 0.4, 0.6, 0.4, 0.5, 0.5]);
        // Every size divides this frame, so the gestures land on the same sample.
        let turn = 128 * 7 * 20;
        let play = |block| {
            take(&patch, 1.0, block, |s, at| {
                if at == 0 {
                    [45, 60, 64]
                        .iter()
                        .for_each(|k| s.note_on(*k as u32, *k, 90));
                }
                if at == turn {
                    s.set_macros([0.5, 0.9, 0.2, 0.8, 0.2, 0.5]);
                    s.set_tempo(132.0);
                }
            })
        };
        let whole = play(128);
        for block in [1, 7, 64] {
            let part = play(block);
            let gap: Vec<f32> = whole.l.iter().zip(&part.l).map(|(a, b)| a - b).collect();
            let gap = lab::db(lab::rms(&gap) / lab::rms(&whole.l));
            assert!(
                gap < -40.0,
                "{motion:?} in blocks of {block}: {gap:.0} dB apart"
            );
        }
    }
}

#[test]
fn echo_answers_in_time_and_only_when_asked() {
    let pluck = |echo: f32| {
        take(
            &velvet(MotionKind::None, [0.5, 0.0, 0.0, 0.0, echo, 0.0]),
            2.0,
            128,
            |s, at| match at {
                0 => {
                    s.set_tempo(120.0);
                    s.note_on(1, 72, 110);
                }
                4_864 => s.note_off(1),
                _ => {}
            },
        )
    };
    let (dry, wet) = (pluck(0.0), pluck(0.7));
    let added = |t: &Take, at: f32| {
        let i = (at * SR) as usize;
        let gap =
            |x: &[f32], y: &[f32]| -> Vec<f32> { x.iter().zip(y).map(|(a, b)| a - b).collect() };
        (
            lab::db(lab::rms(&gap(&t.l[i..i + 2_400], &dry.l[i..i + 2_400]))),
            lab::db(lab::rms(&gap(&t.r[i..i + 2_400], &dry.r[i..i + 2_400]))),
        )
    };
    // At 120 bpm a dotted eighth is 375 ms and a quarter 500 ms.
    assert!(
        added(&wet, 0.3).0 < -90.0,
        "nothing before the first repeat"
    );
    assert!(
        added(&wet, 0.385).0 > -40.0 && added(&wet, 0.385).1 < -90.0,
        "left answers first"
    );
    assert!(added(&wet, 0.51).1 > -45.0, "then right");
}

#[test]
fn kill_stops_everything_quickly_and_for_good() {
    let knobs = [0.5, 0.5, 0.8, 1.0, 1.0, 1.0];
    let sounds = [velvet(MotionKind::Chorus, knobs)]
        .into_iter()
        .chain(AMPS.map(|amp| shaped(amp, knobs)));
    for patch in sounds {
        let y = take(&patch, 3.0, 64, |s, at| {
            if at == 0 {
                s.set_tempo(140.0);
                [40, 52, 59, 64]
                    .iter()
                    .for_each(|k| s.note_on(*k as u32, *k, 110));
            }
            if at == 48_000 {
                s.kill();
            }
        });
        let amp = patch.shape.amp;
        assert!(lab::peak(&y.l[47_000..48_000]) > 0.05, "was sounding");
        for x in [&y.l, &y.r, &y.send] {
            assert_eq!(
                lab::peak(&x[48_600..]),
                0.0,
                "{amp:?}: gone within 12 ms, for good"
            );
            assert!(fizz(x) < -40.0, "{amp:?}: a click of {} dB", fizz(x));
        }
    }
}

#[test]
fn the_room_rings_out_after_the_last_note() {
    // The track must not fall asleep while echoes are still on their way.
    let y = take(
        &shaped(AmpKind::None, [0.5, 0.0, 0.0, 0.0, 0.0, 0.0]),
        2.5,
        128,
        |s, at| match at {
            0 => s.note_on(1, 60, 110),
            9_600 => s.note_off(1),
            _ => {}
        },
    );
    let end = y.l.iter().rposition(|x| *x != 0.0).unwrap();
    assert!(end < 110_000, "it does end");
    assert!(lab::peak(&y.l[end - 128..=end]) < 2e-5, "without a cut");
}

#[test]
fn a_note_right_after_kill_speaks_at_once() {
    let patch = velvet(MotionKind::Chorus, [0.5, 0.3, 0.5, 0.3, 0.0, 0.5]);
    let start = |kill: bool| {
        take(&patch, 0.6, 128, |s, at| {
            if at == 0 && kill {
                s.note_on(1, 45, 110);
            }
            if at == 12_800 {
                if kill {
                    s.kill();
                }
                s.note_on(2, 69, 110);
            }
        })
    };
    let (fresh, after) = (start(false), start(true));
    // Leave out the first 5 ms, where the old note is still fading.
    let level = |t: &Take| lab::rms(&t.l[13_040..15_000]);
    let change = lab::db(level(&after) / level(&fresh));
    assert!(change.abs() < 1.5, "{change} dB");
}

#[test]
fn layers_pan_at_constant_power() {
    let power = |pan: f32| {
        let mut patch = velvet(MotionKind::None, [0.5, 0.0, 0.0, 0.0, 0.0, 0.5]);
        patch.layers.truncate(1);
        patch.layers[0].pan = pan;
        let y = take(&patch, 0.5, 128, |s, at| {
            if at == 0 {
                s.note_on(1, 60, 100);
            }
        });
        (lab::rms(&y.l).powi(2), lab::rms(&y.r).powi(2))
    };
    let (l, r) = power(0.0);
    for pan in [-1.0, -0.4, 0.7, 1.0] {
        let (a, b) = power(pan);
        assert!((lab::db((a + b) / (l + r)) / 2.0).abs() < 0.3, "pan {pan}");
        assert!((a > b) == (pan < 0.0));
    }
    let (a, b) = power(-1.0);
    assert!(b < a * 1e-6, "hard left");
}

#[test]
fn space_only_changes_the_send() {
    let play = |space: f32| {
        take(
            &velvet(MotionKind::AutoPan, [0.5, 0.2, 0.3, space, 0.0, 0.5]),
            0.5,
            128,
            |s, at| {
                if at == 0 {
                    s.note_on(1, 60, 100);
                }
            },
        )
    };
    let (none, some, full) = (play(0.0), play(0.3), play(1.0));
    assert_eq!(none.l, full.l);
    assert_eq!(lab::peak(&none.send), 0.0);
    assert_eq!(full.send, full.l);
    let level = lab::db(lab::rms(&some.send) / lab::rms(&full.send));
    assert!((-16.0..-10.0).contains(&level), "{level}");
}

#[test]
fn bad_numbers_from_outside_are_ignored() {
    let y = take(
        &velvet(MotionKind::Phaser, [0.5; 6]),
        1.0,
        128,
        |s, at| match at {
            0 => s.note_on(1, 60, 100),
            12_800 => {
                s.set_macro(2, f32::NAN);
                s.set_macro(99, 1.0);
                s.set_macros([f32::INFINITY; 6]);
                s.set_tempo(f32::NAN);
                s.bend(1, f32::NAN);
                s.expression(1, f32::NEG_INFINITY);
            }
            _ => {}
        },
    );
    assert!(lab::finite(&y.l) && lab::finite(&y.send));
    assert!(lab::rms(&y.l[40_000..]) > 1e-3, "still playing");
}

#[test]
fn every_sample_rate_works() {
    for sr in [44_100.0, 96_000.0, 192_000.0] {
        let sounds = MOTIONS
            .map(|motion| velvet(motion, [0.6; 6]))
            .into_iter()
            .chain(AMPS.map(|amp| shaped(amp, [0.6; 6])));
        for patch in sounds {
            let (motion, amp) = (patch.motion, patch.shape.amp);
            let mut sound = TrackSound::new(sr, &patch);
            let mut room = Reverb::new(sr);
            sound.set_tempo(40.0);
            (0..6).for_each(|i| sound.note_on(i, 40 + 5 * i as u8, 110));
            let mut loudest = 0.0f32;
            for _ in 0..(sr as usize * 2 / MAX_BLOCK) {
                let [mut l, mut r, mut a, mut b] = [[0.0; MAX_BLOCK]; 4];
                sound.render(&mut l, &mut r, &mut a, &mut b);
                room.process_add(&a, &b, &mut l, &mut r);
                assert!(lab::finite(&l) && lab::finite(&r));
                loudest = loudest.max(lab::peak(&l)).max(lab::peak(&r));
            }
            assert!(
                (0.05..4.0).contains(&loudest),
                "{motion:?}, {amp:?} at {sr}: {loudest}"
            );
        }
    }
}

#[test]
fn the_audio_path_never_touches_the_heap() {
    let sounds = MOTIONS
        .map(|motion| velvet(motion, [0.5; 6]))
        .into_iter()
        .chain(AMPS.map(|amp| shaped(amp, [0.5; 6])));
    for patch in sounds {
        let motion = (patch.motion, patch.shape.amp);
        let mut sound = TrackSound::new(SR, &patch);
        let mut others: Vec<TrackSound> = DIRTS
            .iter()
            .zip(AMPS)
            .zip(MOTIONS)
            .map(|((dirt, amp), motion)| {
                let mut patch = board(*dirt, amp, motion);
                patch.bypass = switches()[amp as usize % 6];
                TrackSound::new(SR, &patch)
            })
            .collect();
        let (mut room, mut limiter, mut click) =
            (Reverb::new(SR), Limiter::new(SR), Click::new(SR));
        let [mut l, mut r, mut a, mut b] = [[0.0; MAX_BLOCK]; 4];
        let before = HEAP_CALLS.get();
        for block in 0..400u32 {
            match block % 100 {
                0 => (40..60).for_each(|k| sound.note_on(k as u32, k, 100)),
                10 => sound.set_macros([(block / 100) as f32 * 0.3; 6]),
                20 => sound.set_tempo(80.0 + block as f32 * 0.1),
                30 => sound.pedal(true),
                40 => (40..60).for_each(|k| sound.note_off(k)),
                50 => sound.pedal(false),
                60 => click.trigger(true),
                70 => sound.release_all(),
                80 => sound.kill(),
                90 => room.reset(),
                // Pedals, twice within one fade.
                95 | 97 => {
                    let i = (block / 100 * 2 + block % 100 / 97) as usize % others.len();
                    sound.retune(&mut others[i]);
                }
                _ => {}
            }
            sound.render(&mut l, &mut r, &mut a, &mut b);
            room.process_add(&a, &b, &mut l, &mut r);
            click.render_add(&mut l, &mut r, 0.5);
            limiter.process(&mut l, &mut r);
        }
        assert_eq!(HEAP_CALLS.get(), before, "{motion:?}");
    }
}

// ---------------------------------------------------------------- reverb

fn impulse_response() -> (Vec<f32>, Vec<f32>) {
    let mut x = vec![0.0; 4 * 48_000];
    x[0] = 1.0;
    echo_room(&x)
}

#[test]
fn reverb_decays_in_about_two_seconds_and_darkens() {
    let (l, _) = impulse_response();
    // Level of one octave-wide band over time, from the spectrum of 85 ms windows.
    let fall = |hz: f32| {
        let level = |at: f32| {
            let s = lab::spectrum(&l[(at * SR) as usize..][..4096]);
            let bin = SR / 8192.0 * 2.0;
            let band = (hz * 0.71 / bin) as usize..(hz * 1.41 / bin) as usize;
            10.0 * s[band].iter().map(|m| m * m).sum::<f32>().log10()
        };
        60.0 * 1.0 / (level(0.2) - level(1.2))
    };
    let (mid, high) = (fall(500.0), fall(6_000.0));
    assert!((1.8..2.7).contains(&mid), "{mid:.2} s at 500 Hz");
    assert!((0.5..1.3).contains(&high), "{high:.2} s at 6 kHz");
}

#[test]
fn reverb_is_dense_wide_and_clear_in_the_bass() {
    let (l, r) = impulse_response();
    // Share of samples beyond one deviation, against 0.317 for ideal noise: 1 is a smooth tail.
    let density = |ms: usize| {
        let w = &l[ms * 48 - 480..ms * 48 + 480];
        let spread = lab::rms(w);
        w.iter().filter(|v| v.abs() > spread).count() as f32 / w.len() as f32 / 0.317
    };
    assert!(
        density(100) > 0.85 && density(150) > 0.85,
        "{} {}",
        density(100),
        density(150)
    );
    // It starts smoothly as well: hardly any gaps after the first hundredths of a second, and no
    // echo that sticks out (the loudest sample of plain noise is about 12 dB above its average).
    assert!(
        density(25) > 0.7 && density(40) > 0.85,
        "{} {}",
        density(25),
        density(40)
    );
    let start = &l[..4_800];
    let loudest = lab::db(lab::peak(start) / lab::rms(start));
    assert!(loudest < 14.0, "an echo sticks out by {loudest:.1} dB");
    let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    let alike = dot(&l, &r) / (dot(&l, &l) * dot(&r, &r)).sqrt();
    assert!(alike.abs() < 0.2, "left and right correlate by {alike}");

    let wet = |hz: f32| {
        let x = sine(hz, 0.2, 96_000);
        lab::db(lab::rms(&echo_room(&x).0[48_000..]) / lab::rms(&x))
    };
    assert!(wet(41.2) < -25.0, "a low E stays dry: {}", wet(41.2));
    // At any single pitch a room is loud or soft by chance, so listen to several.
    let power = |hz: f32| 10f32.powf(wet(hz) / 10.0);
    let middle = [370.0, 415.3, 440.0, 493.9, 554.4, 622.3].map(power);
    let middle = 10.0 * (middle.iter().sum::<f32>() / 6.0).log10();
    assert!((-10.0..6.0).contains(&middle), "{middle:.1} dB");
}

#[test]
fn reverb_has_no_ringing_notes() {
    // Average many tails; a resonance would stand out from its neighbours every time. A faint
    // lead-in of varying length lets each tail meet the drifting lines somewhere else.
    let mut sum = vec![0.0f32; 8192];
    for seed in 1..25 {
        let lead = seed as usize * 4_000;
        let mut x = vec![1e-5; lead];
        x.extend(noise(0.3, 9_600, seed * 7_919));
        x.resize(lead + 40_000, 0.0);
        let (l, r) = echo_room(&x);
        for side in [l, r] {
            let tail = &side[lead + 19_200..][..16_384];
            let level = lab::rms(tail);
            sum.iter_mut()
                .zip(lab::spectrum(tail))
                .for_each(|(s, m)| *s += (m / level).powi(2));
        }
    }
    let bin = SR / 16_384.0;
    for i in (200.0 / bin) as usize..(6_000.0 / bin) as usize {
        let around = &sum[i * 8 / 9..i * 9 / 8 + 1];
        let mean = around.iter().sum::<f32>() / around.len() as f32;
        let above = 10.0 * (sum[i] / mean).log10();
        assert!(above < 7.0, "{above:.1} dB at {:.0} Hz", i as f32 * bin);
    }
}

#[test]
fn reverb_ends_resets_and_survives_bad_input() {
    let mut room = Reverb::new(SR);
    let run = |room: &mut Reverb, x: &[f32]| {
        let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
        room.process_add(x, x, &mut l, &mut r);
        l
    };
    run(&mut room, &sine(300.0, 0.5, 24_000));
    let tail = run(&mut room, &vec![0.0; 6 * 48_000]);
    assert!(tail[0].abs() + tail[100].abs() > 0.0);
    assert_eq!(
        lab::peak(&tail[5 * 48_000..]),
        0.0,
        "falls asleep instead of decaying forever"
    );

    run(&mut room, &sine(300.0, 0.5, 24_000));
    room.reset();
    let after = run(&mut room, &[0.0; 4_800]);
    assert_eq!(lab::peak(&after[480..]), 0.0);
    assert!(lab::max_step(&after) < 0.1, "fades instead of clicking");

    run(&mut room, &[f32::NAN, f32::INFINITY, -1e30, 0.5]);
    assert!(lab::finite(&run(&mut room, &vec![0.0; 48_000])));
}

// ---------------------------------------------------------------- limiter

#[test]
fn limiter_never_lets_a_peak_through() {
    let n = 48_000;
    let burst: Vec<f32> = (0..n)
        .map(|i| if (12_000..24_000).contains(&i) { 10.0 } else { 0.1 } * (i as f32 * 0.09).sin())
        .collect();
    let spikes: Vec<f32> = (0..n)
        .map(|i| if i % 997 == 0 { 8.0 } else { 0.2 })
        .collect();
    let square: Vec<f32> = (0..n)
        .map(|i| if (i / 240) % 2 == 0 { 10.0 } else { -10.0 })
        .collect();
    let broken: Vec<f32> = (0..n)
        .map(|i| [f32::NAN, 0.3, f32::INFINITY, -1e35][i / 100 % 4])
        .collect();
    for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for (name, x) in [
            ("burst", &burst),
            ("spikes", &spikes),
            ("square", &square),
            ("noise", &noise(4.0, n, 5)),
            ("broken", &broken),
        ] {
            let (mut l, mut r) = (x.clone(), x.iter().rev().copied().collect::<Vec<_>>());
            let mut limiter = Limiter::new(sr);
            l.chunks_mut(100)
                .zip(r.chunks_mut(100))
                .for_each(|(l, r)| limiter.process(l, r));
            assert!(lab::finite(&l) && lab::finite(&r), "{name}");
            let peak = lab::peak(&l).max(lab::peak(&r));
            assert!(peak <= CEILING, "{name} at {sr}: {peak}");
        }
    }
}

#[test]
fn limiter_is_invisible_below_the_ceiling() {
    for sr in [44_100.0, 48_000.0, 96_000.0] {
        let x = sine(300.0, 0.95, 20_000);
        let (mut l, mut r) = (x.clone(), x.clone());
        Limiter::new(sr).process(&mut l, &mut r);
        let longest = (0.0011 * sr) as usize;
        assert!(
            (0..=longest).any(|d| l[d..] == x[..x.len() - d]),
            "bit for bit, about 1 ms later"
        );
        assert_eq!(l, r);
    }
}

#[test]
fn limiter_stays_clean_linked_and_lets_go() {
    let mut l = sine(100.0, 2.0, 192_000);
    l[96_000..].iter_mut().for_each(|x| *x *= 0.2);
    let mut r: Vec<f32> = l.iter().map(|x| x * 0.25).collect();
    Limiter::new(SR).process(&mut l, &mut r);
    let held = &l[48_000..48_000 + 32_768];
    let distortion = lab::level_at(held, SR, 300.0) - lab::level_at(held, SR, 100.0);
    assert!(distortion < -45.0, "{distortion} dB");
    // Half of that pitch is as low as a bass goes, and the hardest to hold without distortion.
    let (mut low, mut same) = (sine(50.0, 1.6, 96_000), sine(50.0, 1.6, 96_000));
    Limiter::new(SR).process(&mut low, &mut same);
    let held = &low[48_000..48_000 + 32_768];
    let distortion = lab::level_at(held, SR, 150.0) - lab::level_at(held, SR, 50.0);
    assert!(distortion < -40.0, "{distortion} dB");
    assert!(
        l.iter().zip(&r).all(|(a, b)| (a * 0.25 - b).abs() < 1e-5),
        "the image does not shift"
    );
    // Two seconds after the loud part the gain is back to one.
    let end = lab::peak(&l[187_000..]);
    assert!((end - 0.4).abs() < 0.002, "{end}");
}

// ---------------------------------------------------------------- metronome

#[test]
fn click_marks_the_bar_clearly() {
    let hit = |accent: bool| {
        let mut click = Click::new(SR);
        let (mut l, mut r) = (vec![0.0; 24_000], vec![0.0; 24_000]);
        click.trigger(accent);
        click.render_add(&mut l, &mut r, 1.0);
        assert_eq!(l, r);
        l
    };
    let (bar, beat) = (hit(true), hit(false));
    let pitch = |x: &[f32]| lab::centroid(&x[..4096], SR);
    assert!(
        pitch(&bar) > pitch(&beat) * 1.35,
        "{} {}",
        pitch(&bar),
        pitch(&beat)
    );
    assert!(lab::peak(&bar) > lab::peak(&beat) * 1.3);
    for x in [&bar, &beat] {
        assert!((0.25..1.0).contains(&lab::peak(x)));
        assert!(x[0].abs() < 0.05, "no hard edge");
        assert!((500.0..2_000.0).contains(&pitch(x)), "warm, not a beep");
        assert_eq!(lab::peak(&x[14_400..]), 0.0, "short");
    }
}

// ---------------------------------------------------------------- historic rigs: DC, stability, clicks, RT safety

// Verify DC offset (< 0.005), silence floor (< 1e-5), fresh zero silence, clear exactness, and extreme inputs.
#[test]
fn rigs_stay_dc_free_silent_at_rest_stable_and_clear_exact() {
    let tone = sine(110.0, 0.18, 2 * 48_000);
    let mut stim = Vec::with_capacity(4 * 48_000);
    stim.extend_from_slice(&tone);
    stim.resize(4 * 48_000, 0.0);

    // Check DC and silence tail on every head (both Direct and Matched/default mic).
    for head in AMPS {
        for cab_sel in [CabKind::Direct, CabKind::Matched] {
            let mut amp = Amp::new(SR, head, 0.7);
            let mut cab = Cab::new(SR, head, cab_sel, MicKind::Dynamic57, 0.7);
            // Fresh rig remains bit-exact silent for 8192 zero frames.
            let (mut zl, mut zr) = (vec![0.0; 8192], vec![0.0; 8192]);
            for (cl, cr) in zl.chunks_mut(MAX_BLOCK).zip(zr.chunks_mut(MAX_BLOCK)) {
                if let Some(a) = &mut amp {
                    a.process(cl, cr);
                }
                if let Some(c) = &mut cab {
                    c.process(cl, cr);
                }
            }
            assert_eq!(lab::peak(&zl), 0.0, "{head:?}/{cab_sel:?} L silence");
            assert_eq!(lab::peak(&zr), 0.0, "{head:?}/{cab_sel:?} R silence");

            // 2s of 110 Hz @ 0.18 peak, then 2s of zeros.
            let (mut l, mut r) = (stim.clone(), stim.clone());
            for (cl, cr) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
                if let Some(a) = &mut amp {
                    a.process(cl, cr);
                }
                if let Some(c) = &mut cab {
                    c.process(cl, cr);
                }
            }
            assert!(lab::finite(&l) && lab::finite(&r), "{head:?}/{cab_sel:?}");
            for (name, range) in [("tone", 48_000..96_000), ("tail", 144_000..192_000)] {
                assert!(
                    lab::dc(&l[range.clone()]).abs() < 0.005
                        && lab::dc(&r[range.clone()]).abs() < 0.005,
                    "{head:?}/{cab_sel:?} {name} DC: L={} R={}",
                    lab::dc(&l[range.clone()]),
                    lab::dc(&r[range])
                );
            }
            let end_peak = lab::peak(&l[180_000..]).max(lab::peak(&r[180_000..]));
            assert!(end_peak < 1e-5, "{head:?}/{cab_sel:?} tail peak {end_peak}");

            // Clear must match a freshly constructed rig to < 1e-6 peak error.
            if let Some(a) = &mut amp {
                a.clear();
            }
            if let Some(c) = &mut cab {
                c.clear();
            }
            let mut fresh_amp = Amp::new(SR, head, 0.7);
            let mut fresh_cab = Cab::new(SR, head, cab_sel, MicKind::Dynamic57, 0.7);
            let probe = sine(220.0, 0.2, 4_096);
            let (mut al, mut ar) = (probe.clone(), probe.clone());
            let (mut bl, mut br) = (probe.clone(), probe);
            for (((a1, a2), b1), b2) in al
                .chunks_mut(64)
                .zip(ar.chunks_mut(64))
                .zip(bl.chunks_mut(64))
                .zip(br.chunks_mut(64))
            {
                if let Some(a) = &mut amp {
                    a.process(a1, a2);
                }
                if let Some(c) = &mut cab {
                    c.process(a1, a2);
                }
                if let Some(a) = &mut fresh_amp {
                    a.process(b1, b2);
                }
                if let Some(c) = &mut fresh_cab {
                    c.process(b1, b2);
                }
            }
            let diff = al
                .iter()
                .zip(&bl)
                .chain(ar.iter().zip(&br))
                .fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
            assert!(diff < 1e-6, "{head:?}/{cab_sel:?} clear diff {diff}");
        }
    }

    // Extreme stress inputs: alternating +/-1 + zero tail, +/-1 impulses, opposite polarity, single side.
    let alt: Vec<f32> = (0..48_000)
        .map(|i| {
            if i < 4_096 {
                if i % 2 == 0 {
                    1.0
                } else {
                    -1.0
                }
            } else {
                0.0
            }
        })
        .collect();
    let mut imp = vec![0.0; 8_192];
    imp[0] = 1.0;
    imp[100] = -1.0;
    let opp_r: Vec<f32> = tone[..8_192].iter().map(|x| -x).collect();
    let zeros = vec![0.0; 8_192];
    for (label, il, ir) in [
        ("alt", &alt[..], &alt[..]),
        ("imp", &imp[..], &imp[..]),
        ("opp", &tone[..8_192], &opp_r[..]),
        ("mono_l", &tone[..8_192], &zeros[..]),
    ] {
        for (head, cab_sel, mic) in [
            (AmpKind::SmallStudio, CabKind::Combo1x8, MicKind::RoomMic),
            (
                AmpKind::Rectifier,
                CabKind::Cab4x12Vintage,
                MicKind::Blend57121,
            ),
            (
                AmpKind::BritishHigh,
                CabKind::Cab4x12Scooped,
                MicKind::Condenser87,
            ),
            (AmpKind::Stoner, CabKind::Cab1x15Warm, MicKind::Ribbon121),
        ] {
            let mut amp = Amp::new(SR, head, 1.0).unwrap();
            let mut cab = Cab::new(SR, head, cab_sel, mic, 1.0).unwrap();
            let (mut l, mut r) = (il.to_vec(), ir.to_vec());
            for (cl, cr) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
                amp.process(cl, cr);
                cab.process(cl, cr);
            }
            assert!(
                lab::finite(&l) && lab::finite(&r),
                "{label} {head:?}/{cab_sel:?}/{mic:?}"
            );
        }
    }
}

/// Independent reference crossfader matching `Swap`'s 8 ms smoothstep and pending-change rules.
struct RefSwap {
    share: f32,
    step: f32,
    cur_id: usize,
    next_id: Option<usize>,
    cur: Option<Cab>,
    old: Option<Cab>,
    next: Option<Cab>,
}

impl RefSwap {
    fn new(sr: f32, initial: usize, cab: Option<Cab>) -> Self {
        Self {
            share: 1.0,
            step: 1.0 / (0.008 * sr),
            cur_id: initial,
            next_id: None,
            cur: cab,
            old: None,
            next: None,
        }
    }

    fn request(&mut self, target: usize, make: impl FnOnce(usize) -> Option<Cab>) {
        let coming = self.next_id.unwrap_or(self.cur_id);
        if coming == target {
            return;
        }
        if self.share < 1.0 {
            self.next_id = Some(target);
            self.next = make(target);
        } else {
            self.old = self.cur.take();
            self.cur = make(target);
            self.cur_id = target;
            self.next_id = None;
            self.next = None;
            self.share = 0.0;
        }
    }

    fn mix_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        if self.share == 1.0 {
            if let Some(c) = &mut self.cur {
                c.process(l, r);
            }
            return;
        }
        let (mut ol, mut or) = (l.to_vec(), r.to_vec());
        if let Some(c) = &mut self.cur {
            c.process(l, r);
        }
        if let Some(c) = &mut self.old {
            c.process(&mut ol, &mut or);
        }
        for i in 0..n {
            self.share = (self.share + self.step).clamp(0.0, 1.0);
            let s = self.share * self.share * (3.0 - 2.0 * self.share);
            l[i] = ol[i] + (l[i] - ol[i]) * s;
            r[i] = or[i] + (r[i] - or[i]) * s;
        }
        if self.share == 1.0 {
            if let Some(nid) = self.next_id.take() {
                self.old = self.cur.take();
                self.cur = self.next.take();
                self.cur_id = nid;
                self.share = 0.0;
            }
        }
    }
}

// Verify click-free cab/mic swaps vs slow reference, low-level stress, pre-cab tap identity, and duplicate/Direct identity.
#[test]
fn cab_and_mic_swaps_are_click_free_and_preserve_head_state() {
    let block = 64;
    let total = (2.0 * SR) as usize;
    let tone = sine(220.0, 0.025, total);

    // Build switching schedule: warmup 0.5s, switch every 100ms for 0.8s, every 5ms for 0.5s, hold >= 0.1s.
    let mut schedule = Vec::new();
    let mut toggle = 0usize;
    let mut t = (0.5 * SR) as usize;
    while t < (1.3 * SR) as usize {
        toggle = 1 - toggle;
        schedule.push((t / block * block, toggle));
        t += (0.1 * SR) as usize;
    }
    while t < (1.8 * SR) as usize {
        toggle = 1 - toggle;
        schedule.push((t / block * block, toggle));
        t += (0.005 * SR) as usize;
    }
    let first_change = schedule[0].0;

    // 1. Cab-only and mic-only swaps: compare actual Swap<Cab> against independent RefSwap with single uninterrupted head.
    for (label, head, drive, states) in [
        (
            "cab_swap",
            AmpKind::Plexi,
            0.5,
            [
                (CabKind::Cab4x12Green, MicKind::Dynamic57),
                (CabKind::Combo1x8, MicKind::Dynamic57),
            ],
        ),
        (
            "cab_to_direct",
            AmpKind::Stack,
            0.5,
            [
                (CabKind::Cab4x12Green, MicKind::Dynamic57),
                (CabKind::Direct, MicKind::Dynamic57),
            ],
        ),
        (
            "mic_swap_clean_low",
            AmpKind::Clean,
            0.20,
            [
                (CabKind::Combo2x12Open, MicKind::Dynamic57),
                (CabKind::Combo2x12Open, MicKind::Ribbon121),
            ],
        ),
    ] {
        let mut head_actual = Amp::new(SR, head, drive).unwrap();
        let mut head_ref = Amp::new(SR, head, drive).unwrap();
        let mut swap = Swap::new(SR, Cab::new(SR, head, states[0].0, states[0].1, drive));
        let mut ref_swap = RefSwap::new(SR, 0, Cab::new(SR, head, states[0].0, states[0].1, drive));
        let mut actual_l = Vec::with_capacity(total);
        let mut actual_r = Vec::with_capacity(total);
        let mut ref_l = Vec::with_capacity(total);
        let mut ref_r = Vec::with_capacity(total);
        let mut pre_cab_actual = Vec::with_capacity(total);
        let mut pre_cab_uninterrupted = Vec::with_capacity(total);

        let mut next_ev = 0;
        for at in (0..total).step_by(block) {
            let end = (at + block).min(total);
            while next_ev < schedule.len() && schedule[next_ev].0 == at {
                let target = schedule[next_ev].1;
                let mut coming = Swap::new(
                    SR,
                    Cab::new(SR, head, states[target].0, states[target].1, drive),
                );
                swap.take(&mut coming, true);
                ref_swap.request(target, |idx| {
                    Cab::new(SR, head, states[idx].0, states[idx].1, drive)
                });
                next_ev += 1;
            }
            let (mut al, mut ar) = (tone[at..end].to_vec(), tone[at..end].to_vec());
            let (mut rl, mut rr) = (al.clone(), ar.clone());
            head_actual.process(&mut al, &mut ar);
            head_ref.process(&mut rl, &mut rr);
            pre_cab_actual.extend_from_slice(&al);
            pre_cab_uninterrupted.extend_from_slice(&rl);

            swap.play(&mut al, &mut ar, &[]);
            ref_swap.mix_block(&mut rl, &mut rr);
            actual_l.extend_from_slice(&al);
            actual_r.extend_from_slice(&ar);
            ref_l.extend_from_slice(&rl);
            ref_r.extend_from_slice(&rr);
        }

        // Pre-cab head tap must be bit-identical under every cab/mic swap.
        assert_eq!(
            pre_cab_actual, pre_cab_uninterrupted,
            "{label}: head altered"
        );

        let from = first_change - 1;
        for (side, a, r) in [
            ("L", &actual_l[from..], &ref_l[from..]),
            ("R", &actual_r[from..], &ref_r[from..]),
        ] {
            let diff: Vec<f32> = a.iter().zip(r).map(|(x, y)| x - y).collect();
            let err_step = lab::max_step(&diff);
            let err_peak = lab::peak(&diff);
            let step_a = lab::max_step(a);
            let step_r = lab::max_step(r);
            assert!(err_step < 0.002, "{label} {side}: err_step={err_step}");
            assert!(err_peak < 0.001, "{label} {side}: err_peak={err_peak}");
            assert!(
                step_a <= step_r + 0.002,
                "{label} {side}: step_a={step_a} step_r={step_r}"
            );
            if label == "mic_swap_clean_low" {
                assert!(step_a < 0.10, "{label} {side}: low-level step={step_a}");
            }
        }
    }

    // 2. Duplicate retune, Matched->explicit identical cab, and mic-only edit while Direct must be bit-identical.
    let make_patch = |amp: AmpKind, cab: CabKind, mic: MicKind| -> Patch {
        let mut p = velvet(MotionKind::None, [0.5, 0.5, 0.0, 0.0, 0.0, 0.7]);
        p.shape = Shape {
            amp,
            cab,
            mic,
            ..Shape::default()
        };
        p
    };
    for (name, base, edit) in [
        (
            "duplicate",
            make_patch(AmpKind::Plexi, CabKind::Cab4x12Green, MicKind::Ribbon121),
            make_patch(AmpKind::Plexi, CabKind::Cab4x12Green, MicKind::Ribbon121),
        ),
        (
            "matched_to_explicit",
            make_patch(AmpKind::Stack, CabKind::Matched, MicKind::Dynamic57),
            make_patch(AmpKind::Stack, CabKind::Cab4x12Green, MicKind::Dynamic57),
        ),
        (
            "direct_mic_edit",
            make_patch(AmpKind::Acoustic, CabKind::Matched, MicKind::Dynamic57),
            make_patch(AmpKind::Acoustic, CabKind::Direct, MicKind::RoomMic),
        ),
    ] {
        let mut prepared = TrackSound::new(SR, &edit);
        let plain = take(&base, 0.5, 128, |s, at| {
            if at == 0 {
                s.note_on(1, 57, 90);
            }
        });
        let retuned = take(&base, 0.5, 128, |s, at| {
            if at == 0 {
                s.note_on(1, 57, 90);
            }
            if at == 12_800 {
                s.retune(&mut prepared);
            }
        });
        assert_eq!(plain.l, retuned.l, "{name}: L changed");
        assert_eq!(plain.r, retuned.r, "{name}: R changed");
    }

    // 3. Cancellation A -> B -> A, Drive ramp, head swaps, and amp bypass stay smooth and finite.
    let base = make_patch(AmpKind::California, CabKind::Matched, MicKind::Dynamic57);
    let alt_b = make_patch(
        AmpKind::Rectifier,
        CabKind::Cab4x12Vintage,
        MicKind::Blend57121,
    );
    let bypassed = Patch {
        bypass: Bypass {
            amp: true,
            ..Bypass::default()
        },
        ..base.clone()
    };
    let steps = [
        alt_b.clone(),
        base.clone(),
        bypassed,
        base.clone(),
        make_patch(AmpKind::SmallStudio, CabKind::Combo1x8, MicKind::RoomMic),
    ];
    let y = retuned(&base, &steps, 0.005);
    assert!(lab::finite(&y.l) && lab::finite(&y.r));
}

// Verify zero heap allocations across 10,000 mixed-length blocks plus empty slices and invalid sample rates.
#[test]
fn ten_thousand_mixed_blocks_allocate_nothing_and_handle_edge_boundaries() {
    let base = board(
        DirtKind::Overdrive,
        AmpKind::BritishHigh,
        MotionKind::Chorus,
    );
    let mut sound = TrackSound::new(SR, &base);
    let mut variants: Vec<TrackSound> = [
        (
            AmpKind::Plexi,
            CabKind::Cab4x12Green,
            MicKind::Blend57121,
            false,
        ),
        (
            AmpKind::Rectifier,
            CabKind::Cab4x12Vintage,
            MicKind::RoomMic,
            false,
        ),
        (
            AmpKind::SmallStudio,
            CabKind::Combo1x8,
            MicKind::Ribbon121,
            false,
        ),
        (
            AmpKind::Acoustic,
            CabKind::Direct,
            MicKind::Condenser87,
            false,
        ),
        (
            AmpKind::Stoner,
            CabKind::Cab1x15Warm,
            MicKind::DynamicOffAxis,
            true,
        ),
    ]
    .into_iter()
    .map(|(amp, cab, mic, off)| {
        let mut p = base.clone();
        p.shape.amp = amp;
        p.shape.cab = cab;
        p.shape.mic = mic;
        p.bypass.amp = off;
        TrackSound::new(SR, &p)
    })
    .collect();

    // Check empty slices and invalid sample rates safely before entering counted RT loop.
    let mut empty_amp = Amp::new(f32::NAN, AmpKind::SmallStudio, f32::INFINITY).unwrap();
    empty_amp.process(&mut [], &mut []);
    let mut empty_cab = Cab::new(
        -10.0,
        AmpKind::SmallStudio,
        CabKind::Combo1x8,
        MicKind::Blend57121,
        f32::NAN,
    )
    .unwrap();
    empty_cab.process(&mut [], &mut []);
    sound.render(&mut [], &mut [], &mut [], &mut []);

    let lengths = [1usize, 7, 8, 31, 127, 128];
    let [mut l, mut r, mut a, mut b] = [[0.0f32; MAX_BLOCK]; 4];
    // Warm up once before resetting the allocation counter.
    sound.note_on(1, 52, 100);
    sound.render(&mut l[..8], &mut r[..8], &mut a[..8], &mut b[..8]);

    let before = HEAP_CALLS.get();
    for block in 0..10_000usize {
        let len = lengths[block % lengths.len()];
        match block % 60 {
            0 => sound.note_on(1, 45, 110),
            5 => sound.bend(1, 1.5),
            10 => sound.note_on(1, 45, 95), // re-pick
            15 => sound.set_macro(1, ((block / 60) % 5) as f32 * 0.25),
            20 | 22 => {
                let idx = (block / 60 + block % 3) % variants.len();
                sound.retune(&mut variants[idx]);
            }
            35 => sound.note_off(1),
            45 => sound.kill(),
            _ => {}
        }
        sound.render(&mut l[..len], &mut r[..len], &mut a[..len], &mut b[..len]);
        assert!(lab::finite(&l[..len]) && lab::finite(&r[..len]));
    }
    assert_eq!(HEAP_CALLS.get(), before, "RT path touched the heap");
    drop(variants);
    drop(sound);
}

/// Measure off-grid power in a bin-centred chord with no cabinet hiding folded harmonics.
#[test]
fn direct_amp_mods_are_distinct_and_alias_safe() {
    // Only multiples of the common frequency can belong to the chord and its intermodulation.
    let mut dry = vec![0.0; 65_536];
    for harmonic in 2..=4 {
        for (i, x) in dry.iter_mut().enumerate() {
            *x +=
                0.12 * (std::f64::consts::TAU * (i * 224 * harmonic) as f64 / 32768.0).sin() as f32;
        }
    }
    // Check both channels after the attack, with a three-bin margin for the FFT window.
    let residue = |x: &[f32]| {
        let mut power = [0.0f64; 2];
        for (bin, amplitude) in lab::spectrum(&x[32768..])
            .iter()
            .enumerate()
            .take(11600)
            .skip(30)
        {
            let away = (bin % 224).min(224 - bin % 224);
            power[usize::from(away > 3)] += (*amplitude as f64).powi(2);
        }
        assert!(power[0] > 1e-12 && power[1].is_finite());
        10.0 * (power[1].max(1e-30) / power[0]).log10()
    };
    // Keep the worst reading so a regression identifies the exact head and setting.
    let mut worst = (-200.0, AmpKind::None, AmpMod::Stock, 0.0);
    for head in AMPS {
        if matches!(head, AmpKind::None | AmpKind::Tape) {
            continue;
        }
        for drive in [0.0, 0.5, 1.0] {
            let takes = [AmpMod::Stock, AmpMod::PreampBoost, AmpMod::HotRod].map(|mode| {
                // Drive the head directly, with identical left and right input.
                let mut amp = Amp::with_mod(SR, head, drive, mode).unwrap();
                let (mut l, mut r) = (dry.clone(), dry.clone());
                for (a, b) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
                    amp.process(a, b);
                }
                let db = residue(&l).max(residue(&r));
                if db > worst.0 {
                    worst = (db, head, mode, drive);
                }
                l
            });
            assert!(
                takes[0] != takes[1] && takes[0] != takes[2] && takes[1] != takes[2],
                "{head:?} {drive}"
            );
        }
    }
    println!("Worst direct residue {worst:?}");
    assert!(worst.0 < -52.0, "{worst:?}");
}

/// Keep every library rig at the factory reference with headroom for later mixing.
#[test]
fn all_studio_rigs_match_the_reference_and_leave_headroom() {
    // Match the factory chord, bass key, velocity, duration and note IDs.
    let rigs: Vec<Patch> = serde_json::from_str(include_str!("../presets/amps.json")).unwrap();
    assert_eq!(rigs.len(), 36);
    let mut levels = Vec::new();
    let mut highest = -100.0f32;
    for rig in rigs {
        let keys: &[u8] = if rig.category == rh_model::Category::Bass {
            &[43]
        } else {
            &[45, 52, 60, 64, 67]
        };
        let audio = take(&rig, 2.0, MAX_BLOCK, |s, at| {
            if at == 0 {
                for (i, key) in keys.iter().enumerate() {
                    s.note_on(i as u32 + 1, *key, 72);
                }
            }
        });
        // Test the complete stereo output before the master limiter.
        let level = lab::loudness(&audio.l, &audio.r, SR);
        let peak = lab::db(lab::peak(&audio.l).max(lab::peak(&audio.r)));
        println!("{} {level:.3} LUFS {peak:.3} dBFS", rig.id);
        levels.push(level);
        highest = highest.max(peak);
        assert!(lab::finite(&audio.l) && lab::finite(&audio.r));
    }
    levels.sort_by(f32::total_cmp);
    println!(
        "Studio range {:.3} .. {:.3} LUFS, peak {highest:.3} dBFS",
        levels[0], levels[35]
    );
    assert!(levels.iter().all(|db| (db + 20.6).abs() <= 1.5) && highest <= -1.0);
}

/// The cone should compress a hard pick more than a quiet one without colouring Direct.
#[test]
fn physical_speakers_respond_to_attack_but_direct_has_no_cone() {
    // A midrange burst avoids exciting the existing low-frequency stiffening detector.
    let burst = |level| {
        let mut cab = Cab::new(
            SR,
            AmpKind::Clean,
            CabKind::Combo2x12Open,
            MicKind::Dynamic57,
            0.5,
        )
        .unwrap();
        let mut l = sine(1850.0, level, 9_600);
        let mut r = l.clone();
        cab.process(&mut l, &mut r);
        for x in &mut l {
            *x /= level;
        }
        l
    };
    let [soft, medium, hard] = [0.025, 0.1, 0.95].map(burst);
    let difference =
        |a: &[f32], b: &[f32]| lab::rms(&a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<_>>());
    assert!(
        difference(&hard[..960], &soft[..960]) > 5.0 * difference(&medium[..960], &soft[..960])
    );
    assert!(lab::rms(&hard[4800..]) < 0.99 * lab::rms(&soft[4800..]));
    assert!(Cab::new(SR, AmpKind::Clean, CabKind::Direct, MicKind::RoomMic, 1.0).is_none());
}

/// A folded sine must sound an octave up without leaving a DC bias in the output.
#[test]
fn octave_fuzz_rectifies_and_blocks_dc() {
    // Use a whole number of periods after the blocker settles.
    let mut dirt = rh_dsp::fx::dirt::Dirt::new(SR, DirtKind::OctaveFuzz, 0.6, 0.5).unwrap();
    let mut l = sine(250.0, 0.15, 96_000);
    let mut r = l.clone();
    for (a, b) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
        dirt.process(a, b);
    }
    let tail = &l[48_000..];
    assert!(lab::level_at(tail, SR, 500.0) > lab::level_at(tail, SR, 250.0) + 6.0);
    assert!((tail.iter().sum::<f32>() / tail.len() as f32).abs() < 1e-4);
}

/// The detector timing should change the attack without moving the nominal held level.
#[test]
fn all_compressors_match_nominal_and_shape_the_pick_differently() {
    // Alternate ordinary playing and a louder pick to expose attack speed.
    let mut dry = sine(440.0, 10f32.powf(-21.0 / 20.0) * 2f32.sqrt(), 100_800);
    dry[96000..].iter_mut().for_each(|x| *x *= 4.0);
    let [optical, fet, stomp] = [CompKind::Optical, CompKind::Fet, CompKind::Stomp].map(|kind| {
        let mut l = dry.clone();
        let mut r = l.clone();
        Squash::with_kind(SR, 0.8, kind).process(&mut l, &mut r);
        let change = lab::db(lab::rms(&l[72000..96000]) / lab::rms(&dry[72000..96000]));
        assert!(change.abs() < 1.5, "{kind:?}: {change:.2} dB");
        lab::rms(&l[96000..96240])
    });
    assert!(fet < stomp && stomp < optical, "{fet} {stomp} {optical}");
}

/// A rising ramp returns backwards only in reverse, and every clock eventually sleeps.
#[test]
fn four_echo_clocks_colour_and_reverse_the_repeats() {
    // Start after the anti-click ramp and keep the input shorter than a reverse window.
    let answers = [
        EchoKind::Tape,
        EchoKind::Analog,
        EchoKind::Digital,
        EchoKind::Reverse,
    ]
    .map(|kind| {
        let mut echo = Echo::with_kind(SR, 0.8, 120.0, kind);
        let mut l = vec![0.0; 48000];
        l[0] = 0.0001;
        for (i, x) in l[600..760].iter_mut().enumerate() {
            *x = 0.002 * i as f32;
        }
        // Opposite polarity would disappear in a mono digital input.
        let mut r = l.clone();
        if kind == EchoKind::Digital {
            r.iter_mut().for_each(|x| *x = -*x);
        }
        echo.process(&mut l, &mut r);
        assert!(
            lab::peak(&l[15000..20000]) > 0.01 && lab::peak(&r[21000..26000]) > 0.01,
            "{kind:?}"
        );
        // The dominant direction excludes the single edge at the end of the ramp.
        let slopes = l[15000..20000]
            .windows(2)
            .map(|w| w[1] - w[0])
            .filter(|d| d.abs() > 0.0001);
        if matches!(kind, EchoKind::Reverse | EchoKind::Digital) {
            let signed = slopes.map(f32::signum).sum::<f32>();
            assert!(
                if kind == EchoKind::Reverse {
                    signed < -40.0
                } else {
                    signed > 40.0
                },
                "{kind:?} {signed}"
            );
        }
        let mut silence = [0.0; MAX_BLOCK];
        let mut right = silence;
        for _ in 0..8000 {
            silence.fill(0.0);
            right.fill(0.0);
            echo.process(&mut silence, &mut right);
        }
        assert!(echo.silent(), "{kind:?}");
        l
    });
    for pair in answers.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
}

/// Stress each tank at full return, then verify a distinct decaying tail and a complete reset.
#[test]
fn five_tanks_remain_bounded_and_drain() {
    // A dense input exposes runaway feedback more readily than one impulse.
    let tails = [
        SpaceKind::Studio,
        SpaceKind::Spring,
        SpaceKind::Plate,
        SpaceKind::Hall,
        SpaceKind::Shimmer,
    ]
    .map(|kind| {
        let mut room = Room::with_kind(SR, 0.6, kind, false).unwrap();
        room.space(1.0, 0.6, true);
        room.settle();
        let mut l = noise(0.7, 48_000, 497);
        l.resize(48_000 * 9, 0.0);
        let mut r = l.clone();
        room.process(&mut l, &mut r);
        assert!(lab::finite(&l) && lab::finite(&r) && lab::peak(&l).max(lab::peak(&r)) < 5.0);
        assert!(
            lab::rms(&l[48000..50000]) > 1e-4 && lab::peak(&l[384000..]) < 1e-5,
            "{kind:?}"
        );
        room.clear();
        room.process(&mut [0.0; MAX_BLOCK], &mut [0.0; MAX_BLOCK]);
        l[48000..56000].to_vec()
    });
    for (i, tail) in tails.iter().enumerate() {
        assert!(!tails[..i].contains(tail));
    }
}

/// Verify true pitch modulation and opposite fine detunes on a centred sine.
#[test]
fn vibrato_bends_in_unison_and_micro_pitch_widens() {
    // Measure the two copies independently, excluding the unshifted fundamental.
    let dry = sine(1000.0, 0.15, 96_000);
    for kind in [MotionKind::Vibrato, MotionKind::MicroPitch] {
        let mut motion = Motion::new(SR, kind, 1.0).unwrap();
        let (mut l, mut r) = (dry.clone(), dry.clone());
        motion.process(&mut l, &mut r, &dry);
        // Resolve individual FFT bins since these sidebands share a single third-octave band.
        let voice = |x: &[f32], hz: f32| {
            let spectrum = lab::spectrum(&x[48000..]);
            lab::db(spectrum[(hz * (2 * spectrum.len()) as f32 / SR).round() as usize])
        };
        if kind == MotionKind::Vibrato {
            assert_eq!(l, r);
            assert!(voice(&l, 1006.5) > -45.0);
        } else {
            assert!(voice(&l, 1008.1) > voice(&l, 991.9) + 12.0);
            assert!(voice(&r, 991.9) > voice(&r, 1008.1) + 12.0);
        }
    }
}

/// Feed the same level before and after a pick to distinguish hysteresis from a simple threshold.
#[test]
fn input_gate_holds_a_decaying_note_then_rejects_noise() {
    // At 0.5 the linked threshold opens near 0.00316 and closes near 0.00158.
    let mut patch = velvet(MotionKind::None, [0.0; 6]);
    patch.layers.truncate(1);
    patch.layers[0].level = 1.0;
    patch.layers[0].voice = VoiceParams::Live(LiveParams {
        gain_db: 0.0,
        gate: 0.0,
    });
    patch.gain_db = 0.0;
    patch.shape.gate = 0.5;
    let take = take(&patch, 1.0, 96, |s, at| {
        let level = [0.0023, 0.02, 0.0023, 0.0003, 0.0023][at / 9600];
        let samples: [f32; 96] =
            std::array::from_fn(|i| level * (std::f32::consts::TAU * (at + i) as f32 / 96.0).sin());
        s.input(&samples, &samples);
    });
    let end = |section: usize| lab::rms(&take.l[section * 9600 + 7000..][..2000]);
    assert!(end(0) < 1e-6 && end(1) > 0.01 && end(2) > 0.001 && end(3) < 1e-6 && end(4) < 1e-6);
}

/// The same wet settings should drive the amp differently in front, with no new heap traffic.
#[test]
fn routing_and_model_changes_fade_without_heap_calls() {
    // Use a held chord to keep the full chain alive during two overlapping swaps.
    let mut patch = board(
        DirtKind::Transparent,
        AmpKind::Plexi,
        MotionKind::MicroPitch,
    );
    patch.shape.space_kind = SpaceKind::Plate;
    patch.shape.echo_kind = EchoKind::Analog;
    let play = |patch: &Patch| {
        take(patch, 1.2, MAX_BLOCK, |s, at| {
            if at == 0 {
                s.note_on(1, 52, 96);
            }
        })
    };
    let post = play(&patch);
    let mut live = TrackSound::new(SR, &patch);
    patch.shape.pre_echo = true;
    let pre = play(&patch);
    assert!(
        lab::rms(
            &pre.l[24000..]
                .iter()
                .zip(&post.l[24000..])
                .map(|(a, b)| a - b)
                .collect::<Vec<_>>()
        ) > 0.001
    );
    // Prebuild both routes, including the reverse lines and octave tank, on the control thread.
    let mut prepared = [true, false, true].map(|pre| {
        patch.shape.pre_echo = pre;
        patch.shape.comp = if pre { CompKind::Fet } else { CompKind::Stomp };
        patch.shape.amp_mod = if pre {
            AmpMod::HotRod
        } else {
            AmpMod::PreampBoost
        };
        patch.shape.echo_kind = if pre {
            EchoKind::Reverse
        } else {
            EchoKind::Digital
        };
        patch.shape.space_kind = if pre {
            SpaceKind::Shimmer
        } else {
            SpaceKind::Hall
        };
        patch.shape.gate = 0.25;
        TrackSound::new(SR, &patch)
    });
    let [mut l, mut r, mut a, mut b] = [[0.0; MAX_BLOCK]; 4];
    // Compare the first sample of each exchange to the end of the preceding live block.
    let mut previous = [0.0_f32; 2];
    let mut jump = 0.0_f32;
    let before = HEAP_CALLS.get();
    live.note_on(1, 52, 96);
    for block in 0..1200 {
        let change = [300, 301, 700].iter().position(|i| *i == block);
        if let Some(index) = change {
            live.retune(&mut prepared[index]);
        }
        live.render(&mut l, &mut r, &mut a, &mut b);
        if change.is_some() {
            jump = jump
                .max((l[0] - previous[0]).abs())
                .max((r[0] - previous[1]).abs());
        }
        previous = [l[MAX_BLOCK - 1], r[MAX_BLOCK - 1]];
        assert!(lab::finite(&l) && lab::finite(&r));
    }
    assert_eq!(before, HEAP_CALLS.get());
    assert!(jump < 0.05, "switching step {jump}");
}

/// Confirm Shimmer's 2x octave reader band-limits ultrasonic input so 20 kHz does not fold to 8 kHz.
#[test]
fn shimmer_bandlimits_high_frequency_foldback() {
    let mut room = Room::with_kind(SR, 0.0, SpaceKind::Shimmer, false).unwrap();
    room.space(0.85, 0.0, true);
    room.settle();
    let frames = (SR * 2.0) as usize;
    let hi = sine(20_000.0, 0.1, frames);
    let mut out_l = hi.clone();
    let mut out_r = hi;
    for at in (0..frames).step_by(MAX_BLOCK) {
        let end = (at + MAX_BLOCK).min(frames);
        room.process(&mut out_l[at..end], &mut out_r[at..end]);
    }
    let tail = &out_l[frames / 2..];
    // Measure folded 8 kHz tone and carrier with DFT correlation over the steady second.
    let tone_db = |hz: f64| {
        let w = std::f64::consts::TAU * hz / SR as f64;
        let (mut re, mut im) = (0.0_f64, 0.0_f64);
        for (i, &s) in tail.iter().enumerate() {
            re += s as f64 * (w * i as f64).cos();
            im -= s as f64 * (w * i as f64).sin();
        }
        lab::db(((re * re + im * im).sqrt() * 2.0 / tail.len() as f64) as f32)
    };
    let fold_dbc = tone_db(8_000.0) - tone_db(20_000.0);
    assert!(
        fold_dbc < -70.0,
        "20 kHz -> 8 kHz shimmer foldback too loud: {fold_dbc:.2} dBc"
    );
}
