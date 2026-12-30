//! Bouncing tracks one by one. The point of it is that they add up to the mix, so most of this compares sums.

mod common;
use common::*;
use rh_dsp::factory_patches;
use rh_engine::{render_project, render_track, track_frames};
use rh_model::*;

const BEAT: Tick = PPQ;

/// A note on every beat from `first` to `last`, with a line of bends through each if asked for.
fn tune(first: Tick, last: Tick, key: impl Fn(Tick) -> u8, bends: bool) -> Vec<SeqEvent> {
    let mut events = vec![];
    for beat in first..last {
        let (at, note) = (beat * BEAT, beat as NoteId + 1);
        events.push(on(at, note, key(beat)));
        for i in (20..BEAT - 120).step_by(7).filter(|_| bends) {
            let semis = 0.7 * (i as f32 / 60.0).sin();
            let ev = PerfEvent::Bend { note, semis };
            events.push(SeqEvent { tick: at + i, ev });
        }
        events.push(off(at + BEAT - 100, note));
    }
    events
}

/// The factory sound number `skip` of a kind, with the Space knob where it is wanted.
fn sound(category: Category, skip: usize, space: f32) -> Patch {
    let playable = |p: &&Patch| {
        let live = |l: &Layer| matches!(l.voice, VoiceParams::Live(_));
        p.category == category && !p.layers.iter().any(live)
    };
    let mut found = factory_patches().iter().filter(playable);
    let mut patch = found.nth(skip).expect("a sound").clone();
    patch.macros[3] = space;
    patch
}

/// Drums off the grid of the others, two tracks that bend all the time, Space on three, and one track that
/// only enters when the room has long gone to sleep.
fn song() -> EngineProject {
    let drums = (0..8)
        .flat_map(|i| {
            let at = i * BEAT / 2 + i % 3 * 37;
            let key = [36, 42, 38, 42][i as usize % 4];
            [on(at, i as NoteId + 1, key), off(at + 90, i as NoteId + 1)]
        })
        .collect();
    let part = |id, patch, volume, pan, events| EngineTrack {
        id,
        patch,
        mix: Mix {
            volume,
            pan,
            ..Mix::default()
        },
        events,
    };
    let lead = tune(0, 4, |b| 64 + (b % 3) as u8, true);
    let keys = tune(1, 4, |b| 57 + (b % 4) as u8, true);
    let bass = tune(20, 22, |_| 40, false);
    project(vec![
        part(1, sound(Category::Drums, 0, 0.3), 0.7, 0.0, drums),
        part(2, sound(Category::Leads, 0, 0.8), 0.5, -0.4, lead),
        part(3, sound(Category::Keys, 0, 0.0), 0.6, 0.5, keys),
        part(4, sound(Category::Bass, 1, 0.5), 0.6, 0.0, bass),
    ])
}

fn bounce(project: &EngineProject, track: TrackId) -> Vec<f32> {
    let mut out = vec![];
    let whole = render_track(project, track, RATE, |l, r| {
        out.extend(l.iter().zip(r).flat_map(|(l, r)| [*l, *r]));
        true
    });
    assert!(whole);
    out
}

fn ids(project: &EngineProject) -> Vec<TrackId> {
    project.tracks.iter().map(|t| t.id).collect()
}

fn sum(project: &EngineProject, tracks: &[TrackId]) -> Vec<f32> {
    let mut sum = vec![0.0; 2 * track_frames(project, RATE)];
    for track in tracks {
        let one = bounce(project, *track);
        assert_eq!(one.len(), sum.len(), "track {track}");
        sum.iter_mut().zip(one).for_each(|(s, x)| *s += x);
    }
    sum
}

/// What gets to the limiter. The fader of a far quieter mix, which leaves the limiter alone, stands at an
/// eighth of the gain, and that comes off again without any rounding.
fn before_the_limiter(project: &EngineProject) -> Vec<f32> {
    assert_eq!(
        fader_gain(project.master_volume),
        8.0 * fader_gain(0.4),
        "in the middle"
    );
    let quiet = EngineProject {
        master_volume: 0.4,
        ..project.clone()
    };
    let mix = render_project(&quiet, RATE);
    assert!(rh_lab::peak(&mix) < 0.9);
    mix.iter().map(|x| x * 8.0).collect()
}

/// The loudest sample of the difference, in dB below full scale.
fn left_over(a: &[f32], b: &[f32]) -> f32 {
    let difference: Vec<f32> = a.iter().zip(b).map(|(a, b)| a - b).collect();
    rh_lab::db(rh_lab::peak(&difference))
}

#[test]
fn all_tracks_together_are_the_mix() {
    let song = song();
    let mix = render_project(&song, RATE);
    let sum = sum(&song, &ids(&song));
    assert!(rh_lab::peak(&sum) > 0.1, "it sounds");
    assert!(rh_lab::peak(&sum) < 0.9, "the limiter has nothing to do");
    assert!(sum.len() >= mix.len());
    let worst = left_over(&mix, &sum);
    assert!(worst < -100.0, "{worst} dBFS");
}

/// The last half second fades out in every track, so it has to in the mix as well. Two of these sounds die away
/// in the midst of it, and the third would go on for longer.
#[test]
fn a_long_echo_ends_alike_in_both() {
    for name in ["starlight-celesta", "lazy-river-keys", "vault-of-stars"] {
        let mut sounds = factory_patches().iter();
        let mut patch = sounds.find(|p| p.id == name).expect(name).clone();
        // Space and Echo.
        (patch.macros[3], patch.macros[4]) = (1.0, 1.0);
        let part = EngineTrack {
            patch,
            ..track(1, tune(0, 1, |_| 45, false))
        };
        let song = project(vec![part]);
        let mix = render_project(&song, RATE);
        assert!((0.05..0.9).contains(&rh_lab::peak(&mix)), "{name}");
        let early = (track_frames(&song, RATE) - mix.len() / 2) as f32 / RATE;
        assert!(early < 0.5, "{name} ends {early} s early");
        let worst = left_over(&mix, &bounce(&song, 1));
        assert!(worst < -100.0, "{name}: {worst} dBFS");
    }
}

#[test]
fn sixteen_tracks_louder_than_a_file_can_be_add_up_too() {
    let categories = [
        Category::Keys,
        Category::Leads,
        Category::Bass,
        Category::Pads,
        Category::Organ,
    ];
    let mut song = song();
    for i in 4..MAX_TRACKS {
        let category = categories[i % categories.len()];
        let part = EngineTrack {
            id: i as TrackId + 10,
            patch: sound(category, i % 3, (i % 4) as f32 * 0.25),
            mix: Mix {
                volume: 0.9,
                pan: (i as f32 - 9.5) / 8.0,
                ..Mix::default()
            },
            events: tune(0, 3, |b| 45 + i as u8 + 2 * b as u8, i % 5 == 0),
        };
        song.tracks.push(part);
    }
    let mix = before_the_limiter(&song);
    assert!(rh_lab::peak(&mix) > 1.2, "{}", rh_lab::peak(&mix));
    let worst = left_over(&mix, &sum(&song, &ids(&song)));
    assert!(worst < -100.0, "{worst} dBFS");
}

#[test]
fn tracks_are_equally_long_and_begin_with_the_song() {
    let song = song();
    let frames = track_frames(&song, RATE);
    // 22 beats at 120 bpm less the gap before the last note ends, and eight seconds to ring out.
    let end = (22 * BEAT - 100) as f64 / BEAT as f64 * 0.5 + 8.0;
    assert!((frames as f64 / RATE as f64 - end).abs() < 0.001);
    let late = bounce(&song, 4);
    assert_eq!(late.len(), 2 * frames);
    let enters = 2 * 10 * RATE as usize;
    assert!(
        late[..enters].iter().all(|x| *x == 0.0),
        "silent until then"
    );
    let sounds = late[enters..].iter().position(|x| *x != 0.0).unwrap() / 2;
    assert!(sounds < 48, "{sounds} frames after the beat");
    assert_eq!(late[2 * frames - 2..], [0.0, 0.0], "faded out");
}

#[test]
fn mute_and_solo_count_and_cycle_and_click_do_not() {
    let plain = song();
    let lead = bounce(&plain, 2);
    let mut looped = plain.clone();
    looped.cycle = Cycle {
        on: true,
        start: 0,
        end: 960,
    };
    looped.metronome.on = true;
    assert!(bounce(&looped, 2) == lead);

    let mut muted = plain.clone();
    muted.tracks[2].mix.mute = true;
    let mut soloed = plain.clone();
    for i in [0, 1, 3] {
        soloed.tracks[i].mix.solo = true;
    }
    assert!(
        bounce(&muted, 2) == lead,
        "only its own fader changes a track"
    );
    for song in [muted, soloed] {
        assert!(bounce(&song, 3).iter().all(|x| *x == 0.0));
        let mix = render_project(&song, RATE);
        let worst = left_over(&mix, &sum(&song, &[1, 2, 4]));
        assert!(worst < -100.0, "{worst} dBFS");
    }
}

#[test]
fn it_stops_when_told_to() {
    let mut pieces = 0;
    let whole = render_track(&song(), 1, RATE, |l, _| {
        assert!(l.len() <= 1024);
        pieces += 1;
        pieces < 3
    });
    assert!(!whole);
    assert_eq!(pieces, 3);
}

#[test]
fn nothing_to_play_gives_nothing() {
    for song in [project(vec![]), project(vec![track(1, vec![])])] {
        assert_eq!(track_frames(&song, RATE), 0);
        assert!(bounce(&song, 1).is_empty());
    }
}
