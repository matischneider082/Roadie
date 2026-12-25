//! Ghost notes: what each clean-up level lets through, for a player whose ordinary note is velocity
//! 20. What it makes of whole pieces is in `recordings.rs`.

mod common;
use common::*;
use rh_model::*;
use Cleanup::{Light, Medium, Off, Strong};
use GuitarMode::{Mpe, Multi, Single};

const LEVELS: [Cleanup; 4] = [Off, Light, Medium, Strong];
const HARD: u8 = 50;

fn rig(switch: GuitarMode, cleanup: Cleanup) -> Rig {
    let mode = match switch {
        Single => ModeSetting::Single,
        Multi => ModeSetting::Multi,
        Mpe => ModeSetting::Mpe,
    };
    let mut rig = Rig::with_config(
        switch,
        InputConfig {
            mode,
            cleanup,
            ..InputConfig::default()
        },
    );
    rig.warm_up();
    rig.now += 5.0;
    rig
}

/// Which levels still play the note that `play` ends with?
fn heard(switch: GuitarMode, play: impl Fn(&mut Rig)) -> [bool; 4] {
    LEVELS.map(|level| {
        let mut rig = rig(switch, level);
        play(&mut rig);
        let played = rig.keys().last() == Some(&rig.struck);
        rig.damp_all();
        assert!(rig.sounding().is_empty());
        rig.finish();
        played
    })
}

/// A hard pluck, then something weaker on another string: which levels play the second one?
fn after_hard(hard: (u8, u8), secs: f64, weak: (u8, u8, u8)) -> [bool; 4] {
    LEVELS.map(|level| {
        let mut rig = rig(Mpe, level);
        rig.pluck(hard.0, hard.1, HARD);
        rig.now += secs;
        rig.pluck(weak.0, weak.1, weak.2);
        let played = rig.ons().len() == 2;
        rig.damp_all();
        rig.finish();
        played
    })
}

#[test]
fn whispers_are_cut_level_by_level() {
    let alone = |vel| heard(Mpe, |rig| rig.pluck(3, 5, vel));
    assert_eq!(alone(3), [true, false, false, false]);
    assert_eq!(alone(6), [true, true, false, false]);
    assert_eq!(alone(9), [true, true, true, false]);
    assert_eq!(alone(14), [true; 4]);
}

/// The promise behind the default: soft playing is never swallowed, whatever else is going on.
#[test]
fn light_never_drops_a_note_of_two_thirds_the_usual_strength() {
    let mut random = Random(99);
    for switch in [Single, Multi, Mpe] {
        let mut rig = rig(switch, Light);
        let mut played = 0;
        for _ in 0..3000 {
            // The middle of these is about 36.
            let vel = if random.below(3) == 0 {
                60
            } else {
                24 + random.below(20) as u8
            };
            rig.pluck(1 + random.below(6) as u8, random.below(24) as u8, vel);
            played += 1;
            rig.now += f64::from(random.below(40)) * 0.001;
        }
        assert_eq!(rig.ons().len(), played, "{switch:?}");
        rig.finish();
    }
}

#[test]
fn soft_means_soft_for_this_player() {
    let mut rig = Rig::new(Mpe);
    for i in 0..100 {
        rig.pluck(i % 6 + 1, 5, 90 + i % 30);
        rig.ring(0.1);
        rig.damp_all();
    }
    rig.now += 5.0;
    let before = rig.ons().len();
    rig.pluck(3, 5, 14);
    assert_eq!(
        rig.ons().len(),
        before,
        "nothing for somebody who hits hard"
    );
    let mut rig = Rig::new(Mpe);
    for i in 0..100 {
        rig.pluck(i % 6 + 1, 5, 5 + i % 5);
        rig.ring(0.1);
        rig.damp_all();
    }
    rig.now += 5.0;
    let before = rig.ons().len();
    rig.pluck(3, 5, 3);
    assert_eq!(
        rig.ons().len(),
        before + 1,
        "a note for one who barely touches"
    );
}

#[test]
fn harmonics_of_a_ringing_string() {
    // The same string jumps an octave or a twelfth by itself, softly. The old note ends first.
    let same_string = |interval: u8, vel| {
        heard(Mpe, |rig| {
            rig.pluck(6, 3, HARD);
            rig.ring(0.2);
            rig.strike(6, 43 + interval, vel);
        })
    };
    assert_eq!(same_string(12, 10), [true, false, false, false]);
    assert_eq!(same_string(19, 16), [true, true, false, false]);
    assert_eq!(same_string(12, 22), [true, true, true, false]);
    assert_eq!(same_string(12, 40), [true; 4], "a deliberate octave");
    assert_eq!(same_string(7, 30), [true; 4], "a fifth is a melody");
}

#[test]
fn soft_octaves_over_a_loud_bass_are_music() {
    let fingerstyle = after_hard((5, 3), 0.3, (2, 1, 13));
    assert_eq!(
        fingerstyle, [true; 4],
        "a fretted string does not ring by itself"
    );
    let open_string = after_hard((6, 0), 0.3, (1, 0, 13));
    assert_eq!(open_string, [true, true, true, false], "an open one may");
}

#[test]
fn double_triggers_on_one_string() {
    let again = |secs: f64, vel| {
        LEVELS.map(|level| {
            let mut rig = rig(Multi, level);
            rig.pluck(2, 5, HARD);
            rig.now += secs;
            rig.pluck(2, 5, vel);
            rig.ons().len() == 2
        })
    };
    assert_eq!(again(0.03, 8), [true, false, false, false]);
    assert_eq!(again(0.03, 14), [true, true, false, false]);
    assert_eq!(again(0.075, 24), [true, true, true, false]);
    assert_eq!(again(0.15, 24), [true; 4], "a repeated note");
    assert_eq!(again(0.03, 45), [true; 4], "a fast tremolo");
}

#[test]
fn neighbours_shaken_by_a_hard_pluck() {
    let beside = |secs, vel| after_hard((5, 3), secs, (4, 2, vel));
    assert_eq!(beside(0.005, 8), [true, false, false, false]);
    assert_eq!(beside(0.012, 14), [true, true, false, false]);
    assert_eq!(beside(0.020, 19), [true, true, true, false]);
    assert_eq!(beside(0.012, 30), [true; 4], "a strum");
    assert_eq!(beside(0.100, 13), [true; 4], "an arpeggio");
    let further = after_hard((5, 3), 0.012, (2, 1, 13));
    assert_eq!(further, [true; 4], "not a neighbour");
}

/// Octave shapes: strings 6 and 4 fretted, the finger lying across 5, and the open D shaking along.
#[test]
fn open_strings_under_a_hand_up_the_neck() {
    let open_d = |fret: u8, vel| {
        heard(Multi, |rig| {
            rig.pluck(5, fret + 2, 25);
            rig.ring(0.3);
            rig.damp_all();
            rig.ring(0.2);
            rig.pluck(6, fret, HARD);
            rig.now += 0.004;
            rig.pluck(4, 0, vel);
        })
    };
    assert_eq!(open_d(5, 9), [true, false, false, false]);
    assert_eq!(open_d(5, 30), [true; 4], "meant");
    assert!(
        open_d(1, 9)[1],
        "down here open strings belong to the chord"
    );
}

#[test]
fn slides_and_hammer_ons_are_notes_however_soft() {
    let slid = |vel| {
        heard(Multi, |rig| {
            rig.pluck(3, 5, 30);
            rig.ring(0.5);
            rig.slide(3, 6, vel);
        })
    };
    assert_eq!(slid(2), [true, true, false, false]);
    assert_eq!(slid(5), [true, true, true, false]);
    assert_eq!(slid(9), [true; 4]);
}

#[test]
fn a_diminuendo_is_music() {
    let mut rig = rig(Mpe, Light);
    let fading = [18, 11, 7, 4, 3];
    for vel in fading {
        rig.pluck(6, 10, vel);
        rig.ring(0.6);
        rig.damp(6);
        rig.now += 0.04;
    }
    assert_eq!(rig.ons().len(), fading.len());
    rig.finish();
}

#[test]
fn noises_of_a_chord_being_let_go() {
    let heard = heard(Mpe, |rig| {
        rig.strum([-1, 5, 7, 5, 5, -1], 24);
        rig.ring(0.6);
        rig.damp_all();
        rig.now += 0.08;
        rig.pluck(4, 6, 6);
    });
    assert_eq!(heard, [true, false, false, false]);
}

#[test]
fn notes_below_the_open_string() {
    let below = |vel| heard(Mpe, |rig| rig.strike(5, 40, vel));
    assert_eq!(below(9), [true, false, false, false]);
    assert_eq!(
        below(40),
        [true, true, false, false],
        "Light forgives a guitar tuned down"
    );
    // Without strings there is no such thing: a keyboard has bass notes.
    let mut single = rig(Single, Strong);
    single.send(&[0x90, 24, 90]);
    assert_eq!(single.keys(), [24]);
}

#[test]
fn everything_that_belongs_to_a_ghost_goes_with_it() {
    for switch in [Multi, Mpe] {
        let mut rig = rig(switch, Medium);
        rig.envelope = true;
        rig.pluck(4, 5, HARD);
        rig.ring(0.2);
        let before = rig.log.clone();
        // The guitar reports a ghost on the same string while the real note still rings.
        let channel = if switch == Mpe { 4 } else { 3 };
        rig.send(&[0x90 | channel, 67, 10]);
        rig.send(&[0xE0 | channel, 0, 80]);
        rig.send(&[0xB0 | channel, 11, 3]);
        assert_eq!(rig.log, before);
        assert_eq!(
            rig.input.strings()[3].key,
            55,
            "the real note is still there"
        );
        rig.send(&[0x80 | channel, 67, 0]);
        assert_eq!(rig.log, before);
        // From here on the string speaks for the real note again.
        rig.ring(0.3);
        assert!(matches!(
            rig.perf().last(),
            Some(PerfEvent::Bend { .. } | PerfEvent::Expr { .. })
        ));
        assert!(rig.log.len() > before.len());
        rig.damp_all();
        assert!(matches!(rig.perf().last(), Some(PerfEvent::Off { .. })));
        rig.finish();
    }
}

/// The guitar loses count of a ringing string, calls it an octave higher and drops the right name.
#[test]
fn a_string_heard_an_octave_off_rings_on() {
    let mut rig = rig(Multi, Light);
    rig.pluck(4, 5, HARD);
    rig.ring(0.3);
    rig.send(&[0x93, 67, 9]);
    rig.send(&[0x83, 55, 0]);
    rig.now += 0.2;
    assert_eq!(rig.ons().len(), 1);
    assert_eq!(rig.sounding().len(), 1, "the string never stopped");
    assert_eq!(rig.input.strings()[3].key, 55);
    rig.send(&[0xE3, 0, 80]);
    assert!(rig.bend_of(4) > 0.4, "and it can still be bent");
    // It sees its mistake, makes it again, and then the string is damped.
    rig.send(&[0x93, 55, 5]);
    rig.send(&[0x83, 67, 0]);
    rig.now += 0.1;
    assert_eq!(rig.sounding().len(), 1);
    rig.send(&[0x93, 67, 5]);
    rig.send(&[0x83, 55, 0]);
    rig.now += 0.1;
    rig.send(&[0x83, 67, 0]);
    assert!(rig.sounding().is_empty());
    assert_eq!(rig.ons().len(), 1);
    rig.finish();
}

/// A chord in mode I with a ghost in it still bends.
#[test]
fn a_ghost_does_not_stop_bends_in_single_mode() {
    let mut rig = rig(Single, Light);
    rig.send(&[0xB0, 121, 0]);
    rig.log.clear();
    rig.send(&[0x90, 60, 50]);
    rig.send(&[0x90, 72, 2]);
    rig.send(&[0xE0, 127, 127]);
    assert_eq!(rig.ons().len(), 1);
    assert!((rig.bends().last().unwrap() - 2.0).abs() < 0.2);
    rig.send(&[0x80, 72, 0]);
    assert_eq!(rig.sounding().len(), 1);
}

#[test]
fn a_ghost_of_the_same_key_does_not_leave_a_note_hanging() {
    let mut rig = rig(Multi, Medium);
    rig.send(&[0x92, 57, 50]);
    rig.now += 0.02;
    rig.send(&[0x92, 57, 10]);
    assert_eq!(rig.ons().len(), 1);
    rig.now += 0.5;
    rig.send(&[0x82, 57, 0]);
    assert!(rig.sounding().is_empty());
}

/// Tuning means plucking one open string at a time, often barely.
#[test]
fn the_tuner_hears_every_pluck_but_not_the_strings_that_shake_along() {
    let mut rig = rig(Multi, Strong);
    rig.input.set_tuner(true);
    for string in 1..=6 {
        rig.pluck(string, 0, 4);
        rig.ring(0.5);
        assert!(rig.input.strings()[usize::from(string) - 1].on);
        rig.damp_all();
        rig.ring(0.5);
    }
    rig.pluck(6, 0, 25);
    rig.now += 0.01;
    rig.pluck(1, 0, 3);
    assert!(!rig.input.strings()[0].on);
    rig.damp_all();
    rig.input.set_tuner(false);
    rig.now += 5.0;
    let before = rig.ons().len();
    rig.pluck(5, 0, 4);
    assert_eq!(rig.ons().len(), before, "back to strict");
}

/// The guitar sometimes ends a sliding note a moment before it reports where the slide has got to.
#[test]
fn a_slide_may_skip_but_a_finger_may_not_squeak() {
    let after_gap = |frets: (u8, u8), gap: f64| {
        heard(Multi, |rig| {
            rig.pluck(3, frets.0, 30);
            rig.ring(0.5);
            rig.damp(3);
            rig.now += gap;
            rig.pluck(3, frets.1, 5);
        })[1]
    };
    assert!(after_gap((5, 6), 0.010));
    assert!(
        !after_gap((5, 9), 0.010),
        "too far for a finger that never left"
    );
    assert!(!after_gap((3, 0), 0.010), "the open string, let go");
}
