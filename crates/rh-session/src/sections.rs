//! Verse, chorus and so on: marks in time, and what happens to the time between them.
//!
//! ```text
//!           Verse            Chorus           Ending
//! drums  [----------------------------------------]     one region through all of them
//! bass   [-------------][ ---------------]              the chorus begins with a chord a hair early
//!                      ^ cut here          ^ and here
//! ```
//!
//! A section is a slice of time on every track, and not the regions it touches. So whatever is done to one cuts the
//! regions that cross its edges. A note that rings over a cut ends there. One that is heard a hair before the edge
//! and rings over it was meant for the first beat, so the cut goes just before it: the cut gives way and never the
//! note. Apart from that, everything on either side of a cut sounds as it did. Where the cut has gone a hair before
//! the edge, what comes to lie before it may still have short notes in that hair. They go on in the later region.
//!
//! Regions replace what they land on. Sections make room, and close the gap when they go.

use crate::{
    chosen::{both, Clip, Lane, Losses, TOO_LONG},
    compile, curve,
    edit::{done, merging, Done, Outcome, Refusal},
    history::MergeKey,
    memory::EARLY,
    notes::first_time,
    regions::*,
    repair,
};
use rh_model::*;
use std::collections::{HashMap, HashSet};

const TOO_MUCH_TO_COPY: &str =
    "This section has more notes than a song can hold, so it was not copied.";

// ---------------------------------------------------------------- marks

/// Where the last bar begins that ends before time does.
fn last_bar(bar: Tick) -> Tick {
    bar_floor(MAX_TICK - bar, bar)
}

/// The marks as they are read, each on the bar line nearest to it. A new time signature moves nothing, but two marks
/// can come to one bar line by it. Then the later one counts.
fn marks(p: &Project) -> Vec<Section> {
    let bar = p.time_sig.bar_ticks();
    let mut marks: Vec<Section> = vec![];
    for mark in &p.sections {
        let start = bar_floor(mark.start + bar / 2, bar).min(last_bar(bar));
        marks.pop_if(|before| before.start == start);
        marks.push(Section {
            start,
            ..mark.clone()
        });
    }
    marks
}

/// Every mark with the bar line where the next one takes over, or where the music ends.
pub fn spans(p: &Project) -> Vec<SectionSpan> {
    let bar = p.time_sig.bar_ticks();
    let marks = marks(p);
    let regions = p.tracks.iter().filter_map(|t| t.regions.last());
    let music = bar_ceil(regions.map(end).max().unwrap_or(0), bar);
    let ends = marks.iter().skip(1).map(|m| m.start).chain([music]);
    let spans = marks.iter().zip(ends).map(|(mark, end)| SectionSpan {
        id: mark.id,
        name: mark.name.clone(),
        start: mark.start,
        end: end.max(mark.start + bar),
    });
    spans.collect()
}

fn find(p: &Project, id: SectionId) -> Option<SectionSpan> {
    spans(p).into_iter().find(|s| s.id == id)
}

/// Write the marks back. "No section from here" says nothing where none goes on anyway.
fn set(p: &mut Project, mut marks: Vec<Section>) -> Result<(), Refusal> {
    let mut goes_on = false;
    marks.retain(|m| {
        let says_something = goes_on || !m.name.is_empty();
        goes_on = !m.name.is_empty();
        says_something
    });
    if marks.len() > MAX_SECTIONS {
        return Err(Refusal::Because(format!(
            "A song can hold {MAX_SECTIONS} sections. Remove one to make room."
        )));
    }
    p.sections = marks;
    Ok(())
}

/// A section begins at the start of the bar that `at` is in. Without a name it only ends the one before.
pub fn add(p: &mut Project, at: Tick, name: &str) -> Outcome {
    let bar = p.time_sig.bar_ticks();
    let start = bar_floor(at.clamp(0, MAX_TICK), bar).min(last_bar(bar));
    let name = repair::name(name, "");
    let ends = name.is_empty();
    let mut marks = marks(p);
    let next = marks.partition_point(|m| m.start < start);
    let label = match marks.get_mut(next).filter(|m| m.start == start) {
        Some(mark) if mark.name == name => return Err(Refusal::Ignored),
        Some(mark) => {
            mark.name = name;
            "Rename section"
        }
        None => {
            let before = next.checked_sub(1).map(|i| &marks[i]);
            if ends && before.is_none_or(|m| m.name.is_empty()) {
                return Err(Refusal::Ignored);
            }
            let id = Ids(&mut p.next_id).next();
            marks.insert(next, Section { id, start, name });
            "Add section"
        }
    };
    set(p, marks)?;
    done(if ends { "End section" } else { label })
}

pub fn rename(p: &mut Project, id: SectionId, name: &str) -> Outcome {
    let name = repair::name(name, "");
    let mark = p.sections.iter_mut().find(|m| m.id == id);
    let mark = mark.filter(|_| !name.is_empty()).ok_or(Refusal::Ignored)?;
    mark.name = name;
    merging("Rename section", MergeKey::SectionName(id))
}

/// Move a mark, and none of the music. It stays between its neighbours.
pub fn move_start(p: &mut Project, id: SectionId, start: Tick) -> Outcome {
    let bar = p.time_sig.bar_ticks();
    let mut marks = marks(p);
    let i = marks.iter().position(|m| m.id == id);
    let i = i.ok_or(Refusal::Ignored)?;
    let first = i.checked_sub(1).map_or(0, |i| marks[i].start + bar);
    let last = marks.get(i + 1).map_or(last_bar(bar), |m| m.start - bar);
    let nearest = bar_floor(start.clamp(0, MAX_TICK) + bar / 2, bar);
    let start = nearest.clamp(first, last);
    if start != marks[i].start {
        marks[i].start = start;
        set(p, marks)?;
    }
    merging("Move section", MergeKey::SectionStart(id))
}

/// Take away a mark, and none of the music.
pub fn remove(p: &mut Project, id: SectionId) -> Outcome {
    let mut marks = marks(p);
    let all = marks.len();
    marks.retain(|m| m.id != id);
    if marks.len() == all {
        return Err(Refusal::Ignored);
    }
    set(p, marks)?;
    done("Remove section name")
}

// ---------------------------------------------------------------- whole sections

/// What a section holds. The song stays as it is.
pub fn copy(p: &Project, id: SectionId) -> Result<Clip, Refusal> {
    let SectionSpan {
        name, start, end, ..
    } = find(p, id).ok_or(Refusal::Ignored)?;
    // Nobody will see these ids: whatever is pasted gets new ones.
    let mut next_id = p.next_id;
    let mut ids = Ids(&mut next_id);
    let mut losses = Losses::default();
    let lanes = p.tracks.iter().filter_map(|track| {
        let near = track.regions.iter().filter(|r| overlaps(r, start, end));
        let (_, rest) = part(near.cloned().collect(), start, &mut losses, &mut ids);
        let (inside, _) = part(rest, end, &mut losses, &mut ids);
        (!inside.is_empty()).then(|| Lane::new(track, inside))
    });
    let lanes = lanes.collect();
    if losses.is_too_much() {
        return Err(Refusal::Because(TOO_MUCH_TO_COPY.into()));
    }
    Ok(Clip {
        start,
        len: end - start,
        lanes,
        section: Some(name),
    })
}

/// `at` is a bar line. Everything from there on moves later.
pub fn paste(p: &mut Project, clip: &Clip, at: Tick) -> Outcome {
    let bar = p.time_sig.bar_ticks();
    let (lanes, left_out) = clip.at_home(p)?;
    let (by, len) = (at - clip.start, clip.whole_bars(bar));
    let music = p.tracks.iter().filter_map(|t| t.regions.last()).map(end);
    if music.fold(at, Tick::max) + len > MAX_TICK {
        return Err(Refusal::Because(TOO_LONG.into()));
    }
    // Whatever is going on here goes on after it.
    let around = spans(p).into_iter().find(|s| s.start < at && at < s.end);
    let rest = around.map_or(String::new(), |s| s.name);
    let mut losses = Losses::default();
    let mut ids = Ids(&mut p.next_id);
    for (track, lane) in p.tracks.iter_mut().zip(lanes) {
        let (before, after) = part(
            std::mem::take(&mut track.regions),
            at,
            &mut losses,
            &mut ids,
        );
        let mut copies = moved(lane, by, &mut losses, &mut ids);
        copies.iter_mut().for_each(|r| ids.renew(r));
        let after = moved(after, len, &mut losses, &mut ids);
        track.regions = in_a_row([before, copies, after], &mut losses, &mut ids);
    }
    losses.within_reason()?;
    let Cycle { on, start, end } = p.cycle;
    let cycle = Cycle {
        on,
        start: if start >= at { start + len } else { start },
        end: if end > at { end + len } else { end },
    };
    p.cycle = repair::cycle(cycle, bar);
    let name = clip.section.clone().unwrap_or_default();
    let id = paste_mark(p, [name, rest], at, len)?;
    // A copy of time that no section goes on in may have no mark of its own.
    let made = p.sections.iter().any(|m| m.id == id);
    Ok(Done {
        label: "Paste section",
        made: made.then_some(Chosen::Section { id }),
        notice: both(left_out, losses.notice()),
        moves_time: true,
        ..Done::default()
    })
}

/// The mark of a section that was put in at `at`, and those of the others now that they are somewhere else. The
/// names are that of the section and that of what it was put into.
fn paste_mark(
    p: &mut Project,
    [name, rest]: [String; 2],
    at: Tick,
    len: Tick,
) -> Result<SectionId, Refusal> {
    let bar = p.time_sig.bar_ticks();
    let mut marks = marks(p);
    let next = marks.partition_point(|m| m.start < at);
    marks[next..].iter_mut().for_each(|m| m.start += len);
    if marks.last().is_some_and(|m| m.start > last_bar(bar)) {
        return Err(Refusal::Because(TOO_LONG.into()));
    }
    let mut ids = Ids(&mut p.next_id);
    let (id, id_of_rest) = (ids.next(), ids.next());
    marks.insert(
        next,
        Section {
            id,
            start: at,
            name,
        },
    );
    p.sections = marks;
    // It is as long as it was, whatever comes after it.
    let span = find(p, id).ok_or(Refusal::Ignored)?;
    if span.end != at + len && at + len <= last_bar(bar) {
        let mark = Section {
            id: id_of_rest,
            start: at + len,
            name: rest,
        };
        p.sections.insert(next + 1, mark);
    }
    let marks = std::mem::take(&mut p.sections);
    set(p, marks)?;
    Ok(id)
}

pub fn duplicate(p: &mut Project, id: SectionId) -> Outcome {
    let clip = copy(p, id)?;
    let done = paste(p, &clip, clip.start + clip.len)?;
    Ok(Done {
        label: "Duplicate section",
        ..done
    })
}

/// The section goes, and its time with it. `cut` if it was copied before.
pub fn delete(p: &mut Project, id: SectionId, cut: bool) -> Outcome {
    let SectionSpan { start, end, .. } = find(p, id).ok_or(Refusal::Ignored)?;
    let len = end - start;
    let mut losses = Losses::default();
    let mut ids = Ids(&mut p.next_id);
    for track in &mut p.tracks {
        let (before, rest) = part(
            std::mem::take(&mut track.regions),
            start,
            &mut losses,
            &mut ids,
        );
        let (_, after) = part(rest, end, &mut losses, &mut ids);
        let after = moved(after, -len, &mut losses, &mut ids);
        track.regions = in_a_row([before, after], &mut losses, &mut ids);
    }
    losses.within_reason()?;
    let closed = |tick: Tick| {
        if tick >= end {
            tick - len
        } else {
            tick.min(start)
        }
    };
    let cycle = Cycle {
        on: p.cycle.on,
        start: closed(p.cycle.start),
        end: closed(p.cycle.end),
    };
    p.cycle = repair::cycle(cycle, p.time_sig.bar_ticks());
    let mut marks = marks(p);
    marks.retain(|m| m.id != id);
    let later = marks.iter_mut().filter(|m| m.start >= end);
    later.for_each(|m| m.start -= len);
    set(p, marks)?;
    Ok(Done {
        label: if cut { "Cut section" } else { "Delete section" },
        notice: losses.notice(),
        moves_time: true,
        ..Done::default()
    })
}

// ---------------------------------------------------------------- cutting

/// The regions of a track before and after a bar line.
fn part(
    regions: Vec<Region>,
    edge: Tick,
    losses: &mut Losses,
    ids: &mut Ids,
) -> (Vec<Region>, Vec<Region>) {
    let (mut before, mut after) = (vec![], vec![]);
    for region in regions {
        if end(&region) <= edge {
            before.push(region);
        } else if region.start >= edge {
            after.push(region);
        } else {
            let (left, right) = cut(region, edge, losses, ids);
            before.extend(left);
            after.extend(right);
        }
    }
    (before, after)
}

type Halves = (Option<Region>, Option<Region>);

/// Cut a region that crosses a bar line. What is heard from the first beat on goes to the right.
fn cut(region: Region, edge: Tick, losses: &mut Losses, ids: &mut Ids) -> Halves {
    if losses.is_too_much() {
        return (None, None);
    }
    let place = where_to_cut(&region, edge);
    let halves = halve(region.clone(), place.at, ids);
    // Where a note rings over the cut, a loop is written out.
    let count = |r: &Region| r.notes.len();
    let notes: usize = halves.0.iter().chain(&halves.1).map(count).sum();
    losses.write(notes.saturating_sub(count(&region)), 0);
    if region.quantize.grid == 0 || sounds_as_before(&region, place, &halves) {
        return halves;
    }
    // Tidy timing pulls some notes to the other side of the cut, or leaves them where they are now that the region ends
    // there. So the timing that is heard is written down first.
    let Some(region) = write_down(&region, losses, ids) else {
        return halves;
    };
    let place = where_to_cut(&region, edge);
    halve(region, place.at, ids)
}

#[derive(Clone, Copy)]
struct Place {
    at: Tick,
    /// From here on what is heard belongs to the right.
    first_beat: Tick,
}

/// At the bar line, or up to [`EARLY`] before it.
fn where_to_cut(region: &Region, edge: Tick) -> Place {
    let content = region.content_len.max(1);
    // Tidying moves notes by up to a grid step, also into the next repeat.
    let slack = region.quantize.grid + EARLY;
    let first = (edge - slack - region.start) / content - 1;
    // Where notes are stored, where they are heard, and until when.
    let mut near: Vec<(Tick, Tick, Tick)> = vec![];
    compile::sound(region, first.max(0) as u32, &mut |repeat, s| {
        let stored = region.start + Tick::from(repeat) * content + s.note.start;
        near.push((stored, s.start, s.end));
        stored < edge + slack
    });
    let early = |n: &&(Tick, Tick, Tick)| (edge - EARLY..edge).contains(&n.1) && n.2 > edge;
    let first_beat = near.iter().filter(early).map(|n| n.1).min();
    let first_beat = first_beat.unwrap_or(edge);
    let right = near.iter().filter(|n| n.1 >= first_beat);
    let stored = right.map(|n| n.0).min().unwrap_or(edge);
    let at = stored.min(first_beat).max(edge - EARLY);
    Place {
        at: at.max(region.start),
        first_beat,
    }
}

fn halve(mut region: Region, at: Tick, ids: &mut Ids) -> Halves {
    if at <= region.start {
        return (None, Some(region));
    }
    let by = at - region.start;
    let right = split(&mut region, by, ids);
    (
        Some(region).filter(is_worth_keeping),
        Some(right).filter(is_worth_keeping),
    )
}

/// Slivers are not, unless something begins in them.
pub fn is_worth_keeping(region: &Region) -> bool {
    region.len >= MIN_REGION || region.notes.iter().any(|n| n.start < region.len)
}

fn sounds_as_before(region: &Region, place: Place, halves: &Halves) -> bool {
    let Some(mut before) = heard(region) else {
        return false;
    };
    for note in before.iter_mut().filter(|n| n.0 < place.first_beat) {
        note.1 = note.1.min(place.at);
    }
    let mut now = vec![];
    for half in halves.0.iter().chain(&halves.1) {
        match heard(half) {
            Some(notes) => now.extend(notes),
            None => return false,
        }
    }
    before.sort_unstable();
    now.sort_unstable();
    before == now
}

/// Start, end, key and velocity of a note as it is heard.
type HeardNote = (Tick, Tick, u8, u8);

/// Every note, in order. `None` if there are more than anybody would write out.
fn heard(region: &Region) -> Option<Vec<HeardNote>> {
    heard_until(region, 0, Tick::MAX)
}

/// The same from one repeat on, and if everything stopped at `to`.
fn heard_until(region: &Region, first_repeat: u32, to: Tick) -> Option<Vec<HeardNote>> {
    let mut notes = vec![];
    let mut fits = true;
    // Tidying moves notes by up to a grid step, so one that is heard this late is not followed by any before `to`.
    let over = to.saturating_add(2 * region.quantize.grid);
    compile::sound(region, first_repeat, &mut |_, s| {
        if s.start < to {
            notes.push((s.start, s.end.min(to), s.key, s.note.vel));
        }
        fits = notes.len() <= MAX_WRITTEN.0;
        fits && s.start < over
    });
    notes.sort_unstable();
    fits.then_some(notes)
}

/// The first repeat from which notes can be heard at `tick` or later. Tidying also moves them out of their repeat.
fn repeat_at(region: &Region, tick: Tick) -> u32 {
    let from = tick - region.quantize.grid - region.start;
    (from / region.content_len.max(1) - 1).max(0) as u32
}

/// Store every note where it is heard, with loops written out, and stop tidying. `None` for a loop that is too long for
/// that: it is better to have its last notes a little off the grid than to lose its later repeats.
fn write_down(region: &Region, losses: &mut Losses, ids: &mut Ids) -> Option<Region> {
    let (most_notes, most_points) = MAX_WRITTEN;
    if losses.is_too_much() || compile::notes_written_out(region) > most_notes as u64 {
        return None;
    }
    let looped = region.len > region.content_len;
    let mut notes: Vec<Note> = vec![];
    let mut points = 0;
    compile::sound(region, 0, &mut |repeat, s| {
        let mut note = Note {
            start: s.start - region.start,
            ..s.note.clone()
        };
        if looped {
            // It ends with its repeat.
            note.len = s.end - s.start;
        }
        if repeat > 0 {
            note.id = ids.next();
            points += note.bends.len() + note.expr.len();
            if points > most_points {
                (note.bends, note.expr) = (vec![], vec![]);
            }
        }
        notes.push(note);
        true
    });
    losses.write(
        notes.len().saturating_sub(region.notes.len()),
        points.min(most_points),
    );
    if !looped {
        // What is hidden behind the right edge stays there.
        let hidden = region.notes.iter().filter(|n| n.start >= region.len);
        notes.extend(hidden.cloned());
    }
    sort_notes(&mut notes);
    Some(Region {
        content_len: match looped {
            true => region.len,
            false => region.content_len,
        },
        name: region.name.clone(),
        quantize: Quantize {
            grid: 0,
            ..region.quantize
        },
        notes,
        ..*region
    })
}

// ---------------------------------------------------------------- moving

/// The same regions so much later, or earlier, sounding as they did.
fn moved(mut regions: Vec<Region>, by: Tick, losses: &mut Losses, ids: &mut Ids) -> Vec<Region> {
    for region in &mut regions {
        let q = region.quantize;
        // The lines count from the start of the song, and swing delays every second one. In 7/8 an odd number of bars
        // would put them somewhere else.
        let lines = if q.swing > 0.0 { 2 * q.grid } else { q.grid };
        if q.grid > 0 && q.strength > 0.0 && by % lines != 0 {
            if let Some(written) = write_down(region, losses, ids) {
                *region = written;
            }
        }
        region.start += by;
    }
    regions
}

/// Let regions follow each other on a track. An early first beat reaches into what comes before it, which makes way.
fn in_a_row<const N: usize>(
    parts: [Vec<Region>; N],
    losses: &mut Losses,
    ids: &mut Ids,
) -> Vec<Region> {
    let mut row: Vec<Region> = vec![];
    for region in parts.into_iter().flatten() {
        let Some(mut region) = begin_with_the_song(region, losses, ids) else {
            continue;
        };
        while let Some(last) = row.pop_if(|r| end(r) > region.start) {
            let left = make_way(last, &mut region, losses, ids);
            row.extend(left.filter(is_worth_keeping));
        }
        row.push(region);
    }
    row
}

/// `before` reaches into `next` by the hair that an early first beat takes. It ends there now, and what is heard of it
/// in that hair goes on in `next`. `None` if it is nowhere else.
pub fn make_way(
    before: Region,
    next: &mut Region,
    losses: &mut Losses,
    ids: &mut Ids,
) -> Option<Region> {
    losses.silenced |= !hand_over(&before, next, losses, ids);
    let mut left = Some(before).filter(|r| r.start < next.start)?;
    end_at(&mut left, next.start, losses, ids);
    Some(left)
}

/// Write what is heard of `from` after `to` has begun into `to` as well. Returns false if that cannot be.
fn hand_over(from: &Region, to: &mut Region, losses: &mut Losses, ids: &mut Ids) -> bool {
    let mut notes: Vec<Note> = vec![];
    compile::sound(from, repeat_at(from, to.start), &mut |_, s| {
        if s.start >= to.start {
            notes.push(Note {
                start: s.start - to.start,
                len: s.end - s.start,
                key: s.key,
                ..s.note.clone()
            });
        }
        true
    });
    if notes.is_empty() {
        return true;
    }
    if from.muted != to.muted {
        // A muted region can be made longer again, unless nothing is left of it.
        return from.muted && from.start < to.start;
    }
    // A copy of a copy has the last notes of the original already.
    let there = heard_until(to, 0, end(from)).unwrap_or_default();
    let there: HashSet<(Tick, u8)> = there.iter().map(|n| (n.0 - to.start, n.2)).collect();
    notes.retain(|n| !there.contains(&(n.start, n.key)));
    let all = notes.len();
    notes.retain(|n| n.start < to.len);
    let fits = notes.len() == all;
    if notes.is_empty() {
        return fits;
    }
    let looped = to.len > to.content_len;
    let new = match looped {
        true => write_down(to, losses, ids),
        false => Some(to.clone()),
    };
    let Some(mut new) = new else {
        return false;
    };
    take_in(&mut new, &notes, ids);
    if new.quantize.grid > 0 {
        let at = |n: &Note| (to.start + n.start, to.start + n.start + n.len, n.key, n.vel);
        let mut expected = heard(to).unwrap_or_default();
        expected.extend(notes.iter().map(at));
        expected.sort_unstable();
        if heard(&new) != Some(expected) {
            if let Some(mut written) = write_down(to, losses, ids) {
                take_in(&mut written, &notes, ids);
                new = written;
            }
        }
    }
    *to = new;
    fits
}

/// Add notes with the keys they are heard with.
fn take_in(region: &mut Region, notes: &[Note], ids: &mut Ids) {
    let stored = |key: u8, transpose: i8| i16::from(key) - i16::from(transpose);
    let fits = |n: &Note| (0..128).contains(&stored(n.key, region.transpose));
    if !notes.iter().all(fits) {
        for note in &mut region.notes {
            note.key = (i16::from(note.key) + i16::from(region.transpose)).clamp(0, 127) as u8;
        }
        region.transpose = 0;
    }
    region.notes.extend(notes.iter().map(|n| Note {
        id: ids.next(),
        key: stored(n.key, region.transpose) as u8,
        ..n.clone()
    }));
    sort_notes(&mut region.notes);
}

/// Let a region end earlier than it does. Whatever is hidden by it can be brought back by dragging the edge.
fn end_at(region: &mut Region, to: Tick, losses: &mut Losses, ids: &mut Ids) {
    let shorter = |r: &Region| Region {
        len: to - r.start,
        ..r.clone()
    };
    let new = shorter(region);
    // Only notes near the end can be pulled somewhere else by it, so there is no need to go through a long loop.
    let near = |r: &Region| heard_until(r, repeat_at(region, to), to);
    let same = |a: Option<Vec<HeardNote>>, b| a.is_some() && a == b;
    *region = if region.quantize.grid == 0 || same(near(&new), near(region)) {
        new
    } else {
        // The same as in [`cut`]: a line past the end pulls no more.
        write_down(region, losses, ids).map_or(new, |written| shorter(&written))
    };
}

/// Nothing is heard before the first bar. A first beat that was a little early loses that little and ends when it did.
/// What would be over by then has no place in the song.
pub fn begin_with_the_song(
    mut region: Region,
    losses: &mut Losses,
    ids: &mut Ids,
) -> Option<Region> {
    let by = -region.start;
    if by <= 0 {
        return Some(region);
    }
    if region.len <= by {
        losses.too_early |= !first_time(&region).is_empty();
        return None;
    }
    if region.len > region.content_len {
        let Some(written) = write_down(&region, losses, ids) else {
            losses.too_early = true;
            cut_start(&mut region, by, ids);
            return Some(region);
        };
        region = written;
    }
    let heard: HashMap<NoteId, Tick> = first_time(&region).into_iter().collect();
    region.notes.retain_mut(|note| {
        if note.start < by {
            note.start = by;
            let gone = heard.get(&note.id).map_or(0, |start| (-start).max(0));
            if gone > 0 {
                note.len -= gone;
                curve::cut_start(&mut note.bends, gone);
                curve::cut_start(&mut note.expr, gone);
            }
        }
        note.start -= by;
        losses.too_early |= note.len <= 0;
        note.len > 0
    });
    region.start = 0;
    region.len -= by;
    region.content_len -= by;
    sort_notes(&mut region.notes);
    Some(region)
}
