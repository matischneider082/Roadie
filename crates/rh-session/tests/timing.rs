//! "Fix my timing": the rhythm is found, not asked for, and what was played is never lost.

mod common;

use common::{Rng, BAR};
use rh_model::*;
use rh_session::{find_timing, heard, Session};

const EIGHTH: Tick = PPQ / 2;
const TEMPO: f32 = 100.0;

/// A song at 100 bpm with one block, played at these places.
fn played(preset: &str, places: &[Tick]) -> (Session, TrackId, RegionId) {
    let mut s = Session::new();
    s.dispatch(Action::SetTempo { bpm: TEMPO });
    let track = s.view().project.tracks[0].id;
    s.dispatch(Action::SetPreset {
        track,
        preset: preset.into(),
    });
    s.dispatch(Action::AddRegion {
        track,
        start: 0,
        len: 4 * BAR,
    });
    let region = s.view().project.tracks[0].regions[0].id;
    for start in places {
        let note = NewNote {
            key: 60,
            vel: 100,
            start: *start,
            len: 60,
            string: 0,
        };
        s.dispatch(Action::AddNote { region, note });
    }
    (s, track, region)
}

/// Eighths over four bars, each up to `loose` ticks early or late. Every second one waits by `late`.
fn eighths(loose: i64, late: Tick) -> Vec<Tick> {
    let mut rng = Rng(7);
    (0..32)
        .map(|i| {
            let place = i * EIGHTH + if i % 2 == 1 { late } else { 0 };
            (place + rng.range(-loose, loose + 1)).max(0)
        })
        .collect()
}

fn fix(s: &mut Session, track: TrackId, strength: f32) {
    s.dispatch(Action::FixTiming {
        track,
        region: None,
        strength,
    });
}

fn grid_of(s: &Session) -> Quantize {
    s.view().project.tracks[0].regions[0].quantize
}

fn starts(s: &Session) -> Vec<Tick> {
    heard(&s.view().project.tracks[0], TEMPO, 0, 8 * BAR)
        .iter()
        .map(|n| n.start)
        .collect()
}

#[test]
fn it_finds_the_rhythm_somebody_played_in() {
    let mut rng = Rng(3);
    let mut loosely = |grid: Tick, count: i64| -> Vec<Tick> {
        (0..count)
            .map(|i| (i * grid + rng.range(-45, 46)).max(0))
            .collect()
    };
    for (name, places, grid) in [
        ("quarters", loosely(960, 16), 960),
        ("eighths", loosely(480, 32), 480),
        ("triplets", loosely(320, 48), 320),
        ("sixteenths", loosely(240, 64), 240),
    ] {
        let (mut s, track, _) = played("velvet-room", &places);
        fix(&mut s, track, 1.0);
        assert_eq!(grid_of(&s).grid, grid, "{name}");
        assert_eq!(grid_of(&s).swing, 0.0, "{name}");
    }
}

#[test]
fn a_shuffle_stays_a_shuffle() {
    // Full triplet swing is a third of an eighth late.
    let (mut s, track, _) = played("velvet-room", &eighths(30, EIGHTH / 3));
    fix(&mut s, track, 1.0);
    let found = grid_of(&s);
    assert_eq!(found.grid, EIGHTH);
    assert!((0.8..=1.0).contains(&found.swing), "{}", found.swing);
}

#[test]
fn a_few_quick_notes_among_slow_ones_are_not_dragged_onto_the_beat() {
    let mut places: Vec<Tick> = (0..16).map(|i| i * PPQ + (i % 3) * 12).collect();
    places.extend([5 * PPQ + EIGHTH + 10, 11 * PPQ + EIGHTH - 14]);
    places.sort_unstable();
    let (mut s, track, _) = played("velvet-room", &places);
    fix(&mut s, track, 1.0);
    assert_eq!(starts(&s)[6], 5 * PPQ + EIGHTH);
}

#[test]
fn what_was_played_is_kept_and_comes_back() {
    let places = eighths(50, 0);
    let (mut s, track, region) = played("velvet-room", &places);
    let as_played = s.view().project.tracks[0].regions[0].notes.clone();
    let song = s.to_json();

    fix(&mut s, track, 0.8);
    assert_ne!(starts(&s), places);
    assert_eq!(s.view().project.tracks[0].regions[0].notes, as_played);

    // A file keeps both: how it was played, and how it is heard.
    let mut again = Session::new();
    again.dispatch(Action::LoadProject { json: s.to_json() });
    assert_eq!(starts(&again), starts(&s));
    let track_again = again.view().project.tracks[0].id;
    fix(&mut again, track_again, 0.0);
    assert_eq!(starts(&again), places);

    // One step back for the whole of it.
    s.dispatch(Action::Undo);
    assert_eq!(s.to_json(), song);
    // Only this block.
    s.dispatch(Action::FixTiming {
        track,
        region: Some(region),
        strength: 1.0,
    });
    assert!(starts(&s).iter().all(|at| at % EIGHTH == 0));
}

#[test]
fn it_changes_nothing_when_there_is_no_rhythm_to_find() {
    let mut rng = Rng(11);
    let mut anywhere: Vec<Tick> = (0..40).map(|_| rng.range(0, 4 * BAR - 100)).collect();
    anywhere.sort_unstable();
    for places in [anywhere, vec![10, 700]] {
        let (mut s, track, _) = played("velvet-room", &places);
        let before = s.to_json();
        fix(&mut s, track, 1.0);
        assert_eq!(s.to_json(), before);
        assert!(s.view().notice.is_some());
    }
}

#[test]
fn the_report_is_what_is_heard() {
    let (mut s, track, _) = played("velvet-room", &eighths(50, 0));
    let project = &s.view().project;
    let found = find_timing(&project.tracks[0], None, TEMPO, 0.8).unwrap();
    assert_eq!((found.changes.len(), found.unclear), (1, 0));
    assert!(found.before_ms > 8.0 && found.after_ms < 0.3 * found.before_ms);
    fix(&mut s, track, 0.8);
    assert!((average_ms(&starts(&s)) - found.after_ms).abs() < 0.2);
}

fn average_ms(starts: &[Tick]) -> f64 {
    let ms = 60_000.0 / f64::from(TEMPO) / PPQ as f64;
    let off = |at: &Tick| (at - (at + EIGHTH / 2) / EIGHTH * EIGHTH).abs() as f64 * ms;
    starts.iter().map(off).sum::<f64>() / starts.len() as f64
}

/// The song through the real engine, and where in it something is struck, in seconds.
fn strikes(s: &Session) -> Vec<f64> {
    const RATE: usize = 48_000;
    let Some(EngineCmd::Load { project }) = s.full_sync().into_iter().next() else {
        panic!("no song");
    };
    let sound = rh_engine::render_project(&project, RATE as f32);
    // Speakers get it a millisecond later than a file has it, because the limiter looks ahead. How many strikes
    // are found below depends on where the pieces begin, so listen to it like that.
    let mut left = vec![0.0; RATE / 1000];
    left.extend(sound.iter().step_by(2));
    // How loud each two milliseconds are; a strike is where that jumps.
    let hop = RATE / 500;
    let loud: Vec<f32> = left
        .chunks(hop)
        .map(|c| c.iter().map(|x| x * x).sum::<f32>())
        .collect();
    let most = loud.iter().copied().fold(0.0, f32::max);
    let mut out: Vec<f64> = vec![];
    for i in 4..loud.len() {
        let quiet = loud[i - 4..i].iter().copied().fold(0.0, f32::max);
        let at = i as f64 / 500.0;
        if loud[i] > most * 0.02 && loud[i] > 6.0 * quiet && out.last().is_none_or(|l| at - l > 0.1)
        {
            out.push(at);
        }
    }
    out
}

#[test]
fn the_sound_that_comes_out_is_on_time() {
    let (mut s, track, _) = played("velvet-room", &eighths(60, 0));
    let off = |strikes: &[f64]| {
        let eighth = 60.0 / f64::from(TEMPO) / 2.0;
        // Every sound takes a moment to speak, the same one each time.
        let late: Vec<f64> = strikes
            .iter()
            .map(|t| t - (t / eighth).round() * eighth)
            .collect();
        let usual = late.iter().sum::<f64>() / late.len() as f64;
        late.iter().map(|l| (l - usual).abs()).sum::<f64>() / late.len() as f64 * 1000.0
    };
    let before = strikes(&s);
    fix(&mut s, track, 1.0);
    let after = strikes(&s);
    println!(
        "{} and {} strikes, off by {:.1} and {:.1} ms",
        before.len(),
        after.len(),
        off(&before),
        off(&after)
    );
    assert!(before.len() >= 28 && after.len() >= 28);
    assert!(off(&before) > 12.0 && off(&after) < 3.0);
}

/// Tidy timing in Arrange shows a found rhythm before anybody decides, among others they try.
#[test]
fn finding_the_rhythm_of_one_block_is_a_part_of_trying_things_out() {
    let (mut s, track, region) = played("velvet-room", &eighths(40, 0));
    s.dispatch(Action::EndGesture);
    let (before, label) = (s.view().project.clone(), s.view().undo_label.clone());
    let initial = grid_of(&s);
    let find = Action::FixTiming {
        track,
        region: Some(region),
        strength: 0.8,
    };
    let coarse = Quantize {
        grid: PPQ,
        ..initial
    };

    // Cancelled: as if nothing had happened.
    s.dispatch(Action::QuantizeRegion {
        region,
        quantize: coarse,
    });
    s.dispatch(find.clone());
    assert_eq!(grid_of(&s).grid, EIGHTH);
    s.dispatch(Action::QuantizeRegion {
        region,
        quantize: initial,
    });
    s.dispatch(Action::EndGesture);
    assert_eq!(s.view().project, before);
    assert_eq!(s.view().undo_label, label);

    // Kept: one step, also when the song was played in between to hear it.
    s.dispatch(find);
    s.dispatch(Action::PlayStop);
    s.dispatch(Action::PlayStop);
    let quantize = Quantize {
        strength: 1.0,
        ..grid_of(&s)
    };
    s.dispatch(Action::QuantizeRegion { region, quantize });
    s.dispatch(Action::EndGesture);
    assert_ne!(s.view().project, before);
    s.dispatch(Action::Undo);
    assert_eq!(s.view().project, before);
}
