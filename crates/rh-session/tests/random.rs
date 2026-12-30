//! Thousands of random actions and engine events. After each one the project is sound, the engine
//! has been told exactly what it needs, and undo leads back to where we came from.

mod common;

use common::*;
use rh_model::*;
use rh_session::{catalog, heard, Session};

struct Chaos {
    rng: Rng,
    presets: Vec<String>,
    sounds: Vec<Patch>,
    grooves: Vec<String>,
}

impl Chaos {
    fn new(seed: u64) -> Self {
        let catalog = catalog();
        Self {
            rng: Rng(seed),
            presets: catalog.patches.iter().map(|p| p.id.clone()).collect(),
            sounds: catalog.patches,
            grooves: catalog.grooves.iter().map(|g| g.id.clone()).collect(),
        }
    }

    fn tick(&mut self) -> Tick {
        match self.rng.below(12) {
            0 => self
                .rng
                .pick(&[-1, 0, i64::MIN, i64::MAX, i64::MAX / 2])
                .unwrap(),
            1..=5 => self.rng.range(0, 24) * BAR,
            _ => self.rng.range(0, 24 * BAR),
        }
    }

    fn number(&mut self) -> f32 {
        if self.rng.chance(12) {
            self.rng
                .pick(&[f32::NAN, f32::INFINITY, -1.0, 1e30, -0.0])
                .unwrap()
        } else {
            self.rng.unit()
        }
    }

    fn name(&mut self) -> String {
        let names = ["", "  ", "Verse", "a\nb", "\u{1F3B8} solo", "x"];
        self.rng
            .pick(&names)
            .unwrap()
            .repeat(self.rng.below(40) as usize)
    }

    fn track(&mut self, p: &Project) -> TrackId {
        if self.rng.chance(20) {
            return self.rng.below(5000) as u32;
        }
        self.rng.pick(&p.tracks).map_or(0, |t| t.id)
    }

    fn region(&mut self, p: &Project) -> Region {
        let regions: Vec<_> = p.tracks.iter().flat_map(|t| t.regions.clone()).collect();
        self.rng.pick(&regions).unwrap_or(Region {
            id: self.rng.below(5000) as u32,
            start: 0,
            len: BAR,
            content_len: BAR,
            name: String::new(),
            muted: false,
            quantize: Quantize::default(),
            transpose: 0,
            notes: vec![],
        })
    }

    /// A sound from the catalog, from the player or from a track, more or less ruined.
    fn sound(&mut self, view: &SessionView) -> Patch {
        let mut all = self.sounds.clone();
        all.extend(view.my_sounds.iter().cloned());
        all.extend(view.project.tracks.iter().map(|t| t.patch.clone()));
        let mut sound = self.rng.pick(&all).unwrap();
        for _ in 0..self.rng.below(6) {
            let value = self.number();
            match self.rng.below(9) {
                0 => sound.macros[self.rng.below(6) as usize] = value,
                1 => sound.gain_db = value * 40.0 - 20.0,
                2 => sound.shape.room = value,
                3 => sound.shape.mid_hz = value * 9000.0,
                4 => sound.play.glide_ms = value * 100.0,
                5 => sound.name = self.name(),
                6 => {
                    sound.id = self
                        .rng
                        .pick(&["", "my-pad", "../x", "pad"])
                        .unwrap()
                        .into()
                }
                7 if self.rng.chance(4) => sound.layers.clear(),
                _ => {
                    let instrument = self.rng.pick(&["grand", "no such thing", ""]).unwrap();
                    sound.layers.push(Layer {
                        voice: VoiceParams::Sampled(SampledParams {
                            instrument: instrument.into(),
                            softness: value,
                            ..SampledParams::default()
                        }),
                        level: value,
                        transpose: self.rng.range(-128, 128) as i8,
                        pan: value,
                    });
                }
            }
        }
        sound
    }

    fn own_id(&mut self, view: &SessionView) -> String {
        let ids: Vec<_> = view.my_sounds.iter().map(|s| s.id.clone()).collect();
        self.rng.pick(&ids).unwrap_or("velvet-room".into())
    }

    /// Something done to the player's own sounds, which is not an edit of the song.
    fn keep(&mut self, view: &SessionView) -> Action {
        match self.rng.below(8) {
            0..=2 => Action::SaveSound {
                patch: self.sound(view),
            },
            3 | 4 => Action::RenameSound {
                id: self.own_id(view),
                name: self.name(),
            },
            5 => Action::DeleteSound {
                id: self.own_id(view),
            },
            6 => {
                let sounds = [self.sound(view), self.sound(view)];
                Action::ImportSounds {
                    json: serde_json::to_string(&sounds).unwrap(),
                }
            }
            _ => Action::ImportSounds { json: self.name() },
        }
    }

    fn edit(&mut self, view: &SessionView) -> Action {
        let p = &view.project;
        let (track, region) = (self.track(p), self.region(p));
        let (region_id, inside) = (
            region.id,
            region.start + self.rng.range(-200, region.len + 200),
        );
        match self.rng.below(58) {
            42..=57 => self.arrange(view),
            0 => Action::RenameProject { name: self.name() },
            1 => Action::SetTempo {
                bpm: self.number() * 400.0,
            },
            2 => Action::SetTimeSig {
                sig: TimeSig {
                    num: self.rng.below(20) as u8,
                    den: self.rng.below(20) as u8,
                },
            },
            3 => Action::SetCycle {
                cycle: Cycle {
                    on: self.rng.chance(2),
                    start: self.tick(),
                    end: self.tick(),
                },
            },
            4 => Action::SetMetronome {
                metronome: Metronome {
                    on: self.rng.chance(2),
                    on_while_recording: self.rng.chance(2),
                    count_in_bars: self.rng.below(5) as u8,
                    volume: self.number(),
                },
            },
            5 => Action::SetMaster {
                volume: self.number(),
            },
            6 | 7 => Action::AddTrack {
                preset: self.rng.pick(&self.presets).unwrap(),
            },
            8 => Action::AddTrack {
                preset: "no-such-sound".into(),
            },
            9 => Action::DuplicateTrack { track },
            10 => Action::DeleteTrack { track },
            11 => Action::RenameTrack {
                track,
                name: self.name(),
            },
            12 => Action::MoveTrack {
                track,
                to_index: self.rng.below(20) as u32,
            },
            13 => Action::SetPreset {
                track,
                preset: self.rng.pick(&self.presets).unwrap(),
            },
            14 => Action::StepPreset {
                track,
                offset: self.rng.range(-3, 4) as i32,
            },
            15 => Action::SetMacro {
                track,
                index: self.rng.below(8) as u8,
                value: self.number(),
            },
            16 => Action::SetMix {
                track,
                mix: Mix {
                    volume: self.number(),
                    pan: self.number() * 2.0 - 1.0,
                    mute: self.rng.chance(4),
                    solo: self.rng.chance(4),
                },
            },
            17 => Action::AddRegion {
                track,
                start: self.tick(),
                len: self.tick(),
            },
            18 | 19 => Action::MoveRegion {
                region: region_id,
                to_track: track,
                start: self.tick(),
            },
            20 | 21 => {
                let len = region.content_len.saturating_mul(self.rng.range(0, 5))
                    + self.rng.range(-500, 500);
                Action::ResizeRegion {
                    region: region_id,
                    len,
                }
            }
            22 => Action::TrimRegionStart {
                region: region_id,
                start: inside,
            },
            23 => Action::SplitRegion {
                region: region_id,
                at: inside,
            },
            24 => Action::DuplicateRegion { region: region_id },
            25 if self.rng.chance(3) => Action::DeleteRegion { region: region_id },
            25 => Action::MuteRegion {
                region: region_id,
                muted: self.rng.chance(2),
            },
            26 => Action::QuantizeRegion {
                region: region_id,
                quantize: Quantize {
                    grid: self.rng.pick(&[0, 240, 320, 480, 7, -4, i64::MAX]).unwrap(),
                    strength: self.number(),
                    swing: self.number(),
                },
            },
            27 => {
                let semitones = self.rng.range(-128, 128) as i8;
                Action::TransposeRegion {
                    region: region_id,
                    semitones,
                }
            }
            28 => Action::AddGroove {
                groove: self.rng.pick(&self.grooves).unwrap(),
                start: self.tick(),
                bars: self.rng.below(9) as u16,
            },
            29 | 30 => {
                let start = self.rng.range(-10, region.len + 10);
                let note = NewNote {
                    start,
                    len: self.rng.range(-10, 2000),
                    key: self.rng.below(256) as u8,
                    vel: self.rng.below(256) as u8,
                    string: self.rng.below(9) as u8,
                };
                Action::AddNote {
                    region: region_id,
                    note,
                }
            }
            32 | 33 => Action::SetSound {
                track,
                patch: self.sound(view),
            },
            34 => Action::SetPreset {
                track,
                preset: self.own_id(view),
            },
            37 => Action::FixTiming {
                track,
                region: self.rng.chance(2).then(|| self.rng.below(60) as RegionId),
                strength: self.number(),
            },
            36 => Action::TidyTrack {
                track,
                from: self.tick(),
                to: self.tick(),
                tidy: Tidy {
                    quantize: Quantize {
                        grid: self.rng.pick(&[0, 240, 320, 960, 7, i64::MAX]).unwrap(),
                        strength: self.number(),
                        swing: self.number(),
                    },
                    roll: self.rng.range(-50, 300),
                    behind: self.rng.pick(&[0, 40, -40, i64::MIN, i64::MAX]).unwrap(),
                    drop_touches: self.rng.chance(3),
                },
                copy: self.rng.chance(5),
            },
            38 | 39 => {
                let ids = region.notes.iter().map(|n| n.id).chain([99_999_999]);
                let ids: Vec<NoteId> = ids.collect();
                let edits = (0..self.rng.below(6)).map(|_| NoteEdit {
                    id: self.rng.pick(&ids).unwrap(),
                    start: self.rng.chance(2).then(|| {
                        let outside = self.rng.chance(9);
                        let inside = region.start + self.rng.range(0, region.len);
                        if outside {
                            self.tick()
                        } else {
                            inside
                        }
                    }),
                    len: self.rng.chance(3).then(|| self.tick()),
                    key: self.rng.chance(3).then(|| self.rng.below(256) as u8),
                    vel: self.rng.chance(3).then(|| self.rng.below(256) as u8),
                    delete: self.rng.chance(8),
                });
                Action::EditNotes {
                    track,
                    edits: edits.collect(),
                }
            }
            40 => Action::AddPart {
                name: self.name(),
                patch: Box::new(self.sound(view)),
                notes: (0..self.rng.below(12))
                    .map(|_| NewNote {
                        start: self.tick(),
                        len: self.tick(),
                        key: self.rng.below(256) as u8,
                        vel: self.rng.below(256) as u8,
                        string: self.rng.below(9) as u8,
                    })
                    .collect(),
                mute: self.rng.chance(2).then_some(track),
            },
            41 => Action::SetTrack {
                track,
                name: self.name(),
                mix: Mix {
                    volume: self.number(),
                    pan: self.number(),
                    mute: self.rng.chance(2),
                    solo: self.rng.chance(4),
                },
            },
            31 => {
                let mut notes = region.notes.clone();
                notes.truncate(1 + self.rng.below(5) as usize);
                for n in &mut notes {
                    n.start += self.rng.range(-3000, 3000);
                    n.len += self.rng.range(-3000, 3000);
                    n.key = n.key.wrapping_add(self.rng.below(12) as u8);
                    n.bends = vec![
                        Point {
                            at: 90,
                            value: self.number() * 5.0,
                        },
                        Point { at: 0, value: 0.0 },
                        Point { at: 90, value: 1.0 },
                    ];
                    if self.rng.chance(9) {
                        n.id = 99_999_999;
                    }
                }
                Action::UpdateNotes {
                    region: region_id,
                    notes,
                }
            }
            _ => {
                let notes = region.notes.iter().step_by(3).map(|n| n.id).collect();
                Action::DeleteNotes {
                    region: region_id,
                    notes,
                }
            }
        }
    }

    /// Several regions, some of them twice and some long gone, or a section.
    fn chosen(&mut self, view: &SessionView) -> Chosen {
        if self.rng.chance(2) {
            return Chosen::Section {
                id: self.section(view),
            };
        }
        Chosen::Regions {
            ids: self.regions(&view.project),
        }
    }

    fn regions(&mut self, p: &Project) -> Vec<RegionId> {
        if self.rng.chance(4) {
            // Two that follow each other: a pickup and what it leads into, if there is one.
            let all = self.rng.pick(&p.tracks).map_or(vec![], |t| t.regions);
            let is_small = |i: &usize| all[*i].len <= 130;
            let small: Vec<usize> = (0..all.len()).filter(is_small).collect();
            let any = self.rng.below(all.len() as u64) as usize;
            let first = self.rng.pick(&small).unwrap_or(any);
            return all.iter().skip(first).take(2).map(|r| r.id).collect();
        }
        (0..self.rng.below(6))
            .map(|_| match self.rng.chance(9) {
                true => self.rng.below(5000) as RegionId,
                false => self.region(p).id,
            })
            .collect()
    }

    fn section(&mut self, view: &SessionView) -> SectionId {
        let ids: Vec<_> = view.sections.iter().map(|s| s.id).collect();
        let stale = self.rng.below(5000) as SectionId;
        self.rng.pick(&ids).unwrap_or(stale)
    }

    /// Everything that works on several regions or on sections.
    fn arrange(&mut self, view: &SessionView) -> Action {
        let regions = view.project.tracks.iter().flat_map(|t| &t.regions);
        // Copies of copies would soon keep the test busy with nothing else.
        let large = regions.map(|r| r.notes.len() + 1).sum::<usize>() > 1500;
        match self.rng.below(19) {
            0 | 1 => Action::Copy {
                what: self.chosen(view),
            },
            2 => Action::Cut {
                what: self.chosen(view),
            },
            3 | 4 if !large => Action::Paste {
                at: match self.rng.chance(4) {
                    true => 0,
                    false => self.tick(),
                },
            },
            5 | 6 if !large => Action::Duplicate {
                what: self.chosen(view),
            },
            3..=7 => Action::Delete {
                what: self.chosen(view),
            },
            8 => Action::MuteRegions {
                regions: self.regions(&view.project),
                muted: self.rng.chance(2),
            },
            9..=11 => {
                let regions = self.regions(&view.project);
                let someone = self.region(&view.project).id;
                Action::MoveRegions {
                    lead: self.rng.pick(&regions).unwrap_or(someone),
                    regions,
                    to_track: self.track(&view.project),
                    start: self.tick(),
                }
            }
            12 | 13 => Action::AddSection {
                at: self.tick(),
                name: self.name(),
            },
            14 if self.rng.chance(2) => Action::RenameSection {
                section: self.section(view),
                name: self.name(),
            },
            14 => Action::RemoveSection {
                section: self.section(view),
            },
            15 => Action::MoveSection {
                section: self.section(view),
                start: self.tick(),
            },
            // A pickup: a small block that begins, and often ends, a little before a bar line.
            16 => Action::AddRegion {
                track: self.track(&view.project),
                start: self.before_a_line(&view.project),
                len: self.rng.pick(&[60, 60, 100, 200]).unwrap(),
            },
            _ => {
                let start = self.before_a_line(&view.project);
                let mut regions = view.project.tracks.iter().flat_map(|t| &t.regions);
                let there = |r: &&Region| (r.start..r.start + r.len).contains(&start);
                Action::SplitRegion {
                    region: regions.find(there).map_or(0, |r| r.id),
                    at: start,
                }
            }
        }
    }

    fn before_a_line(&mut self, p: &Project) -> Tick {
        self.rng.range(1, 24) * p.time_sig.bar_ticks() - self.rng.range(0, 130)
    }

    /// Something a guest played, or claims to have played.
    fn guest(&mut self, p: &Project) -> EngineEvent {
        let note = self.rng.below(5) as NoteId;
        let ev = match self.rng.below(8) {
            0..=2 => PerfEvent::On {
                note,
                key: self.rng.range(40, 90) as u8,
                vel: 1 + self.rng.below(127) as u8,
                string: self.rng.below(7) as u8,
            },
            3 | 4 => PerfEvent::Off { note },
            5 | 6 => PerfEvent::Bend {
                note,
                semis: self.number() * 60.0,
            },
            _ => PerfEvent::Expr {
                note,
                value: self.number(),
            },
        };
        let tick = match self.rng.below(30) {
            0 => f64::NAN,
            1 => f64::INFINITY,
            2 => 1e18,
            3 => -5.0,
            _ => self.rng.range(0, 8 * BAR) as f64 + 0.4,
        };
        EngineEvent::Guest {
            player: 1 + self.rng.below(4) as u8,
            track: self.track(p),
            tick,
            recording: !self.rng.chance(4),
            ev,
        }
    }

    fn other(&mut self, p: &Project) -> Action {
        match self.rng.below(16) {
            0 => Action::PlayStop,
            1 => Action::ToggleRecord,
            2 => Action::RecordOnFirstNote,
            3 => Action::Rewind,
            4 => Action::Seek { tick: self.tick() },
            5 => Action::Capture,
            6 => Action::Panic,
            7 => Action::ArmTrack {
                track: self.track(p),
            },
            8 => Action::ArmNeighbour {
                offset: self.rng.range(-20, 20) as i32,
            },
            9 => Action::RunRemote {
                command: RemoteCommand::ToggleCycle,
            },
            10 => Action::RunRemote {
                command: RemoteCommand::Tuner,
            },
            11 => Action::SetTuner {
                open: self.rng.chance(3),
            },
            12 | 13 => {
                use RemoteCommand::*;
                let stomps = [Stomp1, Stomp2, Stomp3, Stomp4, Stomp5, Stomp6];
                let command = self.rng.pick(&stomps).unwrap();
                Action::RunRemote { command }
            }
            _ => Action::EndGesture,
        }
    }
}

/// `CHAOS=100 cargo test -p rh-session --test random` tries so many seeds instead of six.
fn seeds(from: u64) -> std::ops::Range<u64> {
    let count = std::env::var("CHAOS").ok().and_then(|n| n.parse().ok());
    from..from + count.unwrap_or(6)
}

#[test]
fn undo_and_redo_return_exactly_the_same_projects() {
    for seed in seeds(0) {
        let mut chaos = Chaos::new(seed);
        let mut s = Session::new();
        let mut books = Books::new(&s);
        // The projects before each undo step, as told by the outside world.
        let mut past: Vec<Project> = vec![];
        // Where the last undo step leads.
        let mut origin = s.view().project.clone();
        let mut merged = 0;
        for step in 0..1500 {
            let before = s.view().clone();
            let keeping = chaos.rng.chance(8);
            let action = if keeping {
                chaos.keep(&before)
            } else {
                chaos.edit(&before)
            };
            let cmds = match chaos.rng.below(6) {
                0 => s.dispatch_as("Ana", action.clone()),
                1 => s.dispatch_as("Ben", action.clone()),
                _ => s.dispatch(action.clone()),
            };
            books.apply(&cmds);
            let after = s.view().clone();
            check_project(&after.project);
            check_view(&after);
            if keeping {
                check_my_sounds(&after.my_sounds);
                assert_eq!(cmds, [], "{action:?} is silent");
                assert_eq!(after.undo_label, before.undo_label);
            } else {
                assert_eq!(after.my_sounds, before.my_sounds);
            }
            let changed = after.project != before.project;
            assert_eq!(changed, after.revision > before.revision, "{action:?}");
            assert!(!cmds.iter().any(|c| matches!(c, EngineCmd::Load { .. })));
            if step % 10 == 0 {
                books.check(&s);
                books
                    .state
                    .tracks
                    .iter()
                    .for_each(|t| check_events(&t.events));
            }
            if step % 25 == 0 {
                check_heard(&s);
            }
            if changed {
                past.push(before.project);
                if keeping && !after.can_undo {
                    origin = after.project;
                } else {
                    // A drag back to where everything began leaves nothing to undo.
                    assert!(after.can_undo || after.project == origin, "{action:?}");
                    assert_eq!(after.can_undo, !after.undo_label.is_empty());
                }
                assert!(!after.can_redo);
            }
            if chaos.rng.chance(4) {
                s.dispatch(Action::EndGesture);
            }
            if chaos.rng.chance(12) {
                merged += walk(&mut s, &mut books, &mut past, chaos.rng.below(9));
            }
        }
        assert!(
            merged < 1500,
            "most steps should stand alone, {merged} did not"
        );
    }
}

/// What a language model is told about the notes is what the engine plays, unless a song is so full that it
/// cannot play everything.
fn check_heard(s: &Session) {
    for track in &s.view().project.tracks {
        let engine = played(s, track.id);
        if engine.len() < 20_000 {
            let notes = heard(track, s.view().project.tempo, 0, i64::MAX);
            let mut told: Vec<_> = notes.iter().map(|n| (n.start, n.end, n.key)).collect();
            told.sort_unstable();
            assert_eq!(told, engine);
        }
    }
}

/// Undo some steps and redo them all, checking every stop on the way. Returns how many recorded
/// changes had been merged into their neighbours.
fn walk(s: &mut Session, books: &mut Books, past: &mut Vec<Project>, steps: u64) -> usize {
    let mut merged = 0;
    let mut trail = vec![s.view().project.clone()];
    for _ in 0..steps {
        if !s.view().can_undo {
            break;
        }
        books.apply(&s.dispatch(Action::Undo));
        let now = s.view().project.clone();
        // A merged gesture skips the projects in its middle, but never lands on a new one.
        while past.pop().expect("undo led somewhere we have never been") != now {
            merged += 1;
        }
        check_project(&now);
        trail.push(now);
    }
    books.check(s);
    trail.pop();
    while let Some(project) = trail.pop() {
        past.push(s.view().project.clone());
        books.apply(&s.dispatch(Action::Redo));
        assert_eq!(s.view().project, project);
    }
    assert!(!s.view().can_redo);
    books.check(s);
    merged
}

#[test]
fn anything_can_happen_at_any_time() {
    for seed in seeds(1000) {
        let mut chaos = Chaos::new(seed);
        let mut s = Session::new();
        let mut books = Books::new(&s);
        let mut time = 0.0;
        let mut live: Vec<NoteId> = vec![];
        for step in 0..4000 {
            time += chaos.rng.unit() as f64 * 0.4;
            let project = s.view().project.clone();
            let recording = s.view().recording.is_some();
            let tick = chaos.rng.range(0, 8 * BAR);
            let cmds = match chaos.rng.below(28) {
                20..=26 => s.on_event(chaos.guest(&project)),
                27 => match s.add_player_track("Ana", "velvet-room") {
                    Ok((_, cmds)) => cmds,
                    Err(_) => vec![],
                },
                0..=4 => {
                    let view = s.view().clone();
                    s.dispatch(if chaos.rng.chance(6) {
                        chaos.keep(&view)
                    } else {
                        chaos.edit(&view)
                    })
                }
                5..=6 => s.dispatch(chaos.other(&project)),
                7 => s.dispatch(Action::Undo),
                8 if chaos.rng.chance(2) => s.dispatch(Action::Redo),
                9 => s.on_event(EngineEvent::RecordStarted { tick }),
                10 => s.on_event(EngineEvent::RecordStopped { tick }),
                11 => s.on_event(EngineEvent::CycleWrapped),
                14 if chaos.rng.chance(4) => {
                    let ids = s.instruments_needed();
                    ids.iter().flat_map(|id| s.refresh_instrument(id)).collect()
                }
                12 => {
                    use TransportState::*;
                    let state = chaos
                        .rng
                        .pick(&[Stopped, CountIn, Playing, Recording, Waiting]);
                    s.on_status(&EngineStatus {
                        state: state.unwrap(),
                        tick: tick as f64,
                        ..Default::default()
                    });
                    vec![]
                }
                13 if chaos.rng.chance(60) => s.dispatch(Action::NewProject {
                    template: Template::SlowSoul,
                }),
                _ => {
                    let ev = match (chaos.rng.below(5), chaos.rng.pick(&live)) {
                        (0, Some(note)) => PerfEvent::Off { note },
                        (1, Some(note)) => PerfEvent::Bend {
                            note,
                            semis: chaos.number() * 60.0,
                        },
                        (2, Some(note)) => PerfEvent::Expr {
                            note,
                            value: chaos.number(),
                        },
                        _ => {
                            let note = 0x4000_0000 + step;
                            live.push(note);
                            let key = chaos.rng.range(40, 90) as u8;
                            PerfEvent::On {
                                note,
                                key,
                                vel: 1 + chaos.rng.below(127) as u8,
                                string: 6,
                            }
                        }
                    };
                    s.on_event(EngineEvent::Performed {
                        time,
                        tick: tick as f64,
                        recording,
                        ev,
                    })
                }
            };
            books.apply(&cmds);
            check_project(&s.view().project);
            check_view(s.view());
            assert_eq!(
                s.view().armed.is_some(),
                !s.view().project.tracks.is_empty()
            );
            if step % 20 == 0 {
                books.check(&s);
                books
                    .state
                    .tracks
                    .iter()
                    .for_each(|t| check_events(&t.events));
                let json = s.to_json();
                let mut other = Session::new();
                other.dispatch(Action::LoadProject { json });
                assert_same(&other.view().project, &s.view().project);
                check_my_sounds(&s.view().my_sounds);
                other.load_settings(&s.settings_json());
                assert_eq!(other.view().my_sounds, s.view().my_sounds);
            }
        }
        all_the_way_back(&mut s, &mut books);
    }
}

/// Undo everything there is and do it again, sound at every step. Late notes have been slipped into
/// versions of the song that were over already.
fn all_the_way_back(s: &mut Session, books: &mut Books) {
    books.apply(&s.on_event(EngineEvent::RecordStopped { tick: 8 * BAR }));
    // While it counts in or waits for a note, the steps that move the song would not be undone.
    for _ in 0..6 {
        s.on_status(&EngineStatus::default());
    }
    while s.view().can_redo {
        books.apply(&s.dispatch(Action::Redo));
    }
    let end = s.view().project.clone();
    let mut steps = 0;
    while s.view().can_undo {
        books.apply(&s.dispatch(Action::Undo));
        check_project(&s.view().project);
        books.check(s);
        steps += 1;
    }
    for _ in 0..steps {
        books.apply(&s.dispatch(Action::Redo));
    }
    assert!(!s.view().can_redo);
    assert_same(&s.view().project, &end);
    books.check(s);
}

/// Four people record into a cycle over and over, everything a little late, and each pass can be
/// taken off as a whole.
#[test]
fn passes_of_a_band_come_and_go_as_a_whole() {
    for seed in seeds(2000) {
        let mut rng = Rng(seed);
        let mut s = Session::new();
        let mut books = Books::new(&s);
        let mut send = |s: &mut Session, cmds: Vec<EngineCmd>| {
            books.apply(&cmds);
            books.check(s);
        };
        let mut tracks = vec![s.view().armed.unwrap()];
        for name in ["Ana", "Ben", "Cleo"] {
            let (id, cmds) = s.add_player_track(name, "velvet-room").unwrap();
            tracks.push(id);
            send(&mut s, cmds);
        }
        let cycle = Cycle {
            on: true,
            start: 0,
            end: 2 * BAR,
        };
        let cmds = s.dispatch(Action::SetCycle { cycle });
        send(&mut s, cmds);
        let steps_before = s.view().project.clone();
        s.dispatch(Action::ToggleRecord);
        s.on_event(EngineEvent::RecordStarted { tick: 0 });
        let count = |s: &Session| -> usize {
            let regions = s.view().project.tracks.iter().flat_map(|t| &t.regions);
            regions.map(|r| r.notes.len()).sum()
        };
        // Notes of guests still on their way: when they arrive, who, where, what.
        let mut coming: Vec<(Tick, u8, Tick, PerfEvent)> = vec![];
        let mut played = vec![];
        let (mut now, mut id) = (0, 0);
        for pass in 0..6 {
            let mut heard_now = 0;
            while now < (pass + 1) * 2 * BAR {
                now += rng.range(20, 200);
                let status = EngineStatus {
                    state: TransportState::Recording,
                    tick: (now % (2 * BAR)) as f64,
                    ..Default::default()
                };
                if now < (pass + 1) * 2 * BAR {
                    s.on_status(&status);
                }
                let in_pass = now < (pass + 1) * 2 * BAR;
                if in_pass && rng.chance(3) && now % (2 * BAR) < 2 * BAR - 400 {
                    // Heard here, for so long, and told so much later.
                    id += 1;
                    heard_now += 1;
                    let (len, late) = (rng.range(10, 300), rng.range(10, 500));
                    let (note, key) = (id, rng.range(40, 80) as u8);
                    let on = PerfEvent::On {
                        note,
                        key,
                        vel: 90,
                        string: 0,
                    };
                    let player = 1 + rng.below(3) as u8;
                    let heard = now % (2 * BAR);
                    coming.push((now + late, player, heard, on));
                    let off = PerfEvent::Off { note };
                    let later = now + len + late + rng.range(0, 100);
                    coming.push((later, player, heard + len, off));
                }
                coming.sort_by_key(|c| c.0);
                if now < (pass + 1) * 2 * BAR {
                    let due = coming.partition_point(|c| c.0 <= now);
                    for (_, player, tick, ev) in coming.drain(..due) {
                        let cmds = s.on_event(EngineEvent::Guest {
                            player,
                            track: tracks[player as usize],
                            tick: tick as f64,
                            recording: true,
                            ev,
                        });
                        send(&mut s, cmds);
                    }
                }
            }
            let cmds = s.on_event(EngineEvent::CycleWrapped);
            send(&mut s, cmds);
            played.push(heard_now);
        }
        for (_, player, tick, ev) in coming.drain(..) {
            let cmds = s.on_event(EngineEvent::Guest {
                player,
                track: tracks[player as usize],
                tick: tick as f64,
                recording: true,
                ev,
            });
            send(&mut s, cmds);
        }
        let cmds = s.on_event(EngineEvent::RecordStopped { tick: 10 });
        send(&mut s, cmds);
        check_project(&s.view().project);
        assert_eq!(count(&s), played.iter().sum::<usize>(), "seed {seed}");
        while let Some(last) = played.pop() {
            if last > 0 {
                let cmds = s.dispatch(Action::Undo);
                send(&mut s, cmds);
            }
            assert_eq!(count(&s), played.iter().sum::<usize>(), "seed {seed}");
        }
        assert_eq!(s.view().project, steps_before);
    }
}
