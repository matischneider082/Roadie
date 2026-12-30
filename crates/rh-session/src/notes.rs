//! Notes the way they are heard, and edits of a whole track in one step: put it on time, change single
//! notes anywhere on it.
//!
//! Who asks for these edits knows the song by ear: a language model reads [`heard`], then says which note
//! should be where. A region stores something else: its notes as played, how to tidy them, by how much to
//! transpose them, and how often to repeat them. So an edit that moves notes first writes the timing that is
//! heard into the region ([`settle`]) and goes on from there. Nothing that it does not move sounds different.

use crate::{
    compile::{self, nearest_line},
    edit::Refusal,
    regions::*,
    repair,
};
use rh_model::*;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

/// The shortest note that is made on purpose.
pub const SHORTEST: Tick = MIN_REGION / 2;
/// Notes that follow each other within so many seconds are one chord, strummed or rolled. Even fast runs are
/// slower.
const STRUM_GAP: f64 = 0.045;
/// The longest strum, from its first note to its last.
const STRUM: f64 = 0.15;
/// Who is so many seconds away from a chord on a line is a straggler and belongs onto that line. Others were
/// played in between.
const STRAGGLER: f64 = 0.09;
/// No player strikes more at once. Only a strange file has more, and that should not take forever.
const MOST_IN_CHORD: usize = 64;
/// A touch is shorter than so many seconds, and softer than this share of an ordinary note of the track.
const TOUCH: (f64, f32) = (0.09, 0.45);
/// Nobody reads more notes than this at once.
const MAX_HEARD: usize = 100_000;

/// One note as it is heard, in the time of the song.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeardNote {
    /// The same in every repeat of a loop.
    pub id: NoteId,
    pub key: u8,
    pub vel: u8,
    pub start: Tick,
    pub end: Tick,
    /// Where its chord begins: the start of the first note that was strummed with it.
    pub chord: Tick,
    /// So short and soft that the player hardly meant it.
    pub touch: bool,
}

/// The notes of a track whose chords begin in `from..to`, in order. Muted regions are left out.
pub fn heard(track: &Track, tempo: f32, from: Tick, to: Tick) -> Vec<HeardNote> {
    let (from, to) = (from.clamp(0, MAX_TICK), to.clamp(0, MAX_TICK));
    let touches = Touches::of(track, tempo);
    let mut out = vec![];
    for region in track.regions.iter().filter(|r| !r.muted) {
        // Tidying moves notes by up to a grid step, also into the next repeat.
        let slack = region.quantize.grid + 1;
        if !overlaps(region, from - slack, to + slack) {
            continue;
        }
        let content = region.content_len.max(1);
        let first = ((from - slack - region.start) / content).max(0);
        let mut repeats: Vec<Vec<HeardNote>> = vec![];
        let mut left = MAX_HEARD;
        compile::sound(region, first as u32, &mut |repeat, s| {
            let i = repeat as usize - first as usize;
            if region.start + Tick::from(repeat) * content >= to + slack || left == 0 {
                return false;
            }
            left -= 1;
            repeats.resize_with(repeats.len().max(i + 1), Vec::new);
            repeats[i].push(HeardNote {
                id: s.note.id,
                key: s.key,
                vel: s.note.vel,
                start: s.start,
                end: s.end,
                chord: s.start,
                touch: touches.has(s.note),
            });
            true
        });
        for mut notes in repeats {
            notes.sort_by_key(|n| (n.start, n.key, n.id));
            for chord in chords(&notes, tempo, |n| n.start) {
                let start = notes[chord.start].start;
                notes[chord].iter_mut().for_each(|n| n.chord = start);
            }
            out.extend(notes.into_iter().filter(|n| (from..to).contains(&n.chord)));
        }
    }
    out.sort_by_key(|n| (n.start, n.key, n.id));
    out
}

/// Which notes belong together. They are in order of time.
fn chords<T>(notes: &[T], tempo: f32, start: impl Fn(&T) -> Tick) -> Vec<Range<usize>> {
    let ticks = |secs| secs_to_ticks(secs, tempo).round() as Tick;
    let (gap, whole) = (ticks(STRUM_GAP), ticks(STRUM));
    let mut out: Vec<Range<usize>> = vec![];
    for (i, note) in notes.iter().enumerate() {
        let at = start(note);
        match out.last_mut() {
            Some(chord)
                if at - start(&notes[i - 1]) <= gap && at - start(&notes[chord.start]) <= whole =>
            {
                chord.end = i + 1;
            }
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// When each chord begins, among notes that are in order.
pub fn chord_starts(notes: &[Note], tempo: f32) -> Vec<Tick> {
    let chords = chords(notes, tempo, |n| n.start);
    chords
        .iter()
        .map(|chord| notes[chord.start].start)
        .collect()
}

/// Tells notes that were hardly meant from the others on the same track.
struct Touches {
    shorter: Tick,
    softer: f32,
}

impl Touches {
    fn of(track: &Track, tempo: f32) -> Self {
        let regions = track.regions.iter().filter(|r| !r.muted);
        let mut all: Vec<u8> = regions.flat_map(|r| &r.notes).map(|n| n.vel).collect();
        let middle = all.len() / 2;
        // What is short and soft on a drum is played that way.
        let usual = match track.patch.category {
            _ if all.is_empty() => 0,
            Category::Drums => 0,
            _ => *all.select_nth_unstable(middle).1,
        };
        Self {
            shorter: secs_to_ticks(TOUCH.0, tempo).round() as Tick,
            softer: f32::from(usual) * TOUCH.1,
        }
    }

    fn has(&self, note: &Note) -> bool {
        note.len < self.shorter && f32::from(note.vel) < self.softer
    }
}

/// Where the notes of a region are heard the first time round, in the time of the song and in order.
pub fn first_time(region: &Region) -> Vec<(NoteId, Tick)> {
    let mut out = vec![];
    compile::sound(region, 0, &mut |repeat, s| {
        if repeat == 0 {
            out.push((s.note.id, s.start));
        }
        repeat == 0
    });
    out.sort_by_key(|(id, start)| (*start, *id));
    out
}

/// Raw note start times for the first repeat without any non-destructive quantize preview.
fn raw_first_time(region: &Region) -> Vec<(NoteId, Tick)> {
    let raw = Region {
        quantize: Quantize::default(),
        ..region.clone()
    };
    first_time(&raw)
}

/// Write starts into a region, and stop tidying it while it plays. What `starts` does not mention stays: it is
/// hidden behind the right edge.
fn settle(region: &mut Region, starts: &HashMap<NoteId, Tick>) {
    for note in &mut region.notes {
        let start = starts.get(&note.id).map(|at| at - region.start);
        // Tidying can put a note into the next repeat, where it cannot be written.
        if let Some(start) = start.filter(|at| (0..region.content_len).contains(at)) {
            note.start = start;
        }
    }
    region.quantize.grid = 0;
    sort_notes(&mut region.notes);
}

/// Put the chords that are meant for a place in `place` on time. On an error the track may be half done.
pub fn tidy(track: &mut Track, tempo: f32, place: Range<Tick>, how: &Tidy) -> Result<(), Refusal> {
    let touches = Touches::of(track, tempo);
    let mut found = false;
    // Skip regions completely outside the requested range so off-grid boundaries never leak into neighbours.
    for region in track
        .regions
        .iter_mut()
        .filter(|r| !r.muted && overlaps(r, place.start, place.end))
    {
        found |= tidy_region(region, tempo, &place, how, &touches);
    }
    match found {
        true => Ok(()),
        false => Err(Refusal::Because("There are no notes to tidy there.".into())),
    }
}

/// Returns whether there was anything to do.
fn tidy_region(
    region: &mut Region,
    tempo: f32,
    place: &Range<Tick>,
    how: &Tidy,
    touches: &Touches,
) -> bool {
    let grid = &how.quantize;
    let line = |at: Tick| match grid.grid {
        0 => at,
        _ => nearest_line(at, grid),
    };
    let content = region.content_len;
    let stop = end(region).min(region.start + content);
    // A loop is changed when any of its repeats is meant.
    let is_meant = |line: Tick| {
        let ahead = (place.start - line).max(0);
        let line = line + (ahead + content - 1) / content * content;
        line < place.end.min(end(region))
    };
    let written: Written = region.notes.iter().map(|n| (n.id, n)).collect();
    // When tidying an entire region with a grid, start from raw notes so a live quantize preview is not applied twice.
    let whole_region = place.start <= region.start && place.end >= end(region);
    let mut played = if whole_region && grid.grid > 0 && region.quantize.grid > 0 {
        raw_first_time(region)
    } else {
        first_time(region)
    };
    let mut gone = HashSet::new();
    if how.drop_touches {
        let touched = region.notes.iter().filter(|n| touches.has(n));
        let touched: HashSet<NoteId> = touched.map(|n| n.id).collect();
        let dropped = |(id, start): &(NoteId, Tick)| touched.contains(id) && is_meant(line(*start));
        gone = played.iter().filter(|n| dropped(n)).map(|n| n.0).collect();
        played.retain(|n| !gone.contains(&n.0));
    }

    let mut starts: HashMap<NoteId, Tick> = played.iter().copied().collect();
    let mut found = !gone.is_empty();
    let chords: Vec<&[(NoteId, Tick)]> = chords(&played, tempo, |n| n.1)
        .into_iter()
        .map(|chord| &played[chord])
        .collect();
    let straggler = secs_to_ticks(STRAGGLER, tempo).round() as Tick;
    let aims = aims(
        &chords,
        &written,
        straggler.max(grid.grid / 5),
        line,
        is_meant,
    );
    for (notes, aim) in chords.iter().zip(aims) {
        if !is_meant(line(notes[0].1)) {
            continue;
        }
        found = true;
        let kept = rolled(notes, &written, how.roll);
        let strength = if grid.grid == 0 { 0.0 } else { grid.strength };
        let new: Vec<Tick> = notes
            .iter()
            .zip(kept)
            .map(|((_, start), kept)| {
                let pull = (aim + kept - start) as f64 * f64::from(strength);
                (start + pull.round() as Tick + how.behind).max(region.start)
            })
            .collect();
        // Over the right edge a note would be cut to nothing, so such a chord stays as it was played.
        if new.iter().all(|at| *at <= stop - MIN_REGION) {
            starts.extend(notes.iter().map(|n| n.0).zip(new));
        }
    }
    if found {
        region.notes.retain(|n| !gone.contains(&n.id));
        settle(region, &starts);
        let before: HashMap<NoteId, Tick> = played.into_iter().collect();
        part_same_keys(&mut region.notes, |a, b| {
            let places = before.get(&a.id).zip(before.get(&b.id));
            places.is_some_and(|(at, next)| at + a.len <= *next)
        });
    }
    found
}

/// Where each chord should begin. The one nearest to a line comes onto it, and stragglers with it. Two chords on one
/// line would be heard as one, so whoever was played in between stays in between, as far from its neighbours as
/// before. The same goes for a key that is struck again at once.
fn aims(
    chords: &[&[(NoteId, Tick)]],
    written: &Written,
    straggler: Tick,
    line: impl Fn(Tick) -> Tick,
    is_meant: impl Fn(Tick) -> bool,
) -> Vec<Tick> {
    // For every line its chord, and when that was played.
    let mut nearest: Vec<(Tick, usize, Tick)> = vec![];
    for (i, chord) in chords.iter().enumerate() {
        let at = chord[0].1;
        let own = (line(at), i, at);
        match nearest.last_mut().filter(|n| n.0 == own.0) {
            None => nearest.push(own),
            Some(n) if (at - n.0).abs() < (n.2 - n.0).abs() => *n = own,
            Some(_) => {}
        }
    }
    // When a chord was played, and where it goes.
    let way = |n: &(Tick, usize, Tick)| (n.2, if is_meant(n.0) { n.0 } else { n.2 });
    let place = |n: &(NoteId, Tick)| written.get(&n.0).map(|n| (n.key, n.string));
    let mut k = 0;
    let mut out = vec![];
    for (i, chord) in chords.iter().enumerate() {
        let at = chord[0].1;
        while k + 1 < nearest.len() && nearest[k].0 < line(at) {
            k += 1;
        }
        let (line, first, since) = nearest[k];
        let again = || {
            let mut there = chords[first].iter().take(MOST_IN_CHORD);
            there.any(|a| {
                chord
                    .iter()
                    .take(MOST_IN_CHORD)
                    .any(|b| place(a) == place(b))
            })
        };
        if first == i || ((at - since).abs() <= straggler && !again()) {
            out.push(line);
            continue;
        }
        let other = if at > since {
            Some(k + 1)
        } else {
            k.checked_sub(1)
        };
        let (from, to) = way(&nearest[k]);
        out.push(match other.and_then(|o| nearest.get(o)).map(way) {
            Some((from2, to2)) => {
                let share = (at - from) as f64 / (from2 - from) as f64;
                to + ((to2 - to) as f64 * share).round() as Tick
            }
            None => at + to - from,
        });
    }
    out
}

/// Two notes on one key and string that are `meant` to follow each other: the first ends where the second begins, as
/// on every instrument. They are in order.
pub fn part_same_keys(notes: &mut [Note], meant: impl Fn(&Note, &Note) -> bool) {
    let mut last: HashMap<(u8, u8), usize> = HashMap::new();
    for i in 0..notes.len() {
        let Some(j) = last.insert((notes[i].key, notes[i].string), i) else {
            continue;
        };
        let apart = notes[i].start - notes[j].start;
        if apart >= SHORTEST && notes[j].len > apart && meant(&notes[j], &notes[i]) {
            notes[j].len = apart;
        }
    }
}

/// The notes of a region by their ids.
type Written<'a> = HashMap<NoteId, &'a Note>;

/// How far each note of a chord stays behind the first when the whole roll may be `most` long. A second note on
/// the same string, after the first has ended, is a slide or a hammer-on, not a part of the strum. It keeps its
/// distance, or it would swallow the first. Without a string the same goes for a key that is struck again.
fn rolled(notes: &[(NoteId, Tick)], written: &Written, most: Tick) -> Vec<Tick> {
    let note = |i: usize| written.get(&notes[i].0);
    let finger = |n: &Note| (n.string, if n.string == 0 { n.key } else { 0 });
    let before = |i: usize| {
        let follows = |j: &usize| {
            let both = note(*j).zip(note(i));
            both.is_some_and(|(a, b)| finger(a) == finger(b) && notes[*j].1 + a.len <= notes[i].1)
        };
        (i.saturating_sub(MOST_IN_CHORD)..i).rfind(follows)
    };
    let first = notes[0].1;
    let strum = (0..notes.len()).filter(|i| before(*i).is_none());
    let roll = strum.map(|i| notes[i].1 - first).max().unwrap_or(0);
    let share = if roll > most {
        most as f64 / roll as f64
    } else {
        1.0
    };
    let mut kept: Vec<Tick> = vec![];
    for (i, (_, start)) in notes.iter().enumerate() {
        kept.push(match before(i) {
            Some(j) => kept[j] + start - notes[j].1,
            None => ((start - first) as f64 * share).round() as Tick,
        });
    }
    kept
}

/// Change single notes. On an error the track may be half done.
pub fn edit(track: &mut Track, edits: &[NoteEdit]) -> Result<(), Refusal> {
    let edits: HashMap<NoteId, &NoteEdit> = edits.iter().map(|e| (e.id, e)).collect();
    let mut found = false;
    for region in &mut track.regions {
        let mut meant = region.notes.iter().filter_map(|n| edits.get(&n.id));
        if meant.clone().next().is_none() {
            continue;
        }
        found = true;
        let moves = meant.any(|e| e.start.is_some());
        let tidied = (region.quantize.grid > 0).then(|| first_time(region));
        region
            .notes
            .retain(|n| edits.get(&n.id).is_none_or(|e| !e.delete));
        if let Some(tidied) = tidied {
            let starts: HashMap<NoteId, Tick> = tidied.into_iter().collect();
            // A chord goes where its first note does, so without that note the others could go elsewhere.
            let stays = |(id, at): &(NoteId, Tick)| starts.get(id) == Some(at);
            if moves || !first_time(region).iter().all(stays) {
                settle(region, &starts);
            }
        }
        let place = region.start..end(region);
        for note in &mut region.notes {
            let Some(edit) = edits.get(&note.id) else {
                continue;
            };
            if let Some(start) = edit.start {
                if !place.contains(&start) {
                    return Err(Refusal::Because(
                        "A note cannot be moved out of its block.".into(),
                    ));
                }
                note.start = (start - place.start) % region.content_len;
            }
            note.len = edit.len.map_or(note.len, |len| len.max(SHORTEST));
            note.vel = edit.vel.unwrap_or(note.vel);
            if let Some(key) = edit.key {
                let written = i32::from(key) - i32::from(region.transpose);
                note.key = written.clamp(0, 127) as u8;
            }
            repair::note(note, region.content_len);
        }
        sort_notes(&mut region.notes);
    }
    match found {
        true => Ok(()),
        false => Err(Refusal::Ignored),
    }
}
