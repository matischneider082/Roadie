//! Bouncing a song to a buffer, through exactly the code that plays it live.

use crate::{prepare, Engine};
use rh_model::{Cycle, EngineCmd, EngineProject, Metronome, OrganParams, TrackId, VoiceParams};

/// Rendered in pieces of this many frames. The song's blocks end where these do, so tracks need the same.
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
    let mut engine = set_off(project.clone(), sample_rate);
    let rate = engine.core.sample_rate;
    let song = song_frames(&engine);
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

/// How many frames [`render_track`] gives for every track of a project: the whole song and the longest tail
/// there is. 0 without any events.
pub fn track_frames(project: &EngineProject, sample_rate: f32) -> usize {
    let engine = set_off(sounding_only(project, None), sample_rate);
    match song_frames(&engine) {
        0 => 0,
        song => song + (MAX_TAIL_SECS * engine.core.sample_rate) as usize,
    }
}

/// Bounce one track of a project, with its fader and pan, its share of the Space reverb and the master fader,
/// but without the limiter. All tracks of a project come out equally long, and together they add up to
/// what the limiter gets in [`render_project`]. That adds a delay of a millisecond, which is not in here:
/// tracks begin exactly on the beat.
///
/// For that the whole song has to be in `project`, not only the track that is wanted: where the notes of the
/// others begin and end decides how the sound is cut into blocks.
///
/// `take` gets the left and the right side piece by piece, and returns false to stop. The result tells
/// whether all of it was made. A project without events gives nothing.
pub fn render_track(
    project: &EngineProject,
    track: TrackId,
    sample_rate: f32,
    mut take: impl FnMut(&[f32], &[f32]) -> bool,
) -> bool {
    let mut engine = set_off(sounding_only(project, Some(track)), sample_rate);
    let rate = engine.core.sample_rate;
    let song = song_frames(&engine);
    if song == 0 {
        return true;
    }
    let frames = song + (MAX_TAIL_SECS * rate) as usize;
    let fade = (FADE_SECS * rate) as usize;
    let (mut l, mut r) = ([0.0; CHUNK], [0.0; CHUNK]);
    let mut at = 0;
    while at < frames {
        let n = CHUNK.min(frames - at);
        let (l, r) = (&mut l[..n], &mut r[..n]);
        engine.core.process_track(track, l, r);
        for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            let gain = closing_gain(frames - at - i - 1, fade);
            for x in [l, r] {
                // The mix leaves out broken samples as well.
                *x = if x.is_finite() { *x * gain } else { 0.0 };
            }
        }
        if !take(l, r) {
            return false;
        }
        at += n;
    }
    true
}

/// An engine in which the song is just setting off, with nothing else in it.
fn set_off(project: EngineProject, sample_rate: f32) -> Engine {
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
        ..project
    };
    let mut engine = Engine::new(sample_rate);
    let rate = engine.core.sample_rate;
    engine.apply(prepare(EngineCmd::Load { project }, rate));
    engine.apply(prepare(EngineCmd::Play, rate));
    engine
}

/// The same project with cheap sounds on all tracks but one. They get their notes like any other, but nobody
/// renders them.
fn sounding_only(project: &EngineProject, track: Option<TrackId>) -> EngineProject {
    let mut project = project.clone();
    for other in &mut project.tracks {
        if Some(other.id) != track {
            other.patch.layers.truncate(1);
            for layer in &mut other.patch.layers {
                layer.voice = VoiceParams::Organ(OrganParams::default());
            }
        }
    }
    project
}

/// Up to the last event, but not beyond what is worth its memory.
fn song_frames(engine: &Engine) -> usize {
    let most = (MAX_SONG_SECS * engine.core.sample_rate) as usize;
    engine.core.song_frames().min(most)
}

fn fade_out(out: &mut [f32], frames: usize) {
    let (all, _) = out.as_chunks_mut::<2>();
    let start = all.len().saturating_sub(frames);
    let tail = &mut all[start..];
    let n = tail.len();
    for (i, frame) in tail.iter_mut().enumerate() {
        let gain = closing_gain(n - i - 1, n);
        frame[0] *= gain;
        frame[1] *= gain;
    }
}

/// Of a frame that has `left` more after it, when the last `fade` frames of all fade out.
fn closing_gain(left: usize, fade: usize) -> f32 {
    if left >= fade {
        1.0
    } else {
        1.0 - (fade - left) as f32 / fade as f32
    }
}
