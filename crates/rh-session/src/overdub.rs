//! Putting freshly played notes on a track: a new region on empty ground, otherwise into what is
//! already there.

use crate::regions::*;
use rh_model::*;
use std::ops::Range;

/// A last note that spills this far over a bar line does not claim another bar.
const TAIL: Tick = PPQ / 8;

/// Add notes with absolute starts. Regions are created or extended in whole bars. Loops that the
/// notes land on are written out first, so a fill is not repeated by accident. Muted regions make
/// way; returns true if any did.
///
/// `before` are the ids of notes of the same recording that are on the track already. Their region grows
/// towards the new ones, so that a recording stays in one piece when some of its notes arrive late.
pub fn overdub(
    regions: &mut Vec<Region>,
    mut notes: Vec<Note>,
    bar: Tick,
    name: &str,
    ids: &mut Ids,
    before: &[Range<NoteId>],
) -> bool {
    sort_notes(&mut notes);
    let (Some(first), Some(to)) = (notes.first(), end_bar(&notes, bar)) else {
        return false;
    };
    let from = bar_floor(first.start, bar);
    let in_the_way = regions.iter().any(|r| r.muted && overlaps(r, from, to));
    if in_the_way {
        carve(regions, from, to, ids, |r| r.muted);
    }
    let mut joined = vec![];
    for region in regions.iter_mut().filter(|r| overlaps(r, from, to)) {
        unroll(region, ids);
        joined.push(region.id);
    }

    let mut homeless: Vec<Note> = vec![];
    let mut grow = vec![];
    for note in notes {
        match regions
            .iter()
            .position(|r| overlaps(r, note.start, note.start + 1))
        {
            Some(i) => {
                grow.push((regions[i].id, note.clone()));
                join(&mut regions[i], note);
            }
            None => homeless.push(note),
        }
    }
    for (id, note) in grow {
        extend_over(regions, id, &note, bar);
    }
    while !homeless.is_empty() {
        let gap_end = next_start(regions, homeless[0].start);
        let rest = homeless.split_off(homeless.partition_point(|n| n.start < gap_end));
        fill_gap(regions, homeless, bar, name, ids, (&joined, before));
        homeless = rest;
    }
    in_the_way
}

/// The bar line that closes off `notes`.
pub fn end_bar(notes: &[Note], bar: Tick) -> Option<Tick> {
    let last = notes.iter().map(|n| n.start + n.len).max()?;
    let line = bar_floor(last, bar);
    let only_a_tail = last - line <= TAIL
        && notes
            .iter()
            .filter(|n| n.start + n.len > line)
            .all(|n| line - n.start >= PPQ / 2);
    let end = if only_a_tail && line > 0 {
        line
    } else {
        bar_ceil(last, bar)
    };
    Some(end.min(MAX_TICK))
}

/// Notes are stored as they were before the region's transposition, so they sound as played.
fn join(region: &mut Region, mut note: Note) {
    note.start -= region.start;
    note.key = (note.key as i32 - region.transpose as i32).clamp(0, 127) as u8;
    region.notes.push(note);
    sort_notes(&mut region.notes);
}

/// Let a new note that rings past its region have the free bars it needs.
fn extend_over(regions: &mut [Region], id: RegionId, note: &Note, bar: Tick) {
    let Some(i) = regions.iter().position(|r| r.id == id) else {
        return;
    };
    let limit = regions.get(i + 1).map_or(MAX_TICK, |r| r.start);
    let wanted = end_bar(std::slice::from_ref(note), bar)
        .unwrap_or(0)
        .min(limit);
    let region = &mut regions[i];
    if note.start + note.len > end(region) && wanted > end(region) {
        region.len = wanted - region.start;
        region.content_len = region.len;
    }
}

/// Notes between two regions: grow a neighbour the take already touches, or start a new region.
fn fill_gap(
    regions: &mut Vec<Region>,
    notes: Vec<Note>,
    bar: Tick,
    name: &str,
    ids: &mut Ids,
    (joined, before): (&[RegionId], &[Range<NoteId>]),
) {
    let after = regions.partition_point(|r| r.start <= notes[0].start);
    let gap_start = after.checked_sub(1).map_or(0, |i| end(&regions[i]));
    let gap_end = regions.get(after).map_or(MAX_TICK, |r| r.start);
    let from = bar_floor(notes[0].start, bar).max(gap_start);
    let to = end_bar(&notes, bar)
        .unwrap_or(gap_end)
        .min(gap_end)
        .max(notes[0].start + 1);

    let touches = |i: usize, edge: Tick, at: Tick| joined.contains(&regions[i].id) && edge == at;
    let same_take = |i: usize| {
        let r: &Region = &regions[i];
        let from_before = |n: &Note| before.iter().any(|ids| ids.contains(&n.id));
        !r.muted && r.len == r.content_len && r.notes.iter().any(from_before)
    };
    let home = if after > 0 && (touches(after - 1, gap_start, from) || same_take(after - 1)) {
        let left = &mut regions[after - 1];
        left.len = to - left.start;
        left.content_len = left.len;
        after - 1
    } else if after < regions.len() && (touches(after, gap_end, to) || same_take(after)) {
        move_start(&mut regions[after], from, ids);
        after
    } else {
        regions.insert(after, blank(ids.next(), name, from, to - from));
        after
    };
    for note in notes {
        join(&mut regions[home], note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: Tick = PPQ * 4;

    fn note(id: u32, start: Tick, len: Tick) -> Note {
        Note {
            id,
            start,
            len,
            key: 60,
            vel: 90,
            string: 2,
            bends: vec![],
            expr: vec![],
        }
    }

    fn spans(regions: &[Region]) -> Vec<(Tick, Tick, usize)> {
        regions
            .iter()
            .map(|r| (r.start / BAR, end(r) / BAR, r.notes.len()))
            .collect()
    }

    fn dub(regions: &mut Vec<Region>, notes: Vec<Note>) -> bool {
        let mut next = 1000;
        overdub(regions, notes, BAR, "Take", &mut Ids(&mut next), &[])
    }

    #[test]
    fn late_notes_of_a_recording_find_its_region() {
        let mut take = blank(1, "Take", 2 * BAR, BAR);
        take.notes = vec![note(50, 100, 300)];
        let other = blank(2, "other", 8 * BAR, BAR);
        let late = |start: Tick, ids: Range<NoteId>| {
            let mut regions = vec![take.clone(), other.clone()];
            let next = &mut 1000;
            overdub(
                &mut regions,
                vec![note(90, start, 300)],
                BAR,
                "Take",
                &mut Ids(next),
                &[ids],
            );
            spans(&regions)
        };
        assert_eq!(late(3 * BAR + 10, 40..60), [(2, 4, 2), (8, 9, 0)]);
        assert_eq!(late(5 * BAR + 10, 40..60), [(2, 6, 2), (8, 9, 0)]);
        assert_eq!(late(10, 40..60), [(0, 3, 2), (8, 9, 0)]);
        assert_eq!(
            late(9 * BAR, 40..60).len(),
            3,
            "another region lies between"
        );
        assert_eq!(late(3 * BAR + 10, 60..70).len(), 3, "of another recording");
    }

    #[test]
    fn empty_ground_gets_whole_bars() {
        let mut regions = vec![];
        dub(
            &mut regions,
            vec![note(1, BAR + 500, 200), note(2, 3 * BAR - 100, 400)],
        );
        assert_eq!(spans(&regions), [(1, 4, 2)]);
        assert_eq!(regions[0].notes[0].start, 500);
    }

    #[test]
    fn a_chord_that_rings_a_moment_past_the_bar_line_does_not_add_a_bar() {
        let mut regions = vec![];
        dub(&mut regions, vec![note(1, 0, BAR + 100)]);
        assert_eq!(spans(&regions), [(0, 1, 1)]);
    }

    #[test]
    fn overdub_fills_gaps_by_growing_neighbours() {
        let mut regions = vec![blank(1, "a", 2 * BAR, BAR), blank(2, "b", 5 * BAR, BAR)];
        let notes = (0..8)
            .map(|i| note(10 + i, i as Tick * BAR + 10, 300))
            .collect();
        dub(&mut regions, notes);
        assert_eq!(spans(&regions), [(0, 5, 5), (5, 8, 3)]);
        assert!(regions.iter().all(|r| r.len == r.content_len));
        let starts: Vec<_> = regions
            .iter()
            .flat_map(|r| r.notes.iter().map(|n| r.start + n.start))
            .collect();
        assert_eq!(starts, (0..8).map(|i| i * BAR + 10).collect::<Vec<_>>());
    }

    #[test]
    fn overdub_onto_a_loop_does_not_repeat_the_new_note() {
        let mut region = blank(1, "loop", 0, 4 * BAR);
        region.content_len = BAR;
        region.notes = vec![note(2, 0, 480)];
        let mut regions = vec![region];
        dub(&mut regions, vec![note(9, BAR + 960, 480)]);
        assert_eq!(spans(&regions), [(0, 4, 5)]);
    }

    #[test]
    fn transposed_regions_store_what_was_played() {
        let mut region = blank(1, "up", 0, BAR);
        region.transpose = 5;
        let mut regions = vec![region];
        dub(&mut regions, vec![note(9, 0, 480)]);
        assert_eq!(regions[0].notes[0].key, 55);
    }

    #[test]
    fn muted_regions_make_way() {
        let mut region = blank(1, "old", 0, 4 * BAR);
        region.muted = true;
        let mut regions = vec![region];
        assert!(dub(&mut regions, vec![note(9, BAR, 480)]));
        assert_eq!(spans(&regions), [(0, 1, 0), (1, 2, 1), (2, 4, 0)]);
        assert!(!regions[1].muted);
    }
}
