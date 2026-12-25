//! How much of the audio thread do eight busy tracks take?
//!
//! `cargo run --release -p rh-engine --example load`

use rh_engine::{prepare, Engine};
use rh_model::*;
use std::time::Instant;

const RATE: f32 = 48_000.0;
const BLOCK: usize = 256;

/// Four-note chords every beat and a sixteenth-note line on top, for 48 bars.
fn events() -> Vec<SeqEvent> {
    let mut events = vec![];
    let mut id = 1;
    let mut note = |tick: Tick, len: Tick, key: u8| {
        events.push(SeqEvent {
            tick,
            ev: PerfEvent::On {
                note: id,
                key,
                vel: 96,
                string: 0,
            },
        });
        events.push(SeqEvent {
            tick: tick + len,
            ev: PerfEvent::Off { note: id },
        });
        id += 1;
    };
    for beat in 0..192 {
        for key in [48, 55, 59, 64] {
            note(beat * PPQ, PPQ - 20, key + (beat % 5) as u8);
        }
        for step in 0..4 {
            note(
                beat * PPQ + step * PPQ / 4,
                PPQ / 5,
                67 + ((beat * 4 + step) % 12) as u8,
            );
        }
    }
    events
}

fn track(id: usize, patch: &Patch) -> EngineTrack {
    let mix = Mix {
        volume: 0.6,
        ..Mix::default()
    };
    EngineTrack {
        id: id as TrackId + 1,
        patch: patch.clone(),
        mix,
        events: events(),
    }
}

/// What each block costs, as a share of the time it lasts, and the most voices heard at once.
///
/// The same performance is timed several times and the quickest run of each block counts, so that
/// other programs on the machine do not blur the picture.
fn measure(tracks: &[EngineTrack], secs: usize, runs: usize) -> (Vec<f64>, u16) {
    let blocks = secs * RATE as usize / BLOCK;
    let (mut costs, mut voices) = (vec![f64::MAX; blocks], 0);
    for _ in 0..runs {
        let project = EngineProject {
            tempo: 100.0,
            time_sig: TimeSig::default(),
            cycle: Cycle::default(),
            metronome: Metronome {
                on: true,
                ..Metronome::default()
            },
            master_volume: 0.8,
            armed: Some(1),
            tracks: tracks.to_vec(),
            input: InputConfig::default(),
        };
        let mut engine = Engine::new(RATE);
        engine.apply(prepare(EngineCmd::Load { project }, RATE));
        engine.apply(prepare(EngineCmd::Play, RATE));
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        for cost in &mut costs {
            let start = Instant::now();
            engine.process(&mut l, &mut r);
            let share = start.elapsed().as_secs_f64() * RATE as f64 / BLOCK as f64;
            *cost = cost.min(share);
            voices = voices.max(engine.status().voices);
        }
    }
    costs.sort_by(f64::total_cmp);
    (costs, voices)
}

fn average(costs: &[f64]) -> f64 {
    100.0 * costs.iter().sum::<f64>() / costs.len().max(1) as f64
}

fn main() {
    let patches = rh_dsp::factory_patches();
    let tracks: Vec<EngineTrack> = (0..8)
        .map(|i| track(i, &patches[i * patches.len() / 8]))
        .collect();

    let (idle, _) = measure(&[], 2, 3);
    println!("empty song: {:.2} % of one core", average(&idle));
    for t in &tracks {
        let (costs, voices) = measure(std::slice::from_ref(t), 5, 3);
        println!(
            "{:>20}: {:5.1} %, {voices} voices",
            t.patch.name,
            average(&costs)
        );
    }
    let (costs, voices) = measure(&tracks, 12, 4);
    println!("all eight, {voices} voices, blocks of {BLOCK} at {RATE} Hz:");
    println!("  average {:.1} %", average(&costs));
    println!(
        "  99th percentile block {:.1} %",
        100.0 * costs[costs.len() * 99 / 100]
    );
    println!("  worst block {:.1} %", 100.0 * costs[costs.len() - 1]);
}
