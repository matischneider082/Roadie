//! Region surgery on one track: cutting, splitting, unrolling loops, making room.
//!
//! Everything here keeps a track's regions sorted by start and never overlapping, and changes what
//! is heard only where asked to.

use rh_model::*;
use std::collections::HashSet;

/// Nothing shorter than this is created on purpose; cuts that leave less remove the sliver.
pub const MIN_REGION: Tick = PPQ / 16;
/// The end of time: two thousand 4/4 bars, more than two hours at 60 bpm.
pub const MAX_TICK: Tick = PPQ * 4 * 2000;

/// Hands out a project's unique ids.
pub struct Ids<'a>(pub &'a mut u32);

impl Ids<'_> {
    pub fn next(&mut self) -> u32 {
        let id = *self.0;
        *self.0 += 1;
        id
    }

    pub fn renew(&mut self, region: &mut Region) {
        region.id = self.next();
        for note in &mut region.notes {
            note.id = self.next();
        }
    }
}

pub fn end(region: &Region) -> Tick {
    region.start + region.len
}

pub fn overlaps(region: &Region, from: Tick, to: Tick) -> bool {
    region.start < to && end(region) > from
}

pub fn bar_floor(tick: Tick, bar: Tick) -> Tick {
    tick.div_euclid(bar) * bar
}

pub fn bar_ceil(tick: Tick, bar: Tick) -> Tick {
    bar_floor(tick + bar - 1, bar)
}

pub fn sort_notes(notes: &mut [Note]) {
    notes.sort_by_key(|n| (n.start, n.key, n.id));
}

/// Most that is written out of one loop, in notes and in points of their bends. A loop with more than
/// this could not be played to its end anyway; see `compile.rs`.
pub const MAX_WRITTEN: (usize, usize) = (120_000, 600_000);

/// An empty region that loops nothing.
pub fn blank(id: RegionId, name: &str, start: Tick, len: Tick) -> Region {
    Region {
        id,
        start,
        len,
        content_len: len,
        name: name.into(),
        muted: false,
        quantize: Quantize::default(),
        transpose: 0,
        notes: vec![],
    }
}

/// Insert in order. The caller has made room.
pub fn insert(regions: &mut Vec<Region>, region: Region) {
    let at = regions.partition_point(|r| r.start < region.start);
    regions.insert(at, region);
}

/// Where the free space after `tick` ends.
pub fn next_start(regions: &[Region], tick: Tick) -> Tick {
    regions
        .iter()
        .map(|r| r.start)
        .find(|s| *s >= tick)
        .unwrap_or(MAX_TICK)
}

/// Empty `from..to` by trimming, splitting or removing the regions that `touch` accepts.
pub fn carve(
    regions: &mut Vec<Region>,
    from: Tick,
    to: Tick,
    ids: &mut Ids,
    touch: impl Fn(&Region) -> bool,
) {
    let old = std::mem::take(regions);
    for region in old {
        if !overlaps(&region, from, to) || !touch(&region) {
            regions.push(region);
            continue;
        }
        let (left, right) = without(region, from, to, ids);
        regions.extend(left.into_iter().chain(right));
    }
}

/// What is left of a region on either side of `from..to`, which it overlaps.
pub fn without(
    mut region: Region,
    from: Tick,
    to: Tick,
    ids: &mut Ids,
) -> (Option<Region>, Option<Region>) {
    let (start, stop) = (region.start, end(&region));
    match (from - start >= MIN_REGION, stop - to >= MIN_REGION) {
        (true, true) => {
            let right = split(&mut region, to - start, ids);
            region.len = from - start;
            (Some(region), Some(right))
        }
        (true, false) => {
            // What is hidden stays reachable by dragging the edge back out.
            region.len = from - start;
            (Some(region), None)
        }
        (false, true) => {
            cut_start(&mut region, to - start, ids);
            (None, Some(region))
        }
        (false, false) => (None, None),
    }
}

/// Cut a region in two, `at` ticks from its start. Returns the right half; loops keep sounding
/// exactly as before on both sides.
pub fn split(region: &mut Region, at: Tick, ids: &mut Ids) -> Region {
    let mut right = region.clone();
    cut_start(&mut right, at, ids);
    if at < region.content_len {
        region.notes.retain(|n| n.start < at);
        region.content_len = at;
    }
    region.len = at;
    right.id = ids.next();
    let left: HashSet<NoteId> = region.notes.iter().map(|n| n.id).collect();
    for note in right.notes.iter_mut().filter(|n| left.contains(&n.id)) {
        note.id = ids.next();
    }
    right
}

/// Remove the first `by` ticks of a region. The rest does not move or change its sound.
pub fn cut_start(region: &mut Region, by: Tick, ids: &mut Ids) {
    let content = region.content_len;
    let phase = by % content;
    let rest = region.len - by;
    if phase == 0 {
        // Whole repeats went; the loop starts over as it did.
    } else if rest <= content - phase {
        region.notes.retain(|n| n.start >= phase);
        region.notes.iter_mut().for_each(|n| n.start -= phase);
        region.content_len -= phase;
    } else if region
        .notes
        .iter()
        .any(|n| n.start < phase && n.start + n.len > phase)
    {
        // A note rings across the cut, which no single loop can express.
        unroll(region, ids);
        region.notes.retain(|n| n.start >= by);
        region.notes.iter_mut().for_each(|n| n.start -= by);
        region.content_len = rest;
    } else {
        for note in &mut region.notes {
            note.len = note.len.min(content - note.start);
            note.start = (note.start - phase).rem_euclid(content);
        }
        sort_notes(&mut region.notes);
    }
    region.start += by;
    region.len = rest;
}

/// Write out every repeat of a loop, and forget content hidden past the right edge, so that the
/// content is exactly what is on the timeline. Of a loop that would come to an absurd number of
/// notes only the beginning is kept, with straight notes where the bends become too many.
pub fn unroll(region: &mut Region, ids: &mut Ids) {
    let content = region.content_len;
    if region.len > content {
        let once = std::mem::take(&mut region.notes);
        let (most_notes, most_points) = MAX_WRITTEN;
        let mut points = 0;
        for (repeat, from) in (0..region.len).step_by(content as usize).enumerate() {
            if repeat > 0 && region.notes.len() + once.len() > most_notes {
                break;
            }
            for note in once.iter().filter(|n| from + n.start < region.len) {
                points += note.bends.len() + note.expr.len();
                let lines = |line: &Vec<Point>| match repeat {
                    1.. if points > most_points => vec![],
                    _ => line.clone(),
                };
                region.notes.push(Note {
                    id: if repeat == 0 { note.id } else { ids.next() },
                    start: from + note.start,
                    len: note.len.min(content - note.start),
                    bends: lines(&note.bends),
                    expr: lines(&note.expr),
                    ..*note
                });
            }
        }
    } else {
        region.notes.retain(|n| n.start < region.len);
    }
    region.content_len = region.len;
}

/// Move the left edge: right drops what it passes, left adds silence.
pub fn move_start(region: &mut Region, start: Tick, ids: &mut Ids) {
    let by = start - region.start;
    if by > 0 {
        cut_start(region, by, ids);
    } else if by < 0 {
        if region.len > region.content_len {
            unroll(region, ids);
        }
        region.notes.iter_mut().for_each(|n| n.start -= by);
        region.start += by;
        region.len -= by;
        region.content_len -= by;
    }
}
