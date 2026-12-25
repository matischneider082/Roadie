//! Bouncing a song to a buffer, through exactly the code that plays it live.

use crate::{prepare, Engine};
use rh_model::{Cycle, EngineCmd, EngineProject, Metronome};

/// Rendered in pieces of this many frames.
const CHUNK: usize = 1024;
/// Longer songs are cut here, so that one stray note years away cannot exhaust the memory.
const MAX_SONG_SECS: f32 = 2.0 * 3600.0;
/// Memory claimed up front; longer songs grow it.
const USUAL_SECS: f32 = 300.0;
const MAX_TAIL_SECS: f32 = 8.0;
/// -80 dB counts as died away, once it has lasted longer than a gap between echo repeats.
const SILENCE: f32 = 1e-4;
const SILENT_SECS: f32 = 2.0;
/// Kept after the last audible sample.
const MARGIN_SECS: f32 = 0.05;
/// Fade when something is still sounding at the longest tail.
const FADE_SECS: f32 = 0.5;

/// Bounce a project to interleaved stereo, from the start through the last event plus a tail
/// that lasts until the sound has died away (at most 8 seconds). The cycle and metronome are
/// ignored. A project without events gives an empty buffer. Songs are cut after two hours.
pub fn render_project(project: &EngineProject, sample_rate: f32) -> Vec<f32> {
    let project = EngineProject {
        cycle: Cycle {
            on: false,
            ..project.cycle
        },
        metronome: Metronome {
            on: false,
            ..project.metronome
        },
        armed: None,
        ..project.clone()
    };
    let mut engine = Engine::new(sample_rate);
    let rate = engine.core.sample_rate;
    engine.apply(prepare(EngineCmd::Load { project }, rate));
    engine.apply(prepare(EngineCmd::Play, rate));

    let song = engine
        .core
        .song_frames()
        .min((MAX_SONG_SECS * rate) as usize);
    if song == 0 {
        return Vec::new();
    }
    let longest = song + (MAX_TAIL_SECS * rate) as usize;
    let mut out = Vec::with_capacity(2 * longest.min((USUAL_SECS * rate) as usize));
    let (mut l, mut r) = ([0.0; CHUNK], [0.0; CHUNK]);
    // Frames up to and including the last audible one.
    let mut audible = song;
    let mut at = 0;
    while at < longest && (at < song || at < audible + (SILENT_SECS * rate) as usize) {
        let n = CHUNK.min(longest - at);
        engine.process(&mut l[..n], &mut r[..n]);
        for (i, (l, r)) in l[..n].iter().zip(&r[..n]).enumerate() {
            if l.abs().max(r.abs()) > SILENCE {
                audible = audible.max(at + i + 1);
            }
            out.extend([*l, *r]);
        }
        at += n;
    }

    let margin = (MARGIN_SECS * rate) as usize;
    if audible + margin >= longest {
        fade_out(&mut out, (FADE_SECS * rate) as usize);
    } else {
        out.truncate(2 * (audible + margin));
    }
    out
}

fn fade_out(out: &mut [f32], frames: usize) {
    let start = out.len().saturating_sub(2 * frames);
    let (tail, _) = out[start..].as_chunks_mut::<2>();
    let n = tail.len() as f32;
    for (i, frame) in tail.iter_mut().enumerate() {
        let gain = 1.0 - (i + 1) as f32 / n;
        frame[0] *= gain;
        frame[1] *= gain;
    }
}
