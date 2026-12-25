//! The session and the real engine working together, wired the way the apps wire them.

mod common;

use common::{check_project, BAR};
use rh_engine::{prepare, Engine};
use rh_model::*;
use rh_session::{catalog, Session, PREVIEW_TOUCH};

const RATE: f32 = 48_000.0;
const BLOCK: usize = 240;
/// At 120 beats per minute one block is this many ticks; timing cannot be finer than that here.
const BLOCK_TICKS: Tick = 10;

struct Studio {
    s: Session,
    engine: Engine,
    /// Loudest sample since it was last looked at.
    peak: f32,
}

impl Studio {
    fn new(template: Template) -> Self {
        let mut studio = Self {
            s: Session::new(),
            engine: Engine::new(RATE),
            peak: 0.0,
        };
        studio.act(Action::NewProject { template });
        studio.act(Action::SetTempo { bpm: 120.0 });
        studio
    }

    fn send(&mut self, cmds: Vec<EngineCmd>) {
        for cmd in cmds {
            drop(self.engine.apply(prepare(cmd, RATE)));
        }
    }

    fn act(&mut self, action: Action) {
        let cmds = self.s.dispatch(action);
        self.send(cmds);
        check_project(&self.s.view().project);
    }

    fn block(&mut self) {
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        self.engine.process(&mut l, &mut r);
        self.peak = l.iter().chain(&r).fold(self.peak, |p, v| p.max(v.abs()));
        while self.engine.take_garbage().is_some() {}
        while let Some(event) = self.engine.poll_event() {
            let cmds = self.s.on_event(event);
            self.send(cmds);
        }
        let status = self.engine.status();
        self.s.on_status(&status);
    }

    /// Let `beats` pass.
    fn run(&mut self, beats: f64) {
        for _ in 0..(beats * 0.5 * RATE as f64 / BLOCK as f64).round() as usize {
            self.block();
        }
    }

    /// Play a note on the guitar for so many beats.
    fn pluck(&mut self, key: u8, beats: f64) {
        self.engine.midi(&[0x90, key, 100]);
        self.run(beats);
        self.engine.midi(&[0x80, key, 0]);
    }

    fn state(&mut self) -> TransportState {
        self.engine.status().state
    }

    fn tick(&mut self) -> f64 {
        self.engine.status().tick
    }

    fn quiet(&mut self) {
        self.run(16.0);
        self.peak = 0.0;
    }

    fn click_off(&mut self) {
        let metronome = Metronome {
            on: false,
            on_while_recording: false,
            ..Metronome::default()
        };
        self.act(Action::SetMetronome { metronome });
    }

    /// `(start, len, key)` on the armed track.
    fn notes(&self) -> Vec<(Tick, Tick, u8)> {
        let view = self.s.view();
        let track = view
            .project
            .tracks
            .iter()
            .find(|t| Some(t.id) == view.armed)
            .unwrap();
        let notes = |r: &Region| {
            let start = r.start;
            r.notes
                .iter()
                .map(|n| (start + n.start, n.len, n.key))
                .collect::<Vec<_>>()
        };
        track.regions.iter().flat_map(notes).collect()
    }
}

fn assert_near(notes: &[(Tick, Tick, u8)], expected: &[(Tick, Tick, u8)]) {
    let near = |a: Tick, b: Tick| (a - b).abs() <= 2 * BLOCK_TICKS;
    let same = notes.len() == expected.len()
        && notes
            .iter()
            .zip(expected)
            .all(|(a, b)| near(a.0, b.0) && near(a.1, b.1) && a.2 == b.2);
    assert!(same, "recorded {notes:?}\nexpected {expected:?}");
}

#[test]
fn radio_drums_loop_off_the_timeline_and_yield_to_the_transport() {
    let mut studio = Studio::new(Template::JustPlay);
    let before = studio.s.view().project.clone();
    let preview = || Action::PreviewGroove {
        groove: Some("four-on-the-floor".into()),
    };
    studio.act(preview());
    for _ in 0..3 {
        studio.peak = 0.0;
        for _ in 0..1500 {
            studio.block();
        }
        let status = studio.engine.status();
        assert!(status.previewing_groove && studio.peak > 0.01);
        assert_eq!(status.state, TransportState::Stopped);
        assert_eq!(status.tick, 0.0);
    }
    studio.act(Action::PreviewGroove { groove: None });
    studio.block();
    assert!(!studio.engine.status().previewing_groove);
    assert_eq!(studio.s.view().project, before);
    studio.act(preview());
    studio.act(Action::PlayStop);
    studio.block();
    assert!(!studio.engine.status().previewing_groove);
    studio.act(preview());
    studio.block();
    assert!(!studio.engine.status().previewing_groove);
}

#[test]
fn a_take_with_count_in_is_recorded_and_plays_back() {
    let mut st = Studio::new(Template::JustPlay);
    st.click_off();
    st.act(Action::ToggleRecord);
    st.run(1.0);
    assert_eq!(st.state(), TransportState::CountIn);
    st.run(3.0);
    st.pluck(60, 1.0);
    st.run(1.0);
    st.pluck(64, 0.5);
    assert_eq!(st.s.view().recording.as_ref().unwrap().notes.len(), 2);
    st.act(Action::ToggleRecord);
    st.block();
    assert_eq!(st.state(), TransportState::Stopped);
    assert_eq!(st.tick(), 0.0);
    assert_near(&st.notes(), &[(0, 960, 60), (1920, 480, 64)]);
    assert!(!st.s.view().can_capture);

    st.quiet();
    st.run(1.0);
    assert!(st.peak < 0.001, "silence before playback, not {}", st.peak);
    st.act(Action::PlayStop);
    st.run(1.0);
    assert!(st.peak > 0.02, "the take is heard: {}", st.peak);
}

#[test]
fn a_note_a_hair_before_the_downbeat_is_kept() {
    let mut st = Studio::new(Template::JustPlay);
    st.act(Action::ToggleRecord);
    st.run(3.95);
    st.pluck(60, 1.05);
    st.run(1.0);
    st.act(Action::ToggleRecord);
    st.block();
    assert_near(&st.notes(), &[(0, 960, 60)]);
}

#[test]
fn recording_starts_with_the_first_note() {
    let mut st = Studio::new(Template::JustPlay);
    st.act(Action::RecordOnFirstNote);
    st.run(5.0);
    assert_eq!(st.state(), TransportState::Waiting);
    st.pluck(60, 1.0);
    st.pluck(62, 1.0);
    assert_eq!(st.state(), TransportState::Recording);
    st.act(Action::ToggleRecord);
    st.block();
    assert_near(&st.notes(), &[(0, 960, 60), (960, 960, 62)]);
}

#[test]
fn punching_in_and_out_keeps_the_song_going() {
    let mut st = Studio::new(Template::JustPlay);
    st.act(Action::PlayStop);
    st.run(2.0);
    st.pluck(50, 0.5);
    st.run(1.5);
    st.act(Action::ToggleRecord);
    st.run(0.5);
    assert_eq!(st.state(), TransportState::Recording);
    st.pluck(60, 1.0);
    st.act(Action::ToggleRecord);
    st.run(0.5);
    assert_eq!(st.state(), TransportState::Playing);
    st.pluck(65, 0.5);
    assert_near(&st.notes(), &[(BAR + 480, 960, 60)]);
    st.act(Action::PlayStop);
    st.block();
    assert_eq!((st.state(), st.tick()), (TransportState::Stopped, 0.0));
}

#[test]
fn cycle_passes_are_heard_at_once_and_undone_one_by_one() {
    let mut st = Studio::new(Template::JustPlay);
    st.click_off();
    st.act(Action::SetCycle {
        cycle: Cycle {
            on: true,
            start: 0,
            end: 2 * BAR,
        },
    });
    st.act(Action::ToggleRecord);
    st.run(4.0);
    st.pluck(60, 1.0);
    st.run(7.0);
    // The second pass. Nobody plays, but the first pass sounds.
    st.block();
    st.run(0.5);
    assert_eq!(st.notes().len(), 1);
    assert!(st.engine.status().voices > 0, "the first pass is heard");
    st.run(1.5);
    st.pluck(64, 1.0);
    st.run(5.0);
    // The third pass, which is not finished when the second one is taken off.
    st.run(1.0);
    assert_near(&st.notes(), &[(0, 960, 60), (1920, 960, 64)]);
    st.act(Action::Undo);
    assert_eq!(st.state(), TransportState::Recording);
    assert_near(&st.notes(), &[(0, 960, 60)]);
    st.run(2.0);
    st.pluck(67, 1.0);
    st.act(Action::ToggleRecord);
    st.block();
    assert_eq!(st.notes().iter().map(|n| n.2).collect::<Vec<_>>(), [60, 67]);
    assert_eq!((st.state(), st.tick()), (TransportState::Stopped, 0.0));
}

#[test]
fn a_phrase_played_for_fun_can_be_captured() {
    let mut st = Studio::new(Template::JustPlay);
    st.pluck(40, 1.0);
    st.run(8.0);
    assert!(st.s.view().can_capture);
    st.pluck(60, 1.0);
    st.pluck(62, 0.5);
    st.run(0.5);
    // The last note still rings when Capture is tapped, so it lasts to the end of the bar.
    st.pluck(64, 1.0);
    st.act(Action::Capture);
    assert_near(
        &st.notes(),
        &[(0, 960, 60), (960, 480, 62), (1920, 1920, 64)],
    );
    assert!(!st.s.view().can_capture);

    st.act(Action::Undo);
    st.act(Action::PlayStop);
    st.run(4.0);
    st.pluck(70, 1.0);
    st.act(Action::Capture);
    assert_near(&st.notes(), &[(BAR, 960, 70)]);
}

#[test]
fn opening_a_song_stops_the_old_one() {
    let mut st = Studio::new(Template::SlowSoul);
    st.act(Action::PlayStop);
    st.run(3.0);
    assert!(st.peak > 0.02);
    st.act(Action::NewProject {
        template: Template::JustPlay,
    });
    st.block();
    assert_eq!((st.state(), st.tick()), (TransportState::Stopped, 0.0));
    st.act(Action::PlayStop);
    st.block();
    assert_eq!(st.state(), TransportState::Playing);
}

#[test]
fn edits_while_playing_do_not_stop_the_song() {
    let mut st = Studio::new(Template::SlowSoul);
    st.act(Action::PlayStop);
    st.run(2.0);
    let track = st.s.view().project.tracks[3].id;
    let groove = catalog().grooves[2].id.clone();
    for action in [
        Action::AddGroove {
            groove,
            start: 0,
            bars: 8,
        },
        Action::StepPreset { track, offset: 1 },
        Action::Undo,
        Action::DeleteTrack { track },
        Action::Undo,
        Action::SetTempo { bpm: 119.0 },
        Action::Undo,
    ] {
        let before = st.tick();
        st.act(action.clone());
        st.run(0.25);
        assert_eq!(st.state(), TransportState::Playing, "{action:?}");
        assert!((st.tick() - before - 240.0).abs() < 25.0, "{action:?}");
    }
}

#[test]
fn every_template_and_groove_makes_sound_that_fits_in_a_file() {
    let peak = |wav: &[u8]| {
        let sample = |b: &[u8; 3]| i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8;
        wav[44..]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|b| sample(b).unsigned_abs())
            .max()
            .unwrap_or(0)
    };
    let mut s = Session::new();
    s.dispatch(Action::NewProject {
        template: Template::SlowSoul,
    });
    let wav = s.export_wav(44_100);
    let secs = (wav.len() - 44) as f64 / 6.0 / 44_100.0;
    let song = ticks_to_secs(8.0 * BAR as f64, 86.0);
    assert!((song..song + 15.0).contains(&secs), "{secs} seconds");
    assert!(
        (400_000..8_300_000).contains(&peak(&wav)),
        "peak {}",
        peak(&wav)
    );
    for groove in catalog().grooves {
        let mut s = Session::new();
        s.dispatch(Action::NewProject {
            template: Template::Empty,
        });
        s.dispatch(Action::AddGroove {
            groove: groove.id.clone(),
            start: 0,
            bars: 1,
        });
        let loudest = peak(&s.export_wav(22_050));
        assert!(loudest > 200_000, "{} peaks at {loudest}", groove.id);
    }
}

#[test]
fn whatever_a_sound_asks_for_it_can_be_played() {
    let voices = [
        VoiceParams::Sampled(SampledParams {
            instrument: "not-in-this-version".into(),
            ..SampledParams::default()
        }),
        VoiceParams::Electric(ElectricParams {
            decay_secs: f32::INFINITY,
            bark: -3.0,
            ..ElectricParams::default()
        }),
        VoiceParams::Organ(OrganParams {
            drawbars: [255; 9],
            attack_ms: f32::NAN,
            ..OrganParams::default()
        }),
        VoiceParams::Synth(SynthParams {
            cutoff: 1e9,
            resonance: 7.0,
            attack_ms: -1.0,
            ..SynthParams::default()
        }),
    ];
    let mut st = Studio::new(Template::JustPlay);
    let track = st.s.view().armed.unwrap();
    for voice in voices {
        let mut patch = st.s.view().project.tracks[0].patch.clone();
        patch.gain_db = f32::NAN;
        patch.layers.truncate(1);
        patch.layers[0].voice = voice.clone();
        patch.layers[0].transpose = 127;
        st.act(Action::SetSound { track, patch });
        st.peak = 0.0;
        st.pluck(57, 1.0);
        assert!((0.003..=1.0).contains(&st.peak), "{voice:?}: {}", st.peak);
        st.quiet();
    }
}

fn touch(st: &mut Studio, id: u32, key: u8) {
    let (vel, string) = (100, 0);
    st.send(vec![EngineCmd::TouchOn {
        id,
        key,
        vel,
        string,
    }]);
    st.run(1.0);
    st.send(vec![EngineCmd::TouchOff { id }]);
    st.block();
}

#[test]
fn previews_are_heard_but_not_captured() {
    let mut st = Studio::new(Template::JustPlay);
    touch(&mut st, PREVIEW_TOUCH, 60);
    touch(&mut st, u32::MAX, 64);
    assert!(st.peak > 0.003, "previews sound");
    assert!(!st.s.view().can_capture);
    touch(&mut st, PREVIEW_TOUCH - 1, 67);
    st.act(Action::Capture);
    assert_eq!(st.notes().iter().map(|n| n.2).collect::<Vec<_>>(), [67]);
}

#[test]
fn an_open_tuner_silences_the_guitar() {
    let mut st = Studio::new(Template::JustPlay);
    st.act(Action::SetTuner { open: true });
    st.peak = 0.0;
    st.pluck(45, 1.0);
    st.run(1.0);
    assert!(st.peak < 0.001, "{}", st.peak);
    assert!(!st.s.view().can_capture);
    st.act(Action::SetTuner { open: false });
    st.pluck(45, 1.0);
    st.block();
    assert!(st.peak > 0.003, "{}", st.peak);
    assert!(st.s.view().can_capture);
}

#[test]
fn the_pedal_can_be_taught_to_open_the_tuner() {
    let mut st = Studio::new(Template::JustPlay);
    let press = |st: &mut Studio| {
        st.engine.midi(&[0xB0, 64, 127]);
        st.run(0.25);
        st.engine.midi(&[0xB0, 64, 0]);
        st.block();
    };
    press(&mut st);
    assert!(!st.s.view().tuner && st.s.view().mappings.is_empty());
    st.act(Action::Learn {
        command: Some(RemoteCommand::Tuner),
    });
    press(&mut st);
    assert_eq!(st.s.view().mappings.len(), 1);
    assert!(!st.s.view().tuner, "learning does not run it");
    press(&mut st);
    assert!(st.s.view().tuner);
    press(&mut st);
    assert!(!st.s.view().tuner);
}

#[test]
fn listening_to_a_note_does_not_start_a_recording() {
    let mut st = Studio::new(Template::JustPlay);
    st.click_off();
    st.act(Action::RecordOnFirstNote);
    touch(&mut st, PREVIEW_TOUCH, 60);
    assert!(st.peak > 0.003, "previews sound");
    assert_eq!(st.state(), TransportState::Waiting);
    st.pluck(64, 1.0);
    assert_eq!(st.state(), TransportState::Recording);
    // Nor does one that is heard during a take end up in it.
    touch(&mut st, PREVIEW_TOUCH + 1, 72);
    st.act(Action::ToggleRecord);
    st.block();
    assert_near(&st.notes(), &[(0, 960, 64)]);
}

#[test]
fn a_pedal_that_records_does_not_hold_notes() {
    let mut st = Studio::new(Template::JustPlay);
    let pedal = |st: &mut Studio, value| st.engine.midi(&[0xB0, 64, value]);
    // Does a note go on after its key was let go with the pedal down?
    let holds = |st: &mut Studio| {
        pedal(st, 127);
        st.pluck(57, 0.5);
        st.run(6.0);
        st.peak = 0.0;
        st.run(0.5);
        let held = st.peak > 0.001;
        pedal(st, 0);
        st.quiet();
        held
    };
    st.act(Action::AddTrack {
        preset: "slow-burn-organ".into(),
    });
    assert!(holds(&mut st));
    st.act(Action::Learn {
        command: Some(RemoteCommand::ToggleClick),
    });
    // The press that teaches it lets go as soon as it has been understood.
    st.engine.midi(&[0x90, 57, 100]);
    st.run(0.5);
    pedal(&mut st, 127);
    st.run(0.5);
    st.engine.midi(&[0x80, 57, 0]);
    st.quiet();
    st.run(0.5);
    assert!(st.peak < 0.001, "{}", st.peak);
    pedal(&mut st, 0);
    st.block();

    let click = st.s.view().project.metronome.on;
    pedal(&mut st, 127);
    st.block();
    assert_ne!(
        st.s.view().project.metronome.on,
        click,
        "it runs its command"
    );
    pedal(&mut st, 0);
    st.block();
    assert!(!holds(&mut st));
    st.act(Action::RemoveMapping {
        trigger: Trigger::Cc {
            channel: 1,
            number: 64,
        },
    });
    assert!(holds(&mut st), "and sustains again once it is forgotten");
}

/// Somebody else's note arrives an eighth of a beat after they played it.
#[test]
fn guests_are_recorded_where_they_heard_the_song() {
    const LATE: f64 = 0.125;
    for later in [false, true] {
        let mut st = Studio::new(Template::JustPlay);
        st.click_off();
        let (ana, cmds) = st.s.add_player_track("Ana", "slow-burn-organ").unwrap();
        st.send(cmds);
        let cycle = Cycle {
            on: true,
            start: 0,
            end: 2 * BAR,
        };
        st.act(Action::SetCycle { cycle });
        let guest = |st: &mut Studio, tick: Tick, ev| {
            st.send(vec![EngineCmd::Guest {
                player: 2,
                track: ana,
                tick: tick as f64,
                later,
                hearing: Default::default(),
                ev,
            }]);
        };
        let on = |note, key| PerfEvent::On {
            note,
            key,
            vel: 100,
            string: 0,
        };
        let off = |note| PerfEvent::Off { note };
        let theirs = |st: &Studio| -> Vec<(Tick, Tick, u8)> {
            let tracks = &st.s.view().project.tracks;
            let track = tracks.iter().find(|t| t.id == ana).unwrap();
            let regions = track.regions.iter();
            regions
                .flat_map(|r| r.notes.iter().map(|n| (r.start + n.start, n.len, n.key)))
                .collect()
        };
        st.act(Action::ToggleRecord);
        st.run(4.0 + 1.0 + LATE);
        guest(&mut st, 960, on(1, 62));
        st.pluck(50, 1.0);
        guest(&mut st, 1920, off(1));
        // The last one of the pass is let go of just before the jump, and heard of after it.
        st.run(5.5);
        guest(&mut st, 2 * BAR - 480, on(2, 64));
        st.run(0.25);
        assert_eq!(theirs(&st), []);
        st.run(0.25);
        assert_eq!(theirs(&st), [(960, 960, 62), (2 * BAR - 480, 480, 64)]);
        guest(&mut st, 2 * BAR - 100, off(2));
        st.block();
        let first_pass = [(960, 960, 62), (2 * BAR - 480, 380, 64)];
        assert_eq!(theirs(&st), first_pass);
        // In the second pass one voice of theirs sounds, whoever is playing it.
        let mut most = 0;
        for _ in 0..64 {
            st.run(0.1);
            most = most.max(st.engine.status().voices);
        }
        assert!((1..=4).contains(&most), "{most} voices, later: {later}");
        st.act(Action::ToggleRecord);
        // One more was on its way.
        guest(&mut st, 5000, on(3, 65));
        guest(&mut st, 5200, off(3));
        st.block();
        assert_eq!(theirs(&st).len(), 3, "later: {later}");
        assert!(theirs(&st).contains(&(5000, 200, 65)));
        assert_near(&st.notes(), &[(960 + 120, 960, 50)]);
        st.act(Action::Undo);
        assert_eq!(theirs(&st), first_pass);
        st.act(Action::Undo);
        assert!(theirs(&st).is_empty() && st.notes().is_empty());
        // It ends quietly, too.
        st.quiet();
        st.run(1.0);
        assert!(st.peak < 0.001 && st.engine.status().voices == 0);
    }
}

#[test]
fn the_sustain_pedal_lengthens_what_is_recorded_and_captured() {
    const PEDAL_DOWN: [u8; 3] = [0xB0, 64, 127];
    const PEDAL_UP: [u8; 3] = [0xB0, 64, 0];
    let play = |st: &mut Studio| {
        st.engine.midi(&PEDAL_DOWN);
        st.pluck(60, 0.5);
        st.pluck(64, 0.5);
        st.run(2.0);
        st.engine.midi(&PEDAL_UP);
        st.pluck(67, 0.5);
        // Down again, and still down when recording stops.
        st.engine.midi(&PEDAL_DOWN);
        st.pluck(69, 0.5);
        st.run(1.0);
    };
    let heard = [
        (0, 2880, 60),
        (480, 2400, 64),
        (2880, 480, 67),
        (3360, 1440, 69),
    ];

    let mut st = Studio::new(Template::JustPlay);
    st.click_off();
    st.act(Action::RecordOnFirstNote);
    play(&mut st);
    st.act(Action::ToggleRecord);
    st.block();
    assert_near(&st.notes(), &heard);

    let mut st = Studio::new(Template::JustPlay);
    play(&mut st);
    st.engine.midi(&PEDAL_UP);
    st.block();
    st.act(Action::Capture);
    let notes = st.notes();
    let lengths: Vec<(Tick, Tick, u8)> =
        notes.iter().map(|n| (n.0 - notes[0].0, n.1, n.2)).collect();
    assert_near(&lengths, &heard);
}
