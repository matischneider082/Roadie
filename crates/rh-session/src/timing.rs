//! "Fix my timing": find out in which rhythm somebody played, and pull their notes toward it.
//!
//! Only [`Region::quantize`] is set, which is applied while the song plays. The notes stay as they were played,
//! so the timing can be loosened, or brought back altogether, at any time.
//!
//! How a rhythm is found: each grid is laid over the song, and the notes tell how far they are from its lines. A
//! fine grid always has a line close by, so what counts is the distance compared with that between two lines.

use crate::{
    compile::nearest_line,
    notes::{chord_starts, heard},
    regions::end,
};
use rh_model::*;

/// Quarters, eighths, triplets, sixteenths, and triplets of those.
const GRIDS: [Tick; 5] = [PPQ, PPQ / 2, PPQ / 3, PPQ / 4, PPQ / 6];
/// These can be swung.
const SWUNG: [Tick; 2] = [PPQ / 2, PPQ / 4];
/// Nobody is closer to the beat than this, so notes that are written by hand do not make a fine grid look better.
const STEADY_SECS: f64 = 0.008;
/// Swing explains more by itself, so it has to be this much better than none.
const SWING_COSTS: f64 = 1.15;
/// A note this far from every line was meant for a line that this grid does not have.
const STRAY_SECS: f64 = 0.09;
const STRAY: f64 = 0.2;
/// Notes that fall anywhere are 0.29 of the way between two lines from the nearest, on average. With only a few notes
/// that can also happen by chance.
const LOOSE: f64 = 0.2;
const LOOSE_FEW: f64 = 0.15;
const FEW: usize = 16;
/// Fewer chords than this are no rhythm.
const LEAST: usize = 4;
/// From here on a region is judged by itself, not with the rest of its track.
const ENOUGH: usize = 12;

/// What [`Action::FixTiming`] does to a track.
#[derive(Clone, Debug, PartialEq)]
pub struct Timing {
    pub changes: Vec<(RegionId, Quantize)>,
    /// Regions in which no rhythm was found. They stay as they are.
    pub unclear: usize,
    /// How far the notes are from the rhythm on average, in milliseconds: as played, and as they will be heard.
    pub before_ms: f64,
    pub after_ms: f64,
}

/// Find the rhythm of a track, or of one region of it. `None` when there is nothing to change.
pub fn find_timing(
    track: &Track,
    region: Option<RegionId>,
    tempo: f32,
    strength: f32,
) -> Option<Timing> {
    let meant: Vec<&Region> = track
        .regions
        .iter()
        .filter(|r| region.map_or(!r.muted, |id| r.id == id))
        .collect();
    if strength <= 0.0 {
        return as_played(&meant);
    }
    let ticks = |secs| secs_to_ticks(secs, tempo);
    // A short region has too little to tell, so the others on its track help.
    let together: Vec<Tick> = meant.iter().flat_map(|r| played(r, tempo)).collect();
    let usual = rhythm(&together, ticks(STEADY_SECS), ticks(STRAY_SECS));
    let mut found = Timing {
        changes: vec![],
        unclear: 0,
        before_ms: 0.0,
        after_ms: 0.0,
    };
    let (mut before, mut after) = (vec![], vec![]);
    for region in meant {
        let own = played(region, tempo);
        if own.is_empty() {
            continue;
        }
        let rhythm = match own.len() {
            ENOUGH.. => rhythm(&own, ticks(STEADY_SECS), ticks(STRAY_SECS)),
            _ => usual,
        };
        let Some(rhythm) = rhythm else {
            found.unclear += 1;
            continue;
        };
        let quantize = Quantize { strength, ..rhythm };
        before.extend(own.iter().map(|at| off(*at, &quantize)));
        after.extend(as_heard(track, region, quantize, tempo));
        found.changes.push((region.id, quantize));
    }
    let ms = |off: &[f64]| {
        let average = off.iter().sum::<f64>() / off.len().max(1) as f64;
        average * 60_000.0 / f64::from(tempo) / PPQ as f64
    };
    (found.before_ms, found.after_ms) = (ms(&before), ms(&after));
    (!found.changes.is_empty()).then_some(found)
}

/// The way back: nothing is pulled anywhere.
fn as_played(regions: &[&Region]) -> Option<Timing> {
    let changes: Vec<_> = regions
        .iter()
        .filter(|r| r.quantize.grid > 0)
        .map(|r| {
            (
                r.id,
                Quantize {
                    grid: 0,
                    ..r.quantize
                },
            )
        })
        .collect();
    (!changes.is_empty()).then_some(Timing {
        changes,
        unclear: 0,
        before_ms: 0.0,
        after_ms: 0.0,
    })
}

/// When the chords of a region were played, in the time of the song. What is hidden behind its edge does not count.
fn played(region: &Region, tempo: f32) -> Vec<Tick> {
    let stop = region.len.min(region.content_len);
    chord_starts(&region.notes, tempo)
        .into_iter()
        .filter(|at| *at < stop)
        .map(|at| region.start + at)
        .collect()
}

/// How far the chords of a region are from the lines once this is applied to it.
fn as_heard(track: &Track, region: &Region, quantize: Quantize, tempo: f32) -> Vec<f64> {
    let mut alone = track.clone();
    alone.regions = vec![Region {
        quantize,
        muted: false,
        // Each repeat is as far off as the first.
        len: region.len.min(region.content_len),
        ..region.clone()
    }];
    let mut chords: Vec<Tick> = heard(&alone, tempo, region.start, end(region))
        .iter()
        .map(|n| n.chord)
        .collect();
    chords.dedup();
    chords.iter().map(|at| off(*at, &quantize)).collect()
}

fn off(at: Tick, grid: &Quantize) -> f64 {
    (at - nearest_line(at, grid)).abs() as f64
}

/// The coarsest grid that explains when these were played. All times are in ticks.
fn rhythm(chords: &[Tick], steady: f64, stray: f64) -> Option<Quantize> {
    if chords.len() < LEAST {
        return None;
    }
    let straight = GRIDS.map(|grid| (grid, 0.0));
    let swung = SWUNG
        .iter()
        .flat_map(|grid| (4..=20).map(move |s| (*grid, s as f32 / 20.0)));
    let mut best: Option<(f64, f64, Quantize)> = None;
    for (grid, swing) in straight.into_iter().chain(swung) {
        let q = Quantize {
            grid,
            swing,
            strength: 1.0,
        };
        let offs: Vec<f64> = chords.iter().map(|at| off(*at, &q)).collect();
        let farthest = offs.iter().copied().fold(0.0, f64::max);
        if farthest > stray.max(grid as f64 * STRAY) {
            continue;
        }
        let square = offs.iter().map(|o| o * o).sum::<f64>() / offs.len() as f64;
        let share = square.sqrt() / grid as f64;
        let cost = square.sqrt().max(steady) / grid as f64;
        let cost = if swing > 0.0 {
            cost * SWING_COSTS
        } else {
            cost
        };
        if best.as_ref().is_none_or(|b| cost < b.0) {
            best = Some((cost, share, q));
        }
    }
    let most = if chords.len() < FEW { LOOSE_FEW } else { LOOSE };
    best.filter(|b| b.1 <= most).map(|b| b.2)
}
