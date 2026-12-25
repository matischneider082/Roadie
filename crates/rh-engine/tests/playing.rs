//! Editing, mixing and playing while the song runs, without stuck or doubled notes.

mod common;
use common::*;
use rh_model::*;

fn pad(tick: Tick, note: NoteId, key: u8, len: Tick) -> [SeqEvent; 2] {
    [on(tick, note, key), off(tick + len, note)]
}

#[test]
fn long_notes_are_picked_up_when_starting_in_the_middle() {
    let events = [pad(0, 1, 60, 7680), pad(3000, 2, 64, 1000)].concat();
    let mut rig = Rig::new(project(vec![track(1, events)]));
    rig.cmd(EngineCmd::Seek { tick: 3840 }); // the second note has 160 ticks left
    rig.cmd(EngineCmd::Play);
    rig.run(480);
    assert_eq!(rig.voices(), 1);
    rig.cmd(EngineCmd::Seek { tick: 9000 });
    rig.run_secs(1.0);
    assert_eq!(rig.voices(), 0);
    rig.cmd(EngineCmd::Seek { tick: 0 });
    rig.run(480);
    assert_eq!(rig.voices(), 1);
}

#[test]
fn stopping_ends_sequenced_notes_and_leaves_live_ones() {
    let mut rig = Rig::new(project(vec![track(1, pad(0, 1, 60, 96_000).to_vec())]));
    rig.cmd(EngineCmd::Play);
    rig.touch(1, 72);
    rig.run(4_800);
    assert_eq!(rig.voices(), 2);
    rig.cmd(EngineCmd::Stop);
    rig.run_secs(2.0);
    assert_eq!(rig.voices(), 1);
    rig.lift(1);
    rig.run_secs(2.0);
    assert_eq!(rig.voices(), 0);
}

#[test]
fn new_events_neither_double_nor_strand_sounding_notes() {
    let set = |events: Vec<SeqEvent>| EngineCmd::SetEvents { id: 1, events };
    let long = [pad(0, 1, 60, 7680), pad(0, 2, 64, 7680)].concat();
    let mut rig = Rig::new(project(vec![track(1, long.clone())]));
    rig.cmd(EngineCmd::Play);
    rig.run(24_000);
    for _ in 0..50 {
        rig.cmd(set(long.clone())); // a drag sends the same list again and again
        rig.run(100);
    }
    assert_eq!(rig.voices(), 2);
    let steady = &rig.heard[24_000..];
    let step = rh_lab::max_step(&rig.heard[12_000..24_000]);
    assert!(
        rh_lab::max_step(steady) < 1.5 * step,
        "resending events must not click"
    );
    // One note goes away, the other becomes shorter.
    rig.cmd(set(pad(0, 1, 60, 2400).to_vec()));
    rig.run_secs(0.5);
    assert_eq!(rig.voices(), 1);
    rig.run_secs(1.0);
    assert_eq!(rig.voices(), 0);
    rig.cmd(set(vec![]));
    rig.cmd(set(long));
    rig.run(480);
    assert_eq!(
        rig.voices(),
        2,
        "long notes that appear under the playhead begin"
    );
}

#[test]
fn a_pass_written_just_behind_the_playhead_is_caught() {
    let mut p = project(vec![track(1, vec![])]);
    p.cycle = Cycle {
        on: true,
        start: 0,
        end: 3840,
    };
    let mut rig = Rig::new(p);
    rig.cmd(EngineCmd::Record);
    rig.run(96_000 + 1_500); // 31 ms into the second lap, when the UI has answered
    rig.cmd(EngineCmd::SetEvents {
        id: 1,
        events: pad(10, 1, 60, 240).to_vec(),
    });
    rig.run(480);
    assert_eq!(rig.voices(), 1);
}

#[test]
fn mute_solo_and_volume_shape_what_is_heard() {
    let mut rig = Rig::new(project(vec![
        track(1, pad(0, 1, 60, 96_000).to_vec()),
        track(2, pad(0, 1, 67, 96_000).to_vec()),
    ]));
    rig.cmd(EngineCmd::Play);
    let peaks = |rig: &mut Rig, a: Mix, b: Mix| {
        rig.cmd(EngineCmd::SetMix { id: 1, mix: a });
        rig.cmd(EngineCmd::SetMix { id: 2, mix: b });
        rig.run_secs(0.1);
        rig.status();
        rig.run_secs(0.2);
        let s = rig.status();
        assert_eq!((s.tracks[0].id, s.tracks[1].id, s.tracks[2].id), (1, 2, 0));
        (s.tracks[0].peak, s.tracks[1].peak, s.master_peak[0])
    };
    let plain = Mix::default();
    let (mute, solo) = (
        Mix {
            mute: true,
            ..plain
        },
        Mix {
            solo: true,
            ..plain
        },
    );
    let (a, b, _) = peaks(&mut rig, plain, plain);
    assert!(a > 0.01 && b > 0.01);
    let (x, y, _) = peaks(&mut rig, mute, plain);
    assert!(x == 0.0 && (y - b).abs() < 0.2 * b);
    let (x, y, _) = peaks(&mut rig, solo, plain);
    assert!((x - a).abs() < 0.2 * a && y == 0.0);
    let (x, y, master) = peaks(&mut rig, Mix { mute: true, ..solo }, plain);
    assert_eq!((x, y), (0.0, 0.0));
    assert!(master < 1e-3);
    let (x, _, _) = peaks(
        &mut rig,
        Mix {
            volume: 1.0,
            ..plain
        },
        plain,
    );
    assert!(
        (1.8..2.2).contains(&(x / a)),
        "the top of the fader is +6 dB"
    );
    // The same through panning: hard left leaves the right channel.
    peaks(&mut rig, Mix { pan: -1.0, ..plain }, mute);
    rig.run_secs(0.5);
    rig.status();
    rig.run_secs(0.2);
    let [l, r] = rig.status().master_peak;
    assert!(l > 0.01 && r < 0.02 * l, "{l} {r}");
}

#[test]
fn live_notes_follow_solo_and_finish_on_the_track_they_began_on() {
    let mut rig = Rig::new(project(vec![track(1, vec![]), track(2, vec![])]));
    rig.touch(1, 60);
    rig.cmd(EngineCmd::SetArmed { id: Some(2) });
    rig.touch(2, 67);
    rig.run_secs(0.2);
    let s = rig.status();
    assert!(s.tracks[0].peak > 0.01 && s.tracks[1].peak > 0.01);
    rig.lift(1);
    rig.run_secs(2.0);
    rig.status();
    rig.run_secs(0.1);
    let s = rig.status();
    assert!(s.tracks[0].peak < 1e-4 && s.tracks[1].peak > 0.01);
    rig.cmd(EngineCmd::SetMix {
        id: 1,
        mix: Mix {
            solo: true,
            ..Mix::default()
        },
    });
    rig.run_secs(0.1);
    rig.status();
    rig.run_secs(0.1);
    assert_eq!(rig.status().tracks[1].peak, 0.0);
}

#[test]
fn nothing_armed_is_silent_but_still_reported() {
    let mut p = project(vec![track(1, vec![])]);
    p.armed = None;
    let mut rig = Rig::new(p);
    rig.cmd(EngineCmd::TouchOn {
        id: 1,
        key: 64,
        vel: 90,
        string: 2,
    });
    rig.cmd(EngineCmd::TouchBend { id: 1, semis: 0.5 });
    rig.run(4_800);
    let s = rig.status();
    assert_eq!(s.voices, 0);
    assert_eq!(rh_lab::peak(&rig.heard), 0.0);
    let string = StringLive {
        on: true,
        key: 64,
        fret: 5,
        vel: 90,
        bend: 0.5,
        level: 1.0,
    };
    assert_eq!((s.strings[1], s.keys), (string, [0, 0, 1, 0]));
    assert_eq!(rig.events().len(), 2);
    rig.cmd(EngineCmd::TouchBend { id: 1, semis: 2.3 });
    let s = rig.status();
    assert_eq!(
        (s.strings[1].key, s.strings[1].bend, s.keys),
        (64, 2.3, [0, 0, 1 << 2, 0]),
        "chord names follow a slide to the nearest key"
    );
    rig.cmd(EngineCmd::TouchBend { id: 1, semis: 0.5 });
    rig.lift(1);
    assert_eq!(rig.status().strings[1], StringLive::default());
    assert_eq!(
        story(&rig.events()),
        ["bend 2.3 @0", "bend 0.5 @0", "off @0"]
    );
}

#[test]
fn a_new_sound_takes_over_without_a_click() {
    let mut rig = Rig::new(project(vec![track(1, pad(0, 1, 48, 96_000).to_vec())]));
    rig.cmd(EngineCmd::Play);
    rig.run_secs(1.0);
    let calm = rh_lab::max_step(&rig.heard[24_000..]);
    let mut flute = organ();
    flute.layers[0].voice = VoiceParams::Organ(OrganParams {
        drawbars: [0, 0, 8, 0, 0, 0, 0, 0, 0],
        ..OrganParams::default()
    });
    for _ in 0..4 {
        rig.cmd(EngineCmd::SetPatch {
            id: 1,
            patch: flute.clone(),
        });
        rig.run_secs(0.05);
        rig.cmd(EngineCmd::SetPatch {
            id: 1,
            patch: organ(),
        });
        rig.run_secs(0.05);
    }
    assert!(
        rh_lab::max_step(&rig.heard[48_000..]) < 3.0 * calm,
        "no click"
    );
    rig.run_secs(2.0);
    assert_eq!(
        rig.voices(),
        1,
        "the pad carries on in the new sound and the old ones are gone"
    );
}

#[test]
fn a_replaced_sound_rings_out_and_is_handed_back() {
    let mut p = project(vec![track(1, vec![])]);
    let slow = SynthParams {
        release_ms: 3000.0,
        sustain: 1.0,
        ..SynthParams::default()
    };
    p.tracks[0].patch.layers[0].voice = VoiceParams::Synth(slow);
    p.tracks[0].patch.macros[5] = 0.5;
    let mut rig = Rig::new(p);
    rig.touch(1, 60);
    rig.run_secs(0.5);
    let before = rh_lab::rms(&rig.heard[19_200..]);
    rig.cmd(EngineCmd::SetPatch {
        id: 1,
        patch: organ(),
    });
    rig.run_secs(2.0);
    let held = rh_lab::rms(&rig.heard[96_000..]);
    assert!(
        held > 0.8 * before,
        "a held note goes on: {held} of {before}"
    );
    rig.lift(1);
    rig.run_secs(0.5);
    let ringing = rh_lab::rms(&rig.heard[139_200..]);
    assert!(ringing > 0.05 * before, "{ringing} left of {before}");
    let (mut l, mut r) = ([0.0; 480], [0.0; 480]);
    let mut returned = 0;
    for _ in 0..150 {
        rig.engine.process(&mut l, &mut r);
        returned += rig.engine.take_garbage().is_some() as usize;
    }
    assert_eq!((returned, rig.voices()), (1, 0));
    assert!(rh_lab::peak(&l) < 1e-3);
}

#[test]
fn a_host_that_never_collects_garbage_gets_it_with_the_next_command() {
    let mut rig = Rig::new(project(vec![track(1, vec![])]));
    rig.cmd(EngineCmd::RemoveTrack { id: 1 });
    rig.engine.process(&mut [0.0; 9_600], &mut [0.0; 9_600]);
    let mut apply = || {
        rig.engine
            .apply(rh_engine::prepare(EngineCmd::Play, RATE))
            .is_empty()
    };
    assert_eq!((apply(), apply()), (false, true));
}

#[test]
fn moving_only_the_macros_keeps_the_sound_running() {
    let mut rig = Rig::new(project(vec![track(1, vec![])]));
    rig.touch(1, 60);
    rig.run(4_800);
    let mut patch = organ();
    patch.macros[0] = 0.9;
    let events = pad(0, 1, 40, 960).to_vec();
    rig.cmd(EngineCmd::PutTrack {
        track: EngineTrack {
            patch: patch.clone(),
            ..track(1, events)
        },
    });
    rig.cmd(EngineCmd::SetPatch { id: 1, patch });
    rig.run_secs(3.0);
    assert_eq!(rig.voices(), 1, "the held note is still there");
    rig.lift(1);
    rig.run_secs(2.0);
    assert_eq!(rig.voices(), 0);
}

/// A host that prepares on the audio thread gets the same sound for less work.
#[test]
fn a_thrifty_preparer_sounds_the_same() {
    let song = || project(vec![track(1, pad(0, 1, 48, 96_000).to_vec())]);
    let mut patch = organ();
    let mut cmds = vec![EngineCmd::Load { project: song() }, EngineCmd::Play];
    for i in 0..12 {
        match i % 4 {
            0 => patch.shape.amp = [AmpKind::Tweed, AmpKind::None][i / 4 % 2],
            1 => patch.layers[0].level = 0.4,
            2 => patch.motion = MotionKind::Tremolo,
            _ => patch.layers[0].transpose += 5,
        }
        let patch = patch.clone();
        cmds.push(EngineCmd::SetPatch { id: 1, patch });
    }
    let mut preparer = rh_engine::Preparer::new(RATE);
    let mut thrifty = rh_engine::Engine::new(RATE);
    let mut usual = rh_engine::Engine::new(RATE);
    for cmd in cmds {
        drop(thrifty.apply(preparer.prepare(cmd.clone())));
        drop(usual.apply(rh_engine::prepare(cmd, RATE)));
        for _ in 0..20 {
            let [mut a, mut b, mut c, mut d] = [[0.0f32; 480]; 4];
            thrifty.process(&mut a, &mut b);
            usual.process(&mut c, &mut d);
            assert_eq!((a, b), (c, d));
        }
    }
}

/// Turning a knob of the pedalboard, or pressing one of its switches, rebuilds no voice.
#[test]
fn the_pedalboard_changes_under_ringing_notes() {
    let turns: [fn(&mut Patch); 6] = [
        |p| p.dirt.kind = DirtKind::Fuzz,
        |p| p.shape.amp = AmpKind::Tweed,
        |p| p.shape.squash = 0.7,
        |p| p.motion = MotionKind::Chorus,
        |p| p.gain_db = -3.0,
        |p| (p.bypass.amp, p.bypass.dirt) = (true, true),
    ];
    let mut patch = organ();
    let mut rig = Rig::new(project(vec![track(1, pad(0, 1, 48, 96_000).to_vec())]));
    rig.cmd(EngineCmd::Play);
    rig.touch(1, 60);
    rig.run_secs(0.5);
    for (i, turn) in turns.into_iter().enumerate() {
        turn(&mut patch);
        let new = patch.clone();
        // Both ways a sound can arrive.
        rig.cmd(if i % 2 == 0 {
            EngineCmd::SetPatch { id: 1, patch: new }
        } else {
            let events = pad(0, 1, 48, 96_000).to_vec();
            let track = track(1, events);
            EngineCmd::PutTrack {
                track: EngineTrack {
                    patch: new,
                    ..track
                },
            }
        });
        for _ in 0..10 {
            rig.run_secs(0.02);
            assert_eq!(rig.voices(), 2, "no voice more or less after turn {i}");
        }
        assert!(rh_lab::rms(&rig.heard[rig.heard.len() - 4_800..]) > 0.01);
    }
    // They are the same notes, so they end when they are let go of.
    rig.lift(1);
    rig.cmd(EngineCmd::Stop);
    rig.run_secs(2.0);
    assert_eq!(rig.voices(), 0);
}

#[test]
fn tracks_come_and_go_while_playing() {
    let mut rig = Rig::new(project(vec![track(1, pad(0, 1, 60, 96_000).to_vec())]));
    rig.cmd(EngineCmd::Play);
    rig.run(24_000);
    for id in 2..40 {
        rig.cmd(EngineCmd::PutTrack {
            track: track(id, pad(0, 1, 60, 96_000).to_vec()),
        });
    }
    rig.run(4_800);
    assert_eq!(
        rig.voices() as usize,
        MAX_TRACKS,
        "tracks beyond the limit are ignored"
    );
    for id in 1..40 {
        rig.cmd(EngineCmd::RemoveTrack { id });
    }
    rig.run_secs(1.0);
    let s = rig.status();
    assert_eq!((s.voices, s.state), (0, TransportState::Playing));
    assert!(s.tracks.iter().all(|t| t.id == 0));
}

#[test]
fn loading_stops_and_starts_afresh() {
    let mut rig = Rig::new(project(vec![track(1, pad(0, 1, 60, 96_000).to_vec())]));
    rig.cmd(EngineCmd::Record);
    rig.touch(1, 64);
    rig.run(24_000);
    rig.cmd(EngineCmd::Load {
        project: project(vec![track(1, vec![])]),
    });
    assert_eq!(
        story(&rig.events()).last().map(String::as_str),
        Some("stop @960")
    );
    rig.run_secs(1.0);
    let s = rig.status();
    assert_eq!(
        (s.state, s.tick, s.voices),
        (TransportState::Stopped, 0.0, 0)
    );
}

#[test]
fn the_pedal_comes_up_on_the_track_it_went_down_on() {
    let mut rig = Rig::new(project(vec![track(1, vec![]), track(2, vec![])]));
    rig.engine.midi(&[0xB0, 64, 127]);
    rig.touch(1, 60);
    rig.run(4_800);
    rig.lift(1);
    rig.run_secs(1.0);
    assert_eq!(rig.voices(), 1, "held by the pedal");
    rig.cmd(EngineCmd::SetArmed { id: Some(2) });
    rig.engine.midi(&[0xB0, 64, 0]);
    rig.run_secs(2.0);
    assert_eq!(rig.voices(), 0);
}

#[test]
fn stopping_lets_go_of_sequenced_notes_under_a_held_pedal() {
    let mut rig = Rig::new(project(vec![track(1, pad(0, 1, 60, 480).to_vec())]));
    rig.engine.midi(&[0xB0, 64, 127]);
    rig.cmd(EngineCmd::Play);
    rig.run(24_000);
    assert_eq!(rig.voices(), 1, "the pedal holds the sequenced note too");
    rig.cmd(EngineCmd::Stop);
    rig.touch(1, 72);
    rig.lift(1);
    rig.run_secs(2.0);
    assert_eq!(
        rig.voices(),
        1,
        "only the new note, for the pedal is still down"
    );
    rig.engine.midi(&[0xB0, 64, 0]);
    rig.run_secs(2.0);
    assert_eq!(rig.voices(), 0);
}

/// Everything held by hand when the sound changes stays in the old one until it is let go, whether
/// by lifting the finger or the pedal.
#[test]
fn held_notes_survive_a_change_of_sound() {
    let mut other = organ();
    other.gain_db = -3.0;
    other.play.velocity_curve = 1.0;
    let change = |rig: &mut Rig| {
        rig.cmd(EngineCmd::SetPatch {
            id: 1,
            patch: other.clone(),
        });
    };
    let mut rig = Rig::new(project(vec![track(1, vec![])]));
    rig.touch(1, 60);
    rig.touch(2, 64);
    rig.run_secs(0.5);
    let calm = rh_lab::max_step(&rig.heard[12_000..]);
    change(&mut rig);
    rig.cmd(EngineCmd::TouchBend { id: 1, semis: 1.0 });
    rig.run_secs(3.0);
    assert_eq!(rig.voices(), 2);
    assert!(rh_lab::max_step(&rig.heard[12_000..]) < 1.5 * calm);
    rig.lift(1);
    rig.run_secs(3.0);
    assert_eq!(rig.voices(), 1, "each until its own finger leaves");
    rig.touch(3, 67);
    rig.lift(2);
    rig.run_secs(3.0);
    assert_eq!(rig.voices(), 1, "and new ones play the new sound");
    rig.lift(3);
    // The same under the pedal, pressed before the change or after it.
    for pedal_first in [true, false] {
        rig.run_secs(2.0);
        if pedal_first {
            rig.engine.midi(&[0xB0, 64, 127]);
        }
        rig.touch(1, 60);
        rig.run_secs(0.2);
        rig.cmd(EngineCmd::SetPatch {
            id: 1,
            patch: organ(),
        });
        rig.run_secs(0.1);
        change(&mut rig);
        rig.engine.midi(&[0xB0, 64, 127]);
        rig.lift(1);
        rig.run_secs(3.0);
        assert_eq!(rig.voices(), 1, "held by the pedal");
        rig.engine.midi(&[0xB0, 64, 0]);
        rig.run_secs(3.0);
        assert_eq!(rig.voices(), 0, "pedal first: {pedal_first}");
    }
    // Nothing stays behind when its track goes.
    rig.touch(1, 60);
    change(&mut rig);
    rig.cmd(EngineCmd::RemoveTrack { id: 1 });
    rig.run_secs(0.2);
    assert_eq!(rig.voices(), 0);
    rig.lift(1);
}

/// A small, repeatable source of randomness.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

fn random_events(d: &mut Dice) -> Vec<SeqEvent> {
    let mut events = vec![];
    for _ in 0..d.roll(30) {
        let (tick, note) = (d.roll(4000) as Tick, d.roll(12) as NoteId);
        events.push(on(tick, note, d.roll(128) as u8));
        if d.roll(4) > 0 {
            events.push(off(tick + d.roll(3000) as Tick, note));
        }
    }
    events
}

fn random_cmd(d: &mut Dice) -> EngineCmd {
    let id = 1 + d.roll(4) as TrackId;
    let finger = d.roll(20) as u32;
    let mut patch = organ();
    patch.gain_db = d.roll(3) as f32;
    patch.bypass.space = d.roll(2) == 0;
    // Another instrument, not just another setting of the pedalboard.
    patch.layers[0].transpose = 12 * d.roll(2) as i8;
    match d.roll(30) {
        24 => EngineCmd::SetTuner { on: d.roll(3) == 0 },
        25..=28 => {
            let note = d.roll(5) as NoteId;
            EngineCmd::Guest {
                player: 1 + d.roll(3) as u8,
                track: id,
                tick: d.roll(5000) as f64,
                later: d.roll(2) == 0,
                hearing: [Hearing::Now, Hearing::Before, Hearing::Apart][d.roll(3) as usize],
                ev: match d.roll(5) {
                    0 | 1 => strike(note, d.roll(128) as u8),
                    2 => PerfEvent::Bend { note, semis: 1.0 },
                    _ => PerfEvent::Off { note },
                },
            }
        }
        29 => EngineCmd::GuestLeft {
            player: 1 + d.roll(3) as u8,
        },
        0 | 1 => EngineCmd::Play,
        2 => EngineCmd::Stop,
        3 => EngineCmd::Record,
        4 => EngineCmd::RecordOnFirstNote,
        5 => EngineCmd::PunchOut,
        6 => EngineCmd::Seek {
            tick: d.roll(5000) as Tick,
        },
        7 => EngineCmd::Panic,
        8 | 9 => EngineCmd::SetEvents {
            id,
            events: random_events(d),
        },
        10 => EngineCmd::PutTrack {
            track: EngineTrack {
                patch,
                ..track(id, random_events(d))
            },
        },
        11 => EngineCmd::RemoveTrack { id },
        12 => EngineCmd::SetPatch { id, patch },
        13 => EngineCmd::SetArmed {
            id: (id < 4).then_some(id),
        },
        14 => EngineCmd::SetTempo {
            bpm: 40.0 + d.roll(300) as f32,
        },
        15 | 16 => {
            let (start, len) = (d.roll(3000) as Tick, d.roll(3000) as Tick);
            EngineCmd::SetCycle {
                cycle: Cycle {
                    on: d.roll(3) > 0,
                    start,
                    end: start + len,
                },
            }
        }
        17 => EngineCmd::SetTimeSig {
            sig: TimeSig {
                num: 1 + d.roll(7) as u8,
                den: 4,
            },
        },
        18 => EngineCmd::SetMetronome {
            metronome: Metronome {
                on: d.roll(2) > 0,
                count_in_bars: d.roll(3) as u8,
                ..Metronome::default()
            },
        },
        19 => EngineCmd::TouchOff { id: finger },
        _ => EngineCmd::TouchOn {
            id: finger,
            key: d.roll(128) as u8,
            vel: 90,
            string: d.roll(9) as u8,
        },
    }
}

/// Takes must open and close alternately, and recorded notes must lie inside one.
fn check_takes(events: &[EngineEvent], open: &mut bool) {
    for e in events {
        match e {
            EngineEvent::RecordStarted { .. } => {
                assert!(!std::mem::replace(open, true), "started twice")
            }
            EngineEvent::RecordStopped { .. } => {
                assert!(std::mem::replace(open, false), "stopped twice")
            }
            EngineEvent::CycleWrapped => assert!(*open, "a pass without a take"),
            EngineEvent::Performed { recording, .. } => {
                assert!(*open || !recording, "a stray note")
            }
            _ => {}
        }
    }
}

#[test]
fn nothing_ever_hangs_whatever_is_thrown_at_it() {
    for seed in 1..=12 {
        let mut d = Dice(0x9E37_79B9_7F4A_7C15u64.wrapping_mul(seed));
        let mut rig = Rig::new(project(
            (1..4).map(|id| track(id, random_events(&mut d))).collect(),
        ));
        let mut open = false;
        for _ in 0..400 {
            rig.cmd(random_cmd(&mut d));
            match d.roll(6) {
                0 => rig.engine.midi(&[0x90, d.roll(128) as u8, 100]),
                1 => rig.engine.midi(&[0x90, d.roll(128) as u8, 0]),
                2 => rig.engine.midi(&[0xB0, 64, (d.roll(2) * 127) as u8]),
                3 => {
                    let bytes =
                        [d.roll(256), d.roll(256), d.roll(256), d.roll(256)].map(|b| b as u8);
                    rig.engine.midi(&bytes[..d.roll(5) as usize]);
                }
                _ => {}
            }
            let (frames, block) = (d.roll(4000) as usize, 1 + d.roll(700) as usize);
            rig.run_in(frames, block);
            check_takes(&rig.events(), &mut open);
        }
        if seed % 2 == 0 {
            // Let go of everything the polite way: no panic button.
            rig.cmd(EngineCmd::Stop);
            (0..20).for_each(|finger| rig.lift(finger));
            (1..=3).for_each(|player| rig.cmd(EngineCmd::GuestLeft { player }));
            rig.engine.midi_disconnected();
            rig.run_secs(4.0);
        } else {
            rig.cmd(EngineCmd::Stop);
            rig.cmd(EngineCmd::Panic);
            rig.run_secs(0.1);
        }
        check_takes(&rig.events(), &mut open);
        assert!(!open, "seed {seed}: a take was never closed");
        assert_eq!(rig.voices(), 0, "seed {seed}: stuck notes");
    }
}
