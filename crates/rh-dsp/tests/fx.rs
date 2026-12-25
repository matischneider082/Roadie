//! The effects and the track chain, heard from outside: levels, tails, clicks and real-time safety.

use rh_dsp::{find_patch, Click, Limiter, Reverb, TrackSound, MAX_BLOCK};
use rh_lab as lab;
use rh_model::{
    AmpKind, Bypass, Dirt, DirtKind, LiveParams, MotionKind, Patch, Shape, VoiceParams, MACRO_NAMES,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

const SR: f32 = 48_000.0;
const CEILING: f32 = 0.966_1; // -0.3 dBFS
const MOTIONS: [MotionKind; 8] = [
    MotionKind::None,
    MotionKind::Tremolo,
    MotionKind::AutoPan,
    MotionKind::Chorus,
    MotionKind::Rotary,
    MotionKind::Phaser,
    MotionKind::Flanger,
    MotionKind::Wah,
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

const AMPS: [AmpKind; 10] = [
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
    };
    Patch {
        shape,
        ..velvet(MotionKind::None, macros)
    }
}

const DIRTS: [DirtKind; 4] = [
    DirtKind::None,
    DirtKind::Overdrive,
    DirtKind::Distortion,
    DirtKind::Fuzz,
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
    for drive in [0.0, 0.5, 1.0] {
        let knobs = [0.5, drive, 0.0, 0.0, 0.0, 0.5];
        let plain = play(&velvet(MotionKind::None, knobs));
        for amp in AMPS {
            let patch = Patch {
                shape: Shape {
                    amp,
                    ..Shape::default()
                },
                ..velvet(MotionKind::None, knobs)
            };
            let change = play(&patch) - plain;
            // A radio has no bass to give back, so a chord loses more.
            let slack = if amp == AmpKind::Radio { 6.0 } else { 4.0 };
            assert!(change.abs() < slack, "{amp:?} at {drive}: {change:+.1} dB");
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
