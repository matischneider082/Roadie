//! The audio thread's methods may not touch the heap. A counting allocator watches a busy session.

mod common;
use common::*;
use rh_engine::{prepare, Engine, EngineMsg, Garbage};
use rh_model::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local! {
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    static TOUCHED: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

fn note() {
    // During thread teardown the cells may be gone; nothing is being watched then.
    let watching = WATCHING.try_with(Cell::get).unwrap_or(false);
    if watching {
        let _ = TOUCHED.try_with(|t| t.set(t.get() + 1));
    }
}

// SAFETY: defers to the system allocator; the bookkeeping uses only const-initialised cells.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note();
        System.realloc(ptr, layout, size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Run something the way the audio thread would and count its trips to the heap.
fn watched<T>(work: impl FnOnce() -> T) -> (T, usize) {
    TOUCHED.set(0);
    WATCHING.set(true);
    let result = work();
    WATCHING.set(false);
    (result, TOUCHED.get())
}

#[test]
fn the_allocator_is_really_watching() {
    assert!(watched(|| Vec::<u8>::with_capacity(100)).1 >= 1);
    let boxed = Box::new(1);
    assert_eq!(watched(move || drop(boxed)).1, 1);
}

fn busy_events(seed: i64) -> Vec<SeqEvent> {
    let mut events = vec![];
    for i in 0..64 {
        let (tick, id) = (i * 120 + seed, i as NoteId);
        events.push(on(tick, id, 36 + ((i * 7 + seed) % 48) as u8));
        for b in 0..10 {
            events.push(SeqEvent {
                tick: tick + b * 11,
                ev: PerfEvent::Bend {
                    note: id,
                    semis: 0.1 * b as f32,
                },
            });
            events.push(SeqEvent {
                tick: tick + b * 11,
                ev: PerfEvent::Expr {
                    note: id,
                    value: 0.5,
                },
            });
        }
        events.push(off(tick + 200, id));
    }
    events
}

fn factory(i: usize) -> Patch {
    let all = rh_dsp::factory_patches();
    all[i % all.len()].clone()
}

fn busy_track(id: TrackId, n: usize) -> EngineTrack {
    EngineTrack {
        patch: factory(n),
        ..track(id, busy_events(n as i64))
    }
}

/// What the user does before each block. Every command of the contract appears.
fn script(block: usize) -> Vec<EngineCmd> {
    let id = 1 + (block % 8) as TrackId;
    let finger = (block % 5) as u32;
    let mut cmds = vec![
        EngineCmd::SetMacro {
            id,
            index: (block % 6) as u8,
            value: (block % 100) as f32 / 100.0,
        },
        EngineCmd::SetMix {
            id,
            mix: Mix {
                pan: 0.3,
                solo: block % 90 > 80,
                ..Mix::default()
            },
        },
        EngineCmd::TouchOn {
            id: finger,
            key: 60,
            vel: 100,
            string: 1 + (block % 6) as u8,
        },
        EngineCmd::TouchBend {
            id: finger,
            semis: 0.7,
        },
    ];
    cmds.extend(guests(block));
    cmds.extend(match block % 40 {
        1 => vec![EngineCmd::Record],
        3 => vec![EngineCmd::SetEvents {
            id,
            events: busy_events(block as i64 % 50),
        }],
        6 => vec![EngineCmd::SetPatch {
            id,
            patch: factory(block),
        }],
        8 => vec![EngineCmd::SetTempo {
            bpm: 70.0 + (block % 60) as f32,
        }],
        9 => vec![EngineCmd::PunchOut],
        10 => vec![EngineCmd::SetArmed { id: Some(id) }],
        12 => vec![EngineCmd::PutTrack {
            track: busy_track(id, block),
        }],
        15 => vec![EngineCmd::RemoveTrack { id }],
        16 => vec![EngineCmd::PutTrack {
            track: busy_track(id, block + 1),
        }],
        18 => vec![
            EngineCmd::Seek { tick: 480 },
            EngineCmd::TouchOff { id: finger },
        ],
        20 => vec![EngineCmd::SetCycle {
            cycle: Cycle {
                on: true,
                start: 0,
                end: 3840,
            },
        }],
        22 => vec![EngineCmd::SetTimeSig {
            sig: TimeSig { num: 3, den: 4 },
        }],
        24 => vec![EngineCmd::SetMetronome {
            metronome: Metronome {
                on: true,
                ..Metronome::default()
            },
        }],
        25 => vec![EngineCmd::SetMaster { volume: 0.7 }],
        27 => vec![EngineCmd::Stop, EngineCmd::RecordOnFirstNote],
        30 => vec![EngineCmd::SetInput {
            config: InputConfig {
                mode: [ModeSetting::Mpe, ModeSetting::Single][block / 40 % 2],
                ..Default::default()
            },
        }],
        32 => vec![EngineCmd::SetTuner {
            on: (block / 40).is_multiple_of(3),
        }],
        // Only the pedalboard differs, so the voices stay.
        33 if block % 80 < 40 => vec![EngineCmd::SetPatch {
            id,
            patch: Patch {
                dirt: Dirt {
                    kind: DirtKind::Fuzz,
                    ..Dirt::default()
                },
                motion: MotionKind::Flanger,
                ..factory(id as usize)
            },
        }],
        33 => vec![EngineCmd::Panic],
        34 => vec![EngineCmd::Stop],
        36 => vec![EngineCmd::Play],
        _ => vec![],
    });
    if block % 200 == 199 {
        cmds.push(EngineCmd::Load { project: song() });
        cmds.push(EngineCmd::Play);
    }
    cmds
}

/// Seven people strumming and bending, some heard at once and some a cycle later.
fn guests(block: usize) -> Vec<EngineCmd> {
    let player = 2 + (block % 7) as u8;
    let track = 1 + (block % 8) as TrackId;
    let guest = |note: usize, ev: fn(NoteId) -> PerfEvent| EngineCmd::Guest {
        player,
        track,
        tick: (block * 37 % 3840) as f64,
        later: block % 14 < 7,
        hearing: [Hearing::Now, Hearing::Now, Hearing::Before, Hearing::Apart][block / 7 % 4],
        ev: ev(note as NoteId),
    };
    let mut cmds: Vec<_> = (0..6)
        .flat_map(|string| {
            [
                guest(string, |n| strike(n, 45 + n as u8 * 5)),
                guest(string, |note| PerfEvent::Bend { note, semis: 0.3 }),
                guest(string, |note| PerfEvent::Expr { note, value: 0.6 }),
            ]
        })
        .collect();
    if block % 21 < 14 {
        cmds.extend((0..6).map(|string| guest(string, |note| PerfEvent::Off { note })));
    }
    if block % 57 == 56 {
        cmds.push(EngineCmd::GuestLeft { player });
    }
    cmds
}

fn song() -> EngineProject {
    let mut song = project((1..=8).map(|id| busy_track(id, id as usize)).collect());
    // One of them is a real guitar, plugged in.
    song.tracks[2].patch.layers[0].voice = VoiceParams::Live(LiveParams::default());
    song
}

/// What a guitar sends before each block: picking, bending, envelope, pedal, knobs, a program.
fn guitar(block: usize) -> [[u8; 3]; 8] {
    let string = (block % 6) as u8;
    let (channel, key) = (1 + string, 40 + string * 5 + (block / 6 % 7) as u8);
    let strike = if block % 12 < 6 { 0x90 } else { 0x80 };
    [
        [strike | channel, key, 90],
        [0xE0 | channel, (block % 128) as u8, 70],
        [0xB0 | channel, 11, (block % 128) as u8],
        [0xD0 | channel, (block % 128) as u8, 0],
        [0xB0, 64, if block % 16 < 8 { 127 } else { 0 }],
        [0xB0, 22, (block % 128) as u8],
        [0x90, key + 12, 80],
        [0x80, key + 12, 0],
    ]
}

#[test]
fn a_busy_session_never_touches_the_heap() {
    let mut engine = Engine::new(RATE);
    let mut bin: Vec<Garbage> = Vec::with_capacity(4096);
    drop(engine.apply(prepare(EngineCmd::Load { project: song() }, RATE)));
    let (mut l, mut r) = ([0.0f32; 480], [0.0f32; 480]);
    let mut collected = 0;
    let hum: [f32; 480] = std::array::from_fn(|i| (i as f32 * 0.05).sin() * 0.2);
    for block in 0..800 {
        let mut msgs: Vec<EngineMsg> = script(block)
            .into_iter()
            .map(|c| prepare(c, RATE))
            .collect();
        msgs.reverse();
        let midi = guitar(block);
        let frames = [480, 128, 1, 333][block % 4];
        let ((), touched) = watched(|| {
            while let Some(msg) = msgs.pop() {
                bin.push(engine.apply(msg));
            }
            for (i, bytes) in midi.iter().enumerate() {
                engine.set_hearing_delay((block % 50 + i) as f64 * 0.01);
                // Channel pressure has one data byte.
                let len = if bytes[0] & 0xF0 == 0xD0 { 2 } else { 3 };
                engine.midi(&bytes[..len]);
            }
            if block % 97 == 96 {
                engine.midi_disconnected();
            }
            if block % 3 == 0 {
                let input = [&hum[..frames], &hum[..frames]];
                engine.process_with_input(input, &mut l[..frames], &mut r[..frames]);
            } else {
                engine.process(&mut l[..frames], &mut r[..frames]);
            }
            while let Some(garbage) = engine.take_garbage() {
                collected += 1;
                bin.push(garbage);
            }
            // Now and then the UI is asleep and the event queue overflows.
            if block % 400 > 300 {
                while engine.poll_event().is_some() {}
            }
            engine.set_load(0.1);
            std::hint::black_box(engine.status());
        });
        assert_eq!(touched, 0, "block {block} went to the heap");
        assert!(l.iter().chain(&r).all(|v| v.is_finite()));
        bin.clear();
    }
    assert!(
        collected > 50,
        "replaced sounds come back once they have rung out ({collected})"
    );
}

/// More replaced sounds than there is room to let ring out, and a host that collects none of them.
#[test]
fn a_burst_of_replacements_never_touches_the_heap() {
    let mut engine = Engine::new(RATE);
    let mut bin: Vec<Garbage> = Vec::with_capacity(4096);
    let (mut l, mut r) = ([0.0f32; 480], [0.0f32; 480]);
    let mut msgs: Vec<EngineMsg> = vec![];
    for round in 0..6 {
        msgs.push(prepare(EngineCmd::Load { project: song() }, RATE));
        msgs.push(prepare(EngineCmd::Play, RATE));
        for id in 1..=8 {
            msgs.push(prepare(
                EngineCmd::SetPatch {
                    id,
                    patch: factory(round + id as usize),
                },
                RATE,
            ));
        }
    }
    for id in 9..20 {
        msgs.push(prepare(
            EngineCmd::PutTrack {
                track: busy_track(id, 1),
            },
            RATE,
        ));
        msgs.push(prepare(EngineCmd::RemoveTrack { id }, RATE));
    }
    msgs.reverse();
    let mut step = |render: bool| {
        let ((), touched) = watched(|| {
            if let Some(msg) = msgs.pop() {
                bin.push(engine.apply(msg));
            }
            if render {
                engine.process(&mut l, &mut r);
            }
        });
        assert_eq!(touched, 0);
    };
    (0..60).for_each(|_| step(false));
    (0..400).for_each(|_| step(true));
}

/// More than can wait, held for ever, and then all of it let go of at once.
#[test]
fn a_flood_of_guests_never_touches_the_heap() {
    let mut engine = Engine::new(RATE);
    let mut bin: Vec<Garbage> = Vec::with_capacity(64);
    drop(engine.apply(prepare(EngineCmd::Load { project: song() }, RATE)));
    let end = 480_000;
    let cycle = Cycle {
        on: true,
        start: 0,
        end,
    };
    drop(engine.apply(prepare(EngineCmd::SetCycle { cycle }, RATE)));
    drop(engine.apply(prepare(EngineCmd::Play, RATE)));
    let (mut l, mut r) = ([0.0f32; 480], [0.0f32; 480]);
    let mut msgs: Vec<EngineMsg> = vec![];
    for i in 0..12_000u32 {
        let guest = |ev| EngineCmd::Guest {
            player: 2 + (i % 7) as u8,
            track: 1 + i % 8,
            tick: (i % 1000) as f64,
            later: i % 5 > 0,
            hearing: Hearing::Now,
            ev,
        };
        msgs.push(prepare(guest(strike(i, 40 + (i % 40) as u8)), RATE));
        for semis in [0.1, 0.2] {
            msgs.push(prepare(guest(PerfEvent::Bend { note: i, semis }), RATE));
        }
        if i % 3 == 0 {
            msgs.push(prepare(guest(PerfEvent::Off { note: i }), RATE));
        }
    }
    msgs.push(prepare(EngineCmd::Stop, RATE));
    msgs.reverse();
    let mut times = vec![];
    while !msgs.is_empty() {
        let started = std::time::Instant::now();
        let ((), touched) = watched(|| {
            for _ in 0..40 {
                if let Some(msg) = msgs.pop() {
                    drop(engine.apply(msg));
                }
            }
        });
        times.push(started.elapsed());
        let ((), more) = watched(|| {
            engine.process(&mut l, &mut r);
            while engine.poll_event().is_some() {}
        });
        assert_eq!(touched + more, 0);
        bin.clear();
    }
    let last = times[times.len() - 1];
    times.sort();
    let usual = times[times.len() / 2];
    println!("40 messages with everything full: {usual:?}; stopping it all: {last:?}");
    // Generous: other programs are running too. A block lasts 10 ms.
    assert!(usual.as_micros() < 3000, "{usual:?}");
}

#[test]
fn an_engine_can_move_to_the_audio_thread() {
    fn is_send<T: Send>() {}
    is_send::<Engine>();
    is_send::<EngineMsg>();
    is_send::<Garbage>();
}
