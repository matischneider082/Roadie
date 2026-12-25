//! Everything at once for as long as you like, and without a sound: sixteen tracks with full
//! pedalboards, seven guests who strum and bend, a guitar, a knob being turned all the time, and
//! somebody who keeps changing tempo and cycle, stopping, recording and jumping.
//!
//! `cargo run --release -p rh-engine --example stress -- [minutes] [seed] [folder with packs]`
//!
//! It stops at the first thing that must never happen: a panic, a sample that is not a number or too
//! loud, a trip to the heap on the audio thread, or a note that goes on after everybody has let go.

use rh_dsp::samples;
use rh_engine::{prepare, Engine, EngineMsg, Garbage};
use rh_model::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    time::Instant,
};

const RATE: f32 = 48_000.0;
/// 10 ms, as most sound cards ask for.
const BLOCK: usize = 480;
const BLOCKS_PER_SEC: usize = 100;
const GUESTS: usize = 7;
const STRINGS: u32 = 6;
/// Between two silences everything goes on without a pause.
const ACT_SECS: usize = 60;
/// Long enough for the slowest echo and hall to die away.
const REST_SECS: usize = 25;

// ---------------------------------------------------------------- the heap

thread_local! {
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    static TOUCHED: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

fn note_trip() {
    if WATCHING.try_with(Cell::get).unwrap_or(false) {
        let _ = TOUCHED.try_with(|t| t.set(t.get() + 1));
    }
}

// SAFETY: defers to the system allocator; the bookkeeping uses only const-initialised cells.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note_trip();
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note_trip();
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note_trip();
        System.realloc(ptr, layout, size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

// ---------------------------------------------------------------- chance

struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        ((z ^ (z >> 27)) >> 7) as usize % n.max(1)
    }
    fn unit(&mut self) -> f32 {
        self.below(10_001) as f32 / 10_000.0
    }
    /// True this many times a second, asked once per block.
    fn rate(&mut self, per_sec: f32) -> bool {
        self.unit() < per_sec / BLOCKS_PER_SEC as f32
    }
}

// ---------------------------------------------------------------- the song

/// The sound with every part of the pedalboard switched on and turned up.
fn full_board(patch: &Patch, n: usize) -> Patch {
    let mut patch = patch.clone();
    patch.dirt = Dirt {
        kind: [DirtKind::Distortion, DirtKind::Fuzz, DirtKind::Overdrive][n % 3],
        amount: 0.6,
        tone: 0.5,
    };
    patch.shape = Shape {
        amp: [AmpKind::Modern, AmpKind::Stack, AmpKind::Chime][n % 3],
        low: 0.3,
        mid: -0.2,
        high: 0.2,
        squash: 0.5,
        room: 0.6,
        width: 0.8,
        ..Shape::default()
    };
    patch.motion = [
        MotionKind::Rotary,
        MotionKind::Flanger,
        MotionKind::Phaser,
        MotionKind::Wah,
    ][n % 4];
    patch.bypass = Bypass::default();
    patch.macros = [0.6, 0.7, 0.7, 0.6, 0.6, 0.7];
    patch
}

fn event(tick: Tick, ev: PerfEvent) -> SeqEvent {
    SeqEvent { tick, ev }
}

/// Eight bars of chords, every note of them bent all along.
fn events(track: usize) -> Vec<SeqEvent> {
    let mut events = vec![];
    for beat in 0..32 {
        for (i, key) in [40, 47, 52, 56].into_iter().enumerate() {
            let note = (beat * 4 + i) as NoteId + 1;
            let start = beat as Tick * PPQ + (track as Tick * 60) % PPQ;
            let key = key + (track % 12) as u8 + (beat % 5) as u8;
            let string = 1 + i as u8;
            let vel = 60 + (beat * 7 % 60) as u8;
            events.push(event(
                start,
                PerfEvent::On {
                    note,
                    key,
                    vel,
                    string,
                },
            ));
            for step in 1..24 {
                let semis = 0.4 * (step as f32 * 0.7).sin();
                events.push(event(start + step * 38, PerfEvent::Bend { note, semis }));
            }
            events.push(event(start + PPQ - 30, PerfEvent::Off { note }));
        }
    }
    events.sort_by_key(|e| (e.tick, !matches!(e.ev, PerfEvent::Off { .. })));
    events
}

/// The sixteen sounds that take the most time, each with a full pedalboard.
fn heaviest() -> Vec<(f64, Patch)> {
    let mut sounds: Vec<(f64, Patch)> = rh_dsp::factory_patches()
        .iter()
        .filter(|patch| patch.category != Category::Drums)
        .enumerate()
        .map(|(n, patch)| {
            let patch = full_board(patch, n);
            let mut project = project(vec![patch.clone()]);
            project.tracks[0].events = events(0);
            let mut engine = Engine::new(RATE);
            drop(engine.apply(prepare(EngineCmd::Load { project }, RATE)));
            drop(engine.apply(prepare(EngineCmd::Play, RATE)));
            let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
            let mut costs: Vec<f64> = (0..300)
                .map(|_| {
                    let start = Instant::now();
                    engine.process(&mut l, &mut r);
                    start.elapsed().as_secs_f64()
                })
                .collect();
            costs.sort_by(f64::total_cmp);
            (costs[150] * BLOCKS_PER_SEC as f64, patch)
        })
        .collect();
    sounds.sort_by(|a, b| b.0.total_cmp(&a.0));
    sounds.truncate(MAX_TRACKS);
    sounds
}

fn project(patches: Vec<Patch>) -> EngineProject {
    let track = |(i, patch): (usize, Patch)| EngineTrack {
        id: i as TrackId + 1,
        patch,
        mix: Mix {
            volume: 0.4,
            ..Mix::default()
        },
        events: events(i),
    };
    EngineProject {
        tempo: 120.0,
        time_sig: TimeSig::default(),
        cycle: Cycle {
            on: true,
            start: 0,
            end: 8 * 4 * PPQ,
        },
        metronome: Metronome {
            on: true,
            ..Metronome::default()
        },
        master_volume: 0.8,
        armed: Some(1),
        tracks: patches.into_iter().enumerate().map(track).collect(),
        input: InputConfig {
            mode: ModeSetting::Mpe,
            ..InputConfig::default()
        },
    }
}

// ---------------------------------------------------------------- everybody

/// What goes to the engine before a block.
#[allow(clippy::large_enum_variant)] // they live for one block
enum Input {
    Cmd(EngineCmd),
    Midi([u8; 3]),
}

struct Band {
    dice: Dice,
    patches: Vec<Patch>,
    /// Notes each guest holds, by string.
    held: [[Option<NoteId>; STRINGS as usize]; GUESTS],
    ids: NoteId,
    guitar: [bool; STRINGS as usize],
    tick: f64,
    rolling: bool,
    knob: usize,
}

impl Band {
    fn guest(&mut self, player: usize, ev: PerfEvent) -> Input {
        // A connection of its own for each: from next door to around the world.
        let late = player as f64 * 40.0 + 60.0 * self.dice.unit() as f64;
        let hearing = match self.dice.below(200) {
            0 => Hearing::Before,
            1 => Hearing::Apart,
            _ => Hearing::Now,
        };
        Input::Cmd(EngineCmd::Guest {
            player: player as u8 + 2,
            track: 2 + (player * 2) as TrackId,
            tick: (self.tick - late).max(0.0),
            later: player >= GUESTS / 2,
            hearing,
            ev,
        })
    }

    fn act(&mut self, block: usize) -> Vec<Input> {
        let mut doing = vec![];
        for player in 0..GUESTS {
            self.strum(player, block, &mut doing);
        }
        self.pick(block, &mut doing);
        self.turn_a_knob(block, &mut doing);
        self.change_the_song(&mut doing);
        doing
    }

    /// Six strings, struck about twice a second and bent forty times a second each.
    fn strum(&mut self, player: usize, block: usize, doing: &mut Vec<Input>) {
        let strikes = (block + player * 9).is_multiple_of(48);
        for string in 0..STRINGS as usize {
            let lets_go = strikes || self.dice.rate(0.3);
            if let Some(note) = self.held[player][string].filter(|_| lets_go) {
                doing.push(self.guest(player, PerfEvent::Off { note }));
                self.held[player][string] = None;
            }
            if strikes {
                self.ids += 1;
                let on = PerfEvent::On {
                    note: self.ids,
                    key: 40 + string as u8 * 5 + self.dice.below(8) as u8,
                    vel: 40 + self.dice.below(80) as u8,
                    string: string as u8 + 1,
                };
                self.held[player][string] = Some(self.ids);
                doing.push(self.guest(player, on));
            }
            let Some(note) = self.held[player][string] else {
                continue;
            };
            if (block + string).is_multiple_of(2) {
                let semis = 2.0 * self.dice.unit() - 1.0;
                doing.push(self.guest(player, PerfEvent::Bend { note, semis }));
            } else if block.is_multiple_of(3) {
                let value = self.dice.unit();
                doing.push(self.guest(player, PerfEvent::Expr { note, value }));
            }
        }
        if self.dice.rate(1.0 / 40.0) {
            self.held[player] = Default::default();
            let player = player as u8 + 2;
            doing.push(Input::Cmd(EngineCmd::GuestLeft { player }));
        }
    }

    /// The host's own guitar, one channel for each string.
    fn pick(&mut self, block: usize, doing: &mut Vec<Input>) {
        for string in 0..STRINGS as usize {
            let (channel, key) = (1 + string as u8, 64 - 5 * string as u8);
            if (block + 7 * string).is_multiple_of(31) {
                if self.guitar[string] {
                    doing.push(Input::Midi([0x80 | channel, key, 0]));
                }
                self.guitar[string] = !self.guitar[string];
                if self.guitar[string] {
                    doing.push(Input::Midi([0x90 | channel, key, 30]));
                }
            }
            if self.guitar[string] && (block + string).is_multiple_of(2) {
                let bend = 8192 + self.dice.below(400) as u16;
                let (low, high) = ((bend & 0x7F) as u8, (bend >> 7) as u8);
                doing.push(Input::Midi([0xE0 | channel, low, high]));
                let level = 60 + self.dice.below(60) as u8;
                doing.push(Input::Midi([0xB0 | channel, 11, level]));
            }
        }
    }

    /// Sixty times a second, a drag along one knob after another. Now and then another sound.
    fn turn_a_knob(&mut self, block: usize, doing: &mut Vec<Input>) {
        let turns = block * 60 / BLOCKS_PER_SEC != (block + 1) * 60 / BLOCKS_PER_SEC;
        if turns {
            self.knob += 1;
            let i = self.knob / 90 % self.patches.len();
            let patch = &mut self.patches[i];
            let to = (self.knob % 90) as f32 / 90.0;
            match self.knob / 90 / MAX_TRACKS % 4 {
                0 => patch.macros[1] = to,
                1 => patch.shape.mid = 2.0 * to - 1.0,
                2 => patch.dirt.amount = to,
                _ => (patch.macros[4], patch.bypass.amp) = (to, to > 0.5),
            }
            let id = i as TrackId + 1;
            let patch = patch.clone();
            doing.push(Input::Cmd(EngineCmd::SetPatch { id, patch }));
        }
        if self.dice.rate(0.2) {
            let (i, j) = (self.dice.below(MAX_TRACKS), self.dice.below(MAX_TRACKS));
            self.patches.swap(i, j);
            for i in [i, j] {
                let id = i as TrackId + 1;
                let patch = self.patches[i].clone();
                doing.push(Input::Cmd(EngineCmd::SetPatch { id, patch }));
            }
        }
    }

    fn change_the_song(&mut self, doing: &mut Vec<Input>) {
        let mut cmd = |cmd| doing.push(Input::Cmd(cmd));
        let dice = &mut self.dice;
        if dice.rate(0.5) {
            let bpm = 60.0 + dice.below(140) as f32;
            cmd(EngineCmd::SetTempo { bpm });
        }
        if dice.rate(0.2) {
            let start = dice.below(16) as Tick * PPQ;
            let end = start + (1 + dice.below(16)) as Tick * PPQ;
            let on = dice.below(5) > 0;
            let cycle = Cycle { on, start, end };
            cmd(EngineCmd::SetCycle { cycle });
        }
        if dice.rate(0.1) {
            let tick = dice.below(32) as Tick * PPQ;
            cmd(EngineCmd::Seek { tick });
        }
        if dice.rate(0.15) {
            cmd(match dice.below(4) {
                0 | 1 => EngineCmd::Record,
                2 => EngineCmd::PunchOut,
                _ => EngineCmd::Stop,
            });
        } else if !self.rolling && dice.rate(2.0) {
            cmd(EngineCmd::Play);
        }
        if dice.rate(0.2) {
            let i = dice.below(MAX_TRACKS);
            let (id, events) = (i as TrackId + 1, events(i + dice.below(5)));
            cmd(EngineCmd::SetEvents { id, events });
        }
        if dice.rate(1.0) {
            let id = 1 + dice.below(MAX_TRACKS) as TrackId;
            let mix = Mix {
                volume: 0.3 + 0.2 * dice.unit(),
                pan: dice.unit() - 0.5,
                mute: dice.below(20) == 0,
                ..Mix::default()
            };
            cmd(EngineCmd::SetMix { id, mix });
        }
    }

    /// Everybody lets go, or walks out, and the host presses Stop.
    fn let_go(&mut self) -> Vec<Input> {
        let mut doing = vec![Input::Cmd(EngineCmd::Stop)];
        for player in 0..GUESTS {
            for string in 0..STRINGS as usize {
                if let Some(note) = self.held[player][string].take().filter(|_| player % 2 == 0) {
                    doing.push(self.guest(player, PerfEvent::Off { note }));
                }
            }
            if player % 2 == 1 {
                let player = player as u8 + 2;
                doing.push(Input::Cmd(EngineCmd::GuestLeft { player }));
            }
        }
        for (string, down) in self.guitar.iter_mut().enumerate() {
            if std::mem::take(down) {
                let (channel, key) = (1 + string as u8, 64 - 5 * string as u8);
                doing.push(Input::Midi([0x80 | channel, key, 0]));
            }
        }
        doing
    }
}

// ---------------------------------------------------------------- the audio thread

enum Ready {
    Msg(EngineMsg),
    Midi([u8; 3]),
}

struct Stage {
    engine: Engine,
    bin: Vec<Garbage>,
    /// Share of a block's time that each one took.
    costs: Vec<f32>,
    voices: u16,
    events: u64,
    peak: f32,
}

impl Stage {
    /// One turn of the audio thread, and nothing it does may touch the heap.
    fn block(&mut self, doing: Vec<Input>) {
        let mut ready: Vec<Ready> = doing
            .into_iter()
            .map(|input| match input {
                Input::Cmd(cmd) => Ready::Msg(prepare(cmd, RATE)),
                Input::Midi(bytes) => Ready::Midi(bytes),
            })
            .collect();
        self.bin.reserve(ready.len() + 200);
        let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        let start = Instant::now();
        TOUCHED.set(0);
        WATCHING.set(true);
        for input in ready.drain(..) {
            match input {
                Ready::Msg(msg) => {
                    let garbage = self.engine.apply(msg);
                    if !garbage.is_empty() {
                        self.bin.push(garbage);
                    }
                }
                Ready::Midi(bytes) => self.engine.midi(&bytes),
            }
        }
        self.engine.process(&mut l, &mut r);
        while let Some(garbage) = self.engine.take_garbage() {
            self.bin.push(garbage);
        }
        while self.engine.poll_event().is_some() {
            self.events += 1;
        }
        let status = self.engine.status();
        WATCHING.set(false);
        let took = start.elapsed().as_secs_f64() * BLOCKS_PER_SEC as f64;
        assert_eq!(TOUCHED.get(), 0, "trips to the heap on the audio thread");
        self.costs.push(took as f32);
        self.voices = self.voices.max(status.voices);
        self.bin.clear();
        self.peak = l.iter().chain(&r).fold(0.0, |peak, x| {
            assert!(x.is_finite() && x.abs() <= 1.0, "a sample of {x}");
            peak.max(x.abs())
        });
    }
}

fn percentile(sorted: &[f32], share: f64) -> f32 {
    100.0 * sorted[((sorted.len() - 1) as f64 * share) as usize]
}

fn main() {
    let mut args = std::env::args().skip(1);
    let minutes: f64 = args.next().map_or(1.0, |a| a.parse().expect("minutes"));
    let seed: u64 = args.next().map_or(1, |a| a.parse().expect("a seed"));
    if let Some(folder) = args.next() {
        for file in std::fs::read_dir(folder).expect("a folder").flatten() {
            let is_pack = file.path().extension().is_some_and(|e| e == "rhpack");
            if is_pack {
                let bytes = std::fs::read(file.path()).expect("a file");
                samples::install(samples::read_pack(&bytes).expect("a pack"));
            }
        }
    }

    let heavy = heaviest();
    println!("one track alone, share of a core:");
    for (cost, patch) in &heavy {
        println!("  {:>5.1} %  {}", 100.0 * cost, patch.name);
    }
    let patches: Vec<Patch> = heavy.into_iter().map(|(_, patch)| patch).collect();
    let mut stage = Stage {
        engine: Engine::new(RATE),
        bin: vec![],
        costs: vec![],
        voices: 0,
        events: 0,
        peak: 0.0,
    };
    let mut band = Band {
        dice: Dice(seed),
        patches: patches.clone(),
        held: Default::default(),
        ids: 0,
        guitar: Default::default(),
        tick: 0.0,
        rolling: true,
        knob: 0,
    };
    let project = project(patches);
    stage.block(vec![
        Input::Cmd(EngineCmd::Load { project }),
        Input::Cmd(EngineCmd::Play),
    ]);

    let blocks = (minutes * 60.0) as usize * BLOCKS_PER_SEC;
    let (mut done, mut acts, mut busy) = (0, 0, vec![]);
    let started = Instant::now();
    while done < blocks {
        for _ in 0..ACT_SECS * BLOCKS_PER_SEC {
            let status = stage.engine.status();
            band.tick = status.tick;
            band.rolling = status.state != TransportState::Stopped;
            let doing = band.act(done);
            stage.block(doing);
            done += 1;
        }
        busy.append(&mut stage.costs);
        let doing = band.let_go();
        stage.block(doing);
        for _ in 0..REST_SECS * BLOCKS_PER_SEC {
            stage.block(vec![]);
            done += 1;
        }
        stage.costs.clear();
        let voices = stage.engine.status().voices;
        assert_eq!(voices, 0, "a note goes on after everybody has let go");
        assert!(stage.peak < 1e-3, "it is not quiet: {}", stage.peak);
        stage.block(vec![Input::Cmd(EngineCmd::Play)]);
        acts += 1;
        if acts % 5 == 0 {
            let at = done as f64 / (60 * BLOCKS_PER_SEC) as f64;
            println!(
                "{at:.0} minutes, {acts} silences, {:.0?}",
                started.elapsed()
            );
        }
    }

    busy.sort_by(f32::total_cmp);
    let average = 100.0 * busy.iter().map(|c| *c as f64).sum::<f64>() / busy.len() as f64;
    println!("seed {seed}: no panic, no trip to the heap, no note left after {acts} silences");
    println!(
        "  {} blocks, {} notes of guests, {} events reported, {} voices at most",
        done, band.ids, stage.events, stage.voices
    );
    println!(
        "  share of a core while playing: average {average:.0} %, median {:.0} %, 99 of 100 blocks {:.0} %, worst {:.0} %",
        percentile(&busy, 0.5),
        percentile(&busy, 0.99),
        percentile(&busy, 1.0),
    );
}
