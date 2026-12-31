//! From document to engine: flattens regions into event lists and works out which commands bring
//! the engine from one project to the next.
//!
//! A short loop can be stretched over hours, and every repeat costs what the first one does. So a
//! track gets [`TRACK_EVENTS`] events and a song [`PROJECT_EVENTS`], and a track that wants more plays
//! the first repeats of its loops as they are and the later ones with simpler bends, or not at all.
//! [`left_out`] tells what happened. Nothing is ever missing from the document.

use crate::regions::MAX_TICK;
use crate::{
    history::{Snapshot, TrackShot},
    sounds,
};
use rh_model::*;
use std::{borrow::Borrow, collections::HashMap, sync::Arc};

/// Ids from here up belong to notes played live.
pub const LIVE_IDS: NoteId = 0x4000_0000;
/// Events of one track: half an hour of picking and bending without a pause. When a song has too many
/// busy tracks, each gets the most of these that keeps the song within [`PROJECT_EVENTS`].
const TRACK_EVENTS: [u64; 5] = [300_000, 200_000, 130_000, 90_000, 62_500];
/// Of a whole song. About 100 MB in the engine.
const PROJECT_EVENTS: u64 = 1_000_000;
/// Neighbouring notes this close were strummed together and are quantized as one chord.
const STRUM: Tick = 90;

/// How finely bends and envelopes are drawn.
struct Detail {
    /// Largest jumps between the events of a smooth line, in semitones and in share of the envelope.
    bend: f32,
    expr: f32,
    /// Closest spacing of those events.
    gap: Tick,
    /// Closest spacing of the points that are used at all.
    apart: Tick,
}

/// From the best down. Events of the first are about 6 ms apart, too close to hear steps. The last but
/// one only knows how a note begins.
const DETAILS: [Detail; 4] = [
    Detail {
        bend: 0.04,
        expr: 0.02,
        gap: 8,
        apart: 0,
    },
    Detail {
        bend: 0.12,
        expr: 0.06,
        gap: 32,
        apart: 32,
    },
    Detail {
        bend: 0.4,
        expr: 0.2,
        gap: 128,
        apart: 128,
    },
    Detail {
        bend: f32::INFINITY,
        expr: f32::INFINITY,
        gap: MAX_TICK,
        apart: MAX_TICK,
    },
];
/// Beyond the last of [`DETAILS`]: no bends and no envelope.
const PLAIN: usize = DETAILS.len();

/// One note as it will sound, in absolute time.
pub struct Sounding<'a> {
    pub note: &'a Note,
    id: NoteId,
    pub key: u8,
    pub start: Tick,
    pub end: Tick,
}

// ------------------------------------------------------------------------------ how much is enough

/// What a track asks of the engine with every repeat written out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    pub notes: u64,
    /// Everything, notes included.
    pub events: u64,
}

impl Cost {
    fn fits(self, limit: u64) -> bool {
        self.events <= limit && self.notes <= most_notes(limit)
    }
}

/// A note takes two events; the rest is for bends.
fn most_notes(limit: u64) -> u64 {
    limit * 3 / 8
}

/// What does not fit into the engine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum LeftOut {
    #[default]
    Nothing,
    Bends,
    Notes,
}

impl LeftOut {
    pub fn notice(self) -> Option<&'static str> {
        match self {
            Self::Nothing => None,
            Self::Bends => {
                Some("This song is so full that later repeats of its loops play simpler bends.")
            }
            Self::Notes => {
                Some("This song is so full that later repeats of its loops stay silent.")
            }
        }
    }
}

/// How many events each track may have.
fn limit(costs: impl Iterator<Item = Cost> + Clone) -> u64 {
    let total = |most: u64| costs.clone().map(|c| c.events.min(most)).sum::<u64>();
    let fits = |most: &&u64| total(**most) <= PROJECT_EVENTS;
    let least = TRACK_EVENTS[TRACK_EVENTS.len() - 1];
    TRACK_EVENTS.iter().find(fits).copied().unwrap_or(least)
}

/// What cannot be heard of this song.
pub fn left_out(song: &Snapshot) -> LeftOut {
    let costs = song.tracks.iter().map(|t| t.cost);
    let limit = limit(costs.clone());
    let worst = costs.map(|c| match c {
        c if c.notes > most_notes(limit) => LeftOut::Notes,
        c if c.events > limit => LeftOut::Bends,
        _ => LeftOut::Nothing,
    });
    worst.max().unwrap_or_default()
}

/// Counts without writing anything, however long the loops are.
pub fn cost(regions: &[impl Borrow<Region>]) -> Cost {
    let mut all = Cost::default();
    for region in regions.iter().map(Borrow::borrow).filter(|r| !r.muted) {
        let bill = Bill::new(region, 0);
        all.notes += bill.notes();
        all.events += 2 * bill.notes() + bill.whole * bill.repeat[0] + bill.last[0];
    }
    all
}

/// How many notes a region comes to with all its repeats, muted or not.
pub fn notes_written_out(region: &Region) -> u64 {
    Bill::new(region, 0).notes()
}

/// What the repeats of one region come to.
struct Bill {
    /// Repeats that play to the end.
    whole: u64,
    notes_in_whole: u64,
    notes_in_last: u64,
    /// Bend and envelope events of one repeat, and of the last one that is cut short, for each of
    /// [`DETAILS`] that was asked for and for [`PLAIN`].
    repeat: [u64; PLAIN + 1],
    last: [u64; PLAIN + 1],
}

impl Bill {
    fn new(region: &Region, coarsest: usize) -> Self {
        let content = region.content_len.max(1);
        let rest = region.len % content;
        // Quantizing may pull a note forward, which leaves it more room before the end.
        let pull = region.quantize.grid.max(0) / 2;
        let inside = |span: Tick| region.notes.iter().take_while(move |n| n.start < span);
        let shapes = |span: Tick| {
            let mut events = [0; PLAIN + 1];
            for note in inside(span) {
                let len = note.len.min(span - note.start + pull);
                for (sum, detail) in events.iter_mut().zip(&DETAILS[..=coarsest]) {
                    *sum += count(&note.bends, len, detail.bend, detail)
                        + count(&note.expr, len, detail.expr, detail);
                }
            }
            events
        };
        let whole = (region.len / content) as u64;
        Self {
            whole,
            notes_in_whole: inside(content).count() as u64,
            notes_in_last: inside(rest).count() as u64,
            repeat: if whole > 0 {
                shapes(content)
            } else {
                Default::default()
            },
            last: shapes(rest),
        }
    }

    fn notes(&self) -> u64 {
        self.notes_up_to(u64::MAX)
    }

    /// Notes in the first so many repeats.
    fn notes_up_to(&self, repeats: u64) -> u64 {
        let last = if repeats > self.whole {
            self.notes_in_last
        } else {
            0
        };
        self.whole.min(repeats) * self.notes_in_whole + last
    }

    /// Bends of the first so many repeats, the `first` of them at one level of detail and the others
    /// at another.
    fn shapes_up_to(&self, repeats: u64, first: u64, (near, far): (usize, usize)) -> u64 {
        let whole = self.whole.min(repeats);
        let first_ones = whole.min(first);
        let last = match repeats > self.whole {
            false => 0,
            true if first > self.whole => self.last[near],
            true => self.last[far],
        };
        first_ones * self.repeat[near] + (whole - first_ones) * self.repeat[far] + last
    }
}

/// How a track is played: which repeats, and how finely their bends are drawn.
struct Plan {
    most_events: usize,
    most_notes: usize,
    /// Repeats that are heard at all.
    repeats: u64,
    /// The first of them, with level `near` of detail; the others have `far`.
    first: u64,
    near: usize,
    far: usize,
}

impl Plan {
    /// Every note as it is.
    fn everything(limit: u64) -> Self {
        Self {
            // The cost is worked out before quantizing, so leave a little room.
            most_events: (limit + limit / 8) as usize,
            most_notes: usize::MAX,
            repeats: u64::MAX,
            first: u64::MAX,
            near: 0,
            far: 0,
        }
    }

    fn new<'a>(regions: impl Iterator<Item = &'a Region>, limit: u64) -> Self {
        let bills: Vec<Bill> = regions.map(|r| Bill::new(r, PLAIN - 1)).collect();
        let longest = bills.iter().map(|b| b.whole + 1).max().unwrap_or(1);
        let notes = |repeats: u64| -> u64 { bills.iter().map(|b| b.notes_up_to(repeats)).sum() };
        // Every loop is heard at least once before any is heard more often.
        let repeats = most(longest, |repeats| notes(repeats) <= most_notes(limit));
        let left = limit - 2 * notes(repeats).min(most_notes(limit));
        let shapes = |first, levels| -> u64 {
            let each = bills.iter();
            each.map(|b| b.shapes_up_to(repeats, first, levels)).sum()
        };
        let near_first = (1..=PLAIN).map(|far| (0, far));
        let levels = near_first.chain((1..=PLAIN).map(|near| (near, PLAIN)));
        let (near, far) = levels
            .into_iter()
            .find(|levels| shapes(1, *levels) <= left)
            .unwrap_or((PLAIN, PLAIN));
        Self {
            most_events: limit as usize,
            most_notes: most_notes(limit) as usize,
            repeats,
            first: most(longest, |first| shapes(first, (near, far)) <= left),
            near,
            far,
        }
    }
}

/// The largest number from 1 to `longest` that is still `fine`, or 1.
fn most(longest: u64, fine: impl Fn(u64) -> bool) -> u64 {
    let (mut low, mut high) = (1, longest.max(1));
    while low < high {
        let middle = high - (high - low) / 2;
        if fine(middle) {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    low
}

// ------------------------------------------------------------------------------------- the events

/// The events of one track as if it were a song of its own.
pub fn compile(regions: &[Region]) -> Vec<SeqEvent> {
    events(regions, TRACK_EVENTS[0])
}

/// The events of one track: sorted by tick, `Off` before `On`, every `On` with its own id and `Off`.
fn events(regions: &[impl Borrow<Region>], limit: u64) -> Vec<SeqEvent> {
    let audible = || regions.iter().map(Borrow::borrow).filter(|r| !r.muted);
    let plan = if cost(regions).fits(limit) {
        Plan::everything(limit)
    } else {
        Plan::new(audible(), limit)
    };
    let ids = audible().flat_map(|r| &r.notes).map(|n| n.id);
    // Repeats of a loop get ids in the next stride. They stay the same from one edit to the next,
    // so notes that are sounding while the list is swapped still find their end.
    let stride = ids
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .max(1 << 16)
        .checked_next_power_of_two();
    let mut out = Vec::new();
    let mut notes = 0;
    for region in audible() {
        sound(region, 0, &mut |repeat, s| {
            if notes >= plan.most_notes || repeat as u64 >= plan.repeats {
                return false;
            }
            let id = stride.and_then(|w| w.checked_mul(repeat)?.checked_add(s.id));
            let level = match repeat as u64 {
                _ if out.len() >= plan.most_events => PLAIN,
                early if early < plan.first => plan.near,
                _ => plan.far,
            };
            write_note(
                &mut out,
                DETAILS.get(level),
                Sounding {
                    id: id.unwrap_or(NoteId::MAX),
                    ..s
                },
            );
            notes += 1;
            true
        });
    }
    if out.iter().any(|e| note_of(&e.ev) >= LIVE_IDS) {
        renumber(&mut out);
    }
    out.sort_unstable_by_key(|e| (e.tick, rank(&e.ev), note_of(&e.ev)));
    out
}

/// Call `emit` with every note of a region as it plays: looped, quantized, transposed and cut. Begins with
/// this repeat; 0 is the original. `emit` returns false to stop.
pub fn sound<'a>(
    region: &'a Region,
    first_repeat: u32,
    emit: &mut dyn FnMut(u32, Sounding<'a>) -> bool,
) {
    let content = region.content_len.max(1);
    let region_end = region.start + region.len;
    let chords = chord_starts(region);
    let mut from = region.start + Tick::from(first_repeat) * content;
    let mut repeat = first_repeat;
    while from < region_end {
        for (note, chord) in region.notes.iter().zip(&chords) {
            let raw = from + note.start;
            if note.start >= content || raw >= region_end {
                break;
            }
            let start = quantized(
                raw,
                from + chord,
                &region.quantize,
                region.start,
                region_end,
            );
            // A note stops where its repeat stops. Quantizing may have moved it into the next one.
            let seam = region.start + ((start - region.start) / content + 1) * content;
            let end = (start + note.len).min(seam).min(region_end).max(start + 1);
            let key = (note.key as i32 + region.transpose as i32).clamp(0, 127) as u8;
            if !emit(
                repeat,
                Sounding {
                    note,
                    id: note.id,
                    key,
                    start,
                    end,
                },
            ) {
                return;
            }
        }
        from += content;
        repeat += 1;
    }
}

/// For each note, the start of the first note of the chord it was strummed with.
fn chord_starts(region: &Region) -> Vec<Tick> {
    let reach = STRUM.min(region.quantize.grid / 4);
    let mut first = Tick::MIN / 2;
    region
        .notes
        .iter()
        .map(|n| {
            if n.start - first > reach {
                first = n.start;
            }
            first
        })
        .collect()
}

/// Pull `raw` toward the grid line nearest to the start of its chord.
fn quantized(raw: Tick, chord: Tick, q: &Quantize, from: Tick, to: Tick) -> Tick {
    if q.grid <= 0 {
        return raw;
    }
    let line = nearest_line(chord, q);
    // Beyond the region it would be cut to nothing, so it stays as played.
    if line >= to {
        return raw;
    }
    let pull = (line - raw) as f64 * q.strength as f64;
    (raw + pull.round() as Tick).clamp(from, to - 1)
}

/// Grid lines count from the start of the song; swing delays every second one.
pub fn nearest_line(tick: Tick, q: &Quantize) -> Tick {
    let late = (q.swing as f64 * q.grid as f64 / 3.0).round() as Tick;
    let line = |i: Tick| i * q.grid + if i.rem_euclid(2) == 1 { late } else { 0 };
    let i = tick.div_euclid(q.grid);
    [i - 1, i, i + 1]
        .map(line)
        .into_iter()
        .filter(|l| *l >= 0)
        .min_by_key(|l| (l - tick).abs())
        .unwrap_or(0)
}

fn write_note(out: &mut Vec<SeqEvent>, detail: Option<&Detail>, s: Sounding) {
    let Sounding {
        note,
        id,
        key,
        start,
        end,
    } = s;
    let mut push = |tick, ev| out.push(SeqEvent { tick, ev });
    push(
        start,
        PerfEvent::On {
            note: id,
            key,
            vel: note.vel,
            string: note.string,
        },
    );
    if let Some(detail) = detail {
        trace(
            &note.bends,
            end - start,
            detail.bend,
            detail,
            |at, semis| push(start + at, PerfEvent::Bend { note: id, semis }),
        );
        trace(&note.expr, end - start, detail.expr, detail, |at, value| {
            push(start + at, PerfEvent::Expr { note: id, value })
        });
    }
    push(end, PerfEvent::Off { note: id });
}

/// The points worth using, with those left out that come too soon after the last one.
fn worth_using(points: &[Point], apart: Tick) -> impl Iterator<Item = &Point> {
    let mut next = Tick::MIN;
    points.iter().filter(move |p| {
        let far_enough = p.at >= next;
        if far_enough {
            next = p.at + apart;
        }
        far_enough
    })
}

/// How many steps the straight line between two points is drawn in.
fn steps_between(q: &Point, p: &Point, step: f32, gap: Tick) -> Tick {
    let steps = ((p.value - q.value).abs() / step).ceil() as Tick;
    steps.min((p.at - q.at) / gap).max(1)
}

/// Draw the straight lines between points as steps too small to hear.
fn trace(points: &[Point], len: Tick, step: f32, detail: &Detail, mut push: impl FnMut(Tick, f32)) {
    let mut last: Option<Point> = None;
    for p in worth_using(points, detail.apart) {
        if let Some(q) = last {
            let (dt, dv) = (p.at - q.at, p.value - q.value);
            let steps = steps_between(&q, p, step, detail.gap);
            for i in 1..steps {
                let at = q.at + dt * i / steps;
                if at >= len {
                    return;
                }
                push(at, q.value + dv * i as f32 / steps as f32);
            }
        }
        if p.at >= len {
            return;
        }
        push(p.at, p.value);
        last = Some(*p);
    }
}

/// How often [`trace`] would push.
fn count(points: &[Point], len: Tick, step: f32, detail: &Detail) -> u64 {
    let mut events = 0;
    let mut last: Option<&Point> = None;
    for p in worth_using(points, detail.apart) {
        let steps = last.map_or(1, |q| steps_between(q, p, step, detail.gap));
        if p.at < len {
            events += steps;
        } else {
            // The line is cut off on its way here.
            let left = last.map_or(0, |q| {
                let inside = (len - q.at) * steps;
                let whole = (p.at - q.at).max(1);
                (inside + whole - 1) / whole - 1
            });
            events += left.min(steps - 1);
            break;
        }
        last = Some(p);
    }
    events.max(0) as u64
}

fn rank(ev: &PerfEvent) -> u8 {
    match ev {
        PerfEvent::Off { .. } => 0,
        PerfEvent::On { .. } => 1,
        PerfEvent::Bend { .. } => 2,
        PerfEvent::Expr { .. } => 3,
    }
}

pub fn note_of(ev: &PerfEvent) -> NoteId {
    match *ev {
        PerfEvent::On { note, .. }
        | PerfEvent::Off { note }
        | PerfEvent::Bend { note, .. }
        | PerfEvent::Expr { note, .. } => note,
    }
}

/// Too many loops for tidy strides: count from one. `events` still holds note after note.
fn renumber(events: &mut [SeqEvent]) {
    let mut id = 0;
    for e in events {
        match &mut e.ev {
            PerfEvent::On { note, .. } => {
                id += 1;
                *note = id;
            }
            PerfEvent::Off { note }
            | PerfEvent::Bend { note, .. }
            | PerfEvent::Expr { note, .. } => *note = id,
        }
    }
}

pub fn engine_project(p: &Project, armed: Option<TrackId>, input: InputConfig) -> EngineProject {
    let costs: Vec<Cost> = p.tracks.iter().map(|t| cost(&t.regions)).collect();
    let limit = limit(costs.iter().copied());
    let tracks = p.tracks.iter().map(|t| EngineTrack {
        id: t.id,
        patch: t.patch.clone(),
        mix: t.mix,
        events: events(&t.regions, limit),
    });
    EngineProject {
        tempo: p.tempo,
        time_sig: p.time_sig,
        cycle: p.cycle,
        metronome: p.metronome,
        master_volume: p.master_volume,
        armed,
        tracks: tracks.collect(),
        input,
    }
}

/// The fewest commands that turn an engine playing `old` into one playing `new`.
pub fn difference(old: &Snapshot, new: &Snapshot) -> Vec<EngineCmd> {
    let mut cmds = vec![];
    let (a, b) = (&old.head, &new.head);
    if a.tempo != b.tempo {
        cmds.push(EngineCmd::SetTempo { bpm: b.tempo });
    }
    if a.time_sig != b.time_sig {
        cmds.push(EngineCmd::SetTimeSig { sig: b.time_sig });
    }
    if a.cycle != b.cycle {
        cmds.push(EngineCmd::SetCycle { cycle: b.cycle });
    }
    if a.metronome != b.metronome {
        cmds.push(EngineCmd::SetMetronome {
            metronome: b.metronome,
        });
    }
    if a.master_volume != b.master_volume {
        cmds.push(EngineCmd::SetMaster {
            volume: b.master_volume,
        });
    }
    // Remove first: the engine has a fixed number of slots.
    let gone = old.tracks.iter().filter(|t| new.track(t.id).is_none());
    cmds.extend(gone.map(|t| EngineCmd::RemoveTrack { id: t.id }));
    let before: HashMap<TrackId, &Arc<TrackShot>> = old.tracks.iter().map(|t| (t.id, t)).collect();
    let limit_for = |song: &Snapshot| limit(song.tracks.iter().map(|t| t.cost));
    let limits = (limit_for(old), limit_for(new));
    for track in &new.tracks {
        // A song that has become too full, or is no longer, changes tracks nobody has touched.
        let narrower = limits.0.min(limits.1);
        let rationed = limits.0 != limits.1 && !track.cost.fits(narrower);
        match before.get(&track.id) {
            Some(b) if Arc::ptr_eq(b, track) && !rationed => {}
            Some(b) => track_difference(b, track, limits.1, rationed, &mut cmds),
            None => cmds.push(EngineCmd::PutTrack {
                track: EngineTrack {
                    id: track.id,
                    patch: track.patch.clone(),
                    mix: track.mix,
                    events: events(&track.regions, limits.1),
                },
            }),
        }
    }
    cmds
}

fn track_difference(
    old: &TrackShot,
    new: &TrackShot,
    limit: u64,
    rationed: bool,
    cmds: &mut Vec<EngineCmd>,
) {
    let id = new.id;
    // What a sound is called makes no difference to the engine, and building it again would cut
    // off what is ringing.
    if !sounds::same_sound(&old.patch, &new.patch) {
        if sounds::same_voice(&old.patch, &new.patch) {
            let macros = old.patch.macros.iter().zip(&new.patch.macros).enumerate();
            cmds.extend(macros.filter(|(_, (a, b))| a != b).map(|(i, (_, v))| {
                EngineCmd::SetMacro {
                    id,
                    index: i as u8,
                    value: *v,
                }
            }));
        } else {
            cmds.push(EngineCmd::SetPatch {
                id,
                patch: new.patch.clone(),
            });
        }
    }
    if old.mix != new.mix {
        cmds.push(EngineCmd::SetMix { id, mix: new.mix });
    }
    let audible = |t: &TrackShot| -> Vec<Arc<Region>> {
        t.regions
            .iter()
            .filter(|r| !r.muted && !r.notes.is_empty())
            .cloned()
            .collect()
    };
    let (a, b) = (audible(old), audible(new));
    if rationed
        || a.len() != b.len()
        || a.iter()
            .zip(&b)
            .any(|(x, y)| !Arc::ptr_eq(x, y) && !sounds_same(x, y))
    {
        cmds.push(EngineCmd::SetEvents {
            id,
            events: events(&new.regions, limit),
        });
    }
}

/// Region names and ids make no sound.
fn sounds_same(a: &Region, b: &Region) -> bool {
    a.start == b.start
        && a.len == b.len
        && a.content_len == b.content_len
        && a.quantize == b.quantize
        && a.transpose == b.transpose
        && a.notes == b.notes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(grid: Tick, swing: f32) -> Quantize {
        Quantize {
            grid,
            strength: 1.0,
            swing,
        }
    }

    #[test]
    fn grid_lines_swing_to_triplets() {
        // Sixteenths at full swing sit on the last eighth-note triplet of each pair.
        assert_eq!(nearest_line(250, &grid(240, 0.0)), 240);
        assert_eq!(nearest_line(250, &grid(240, 1.0)), 320);
        assert_eq!(nearest_line(490, &grid(240, 1.0)), 480);
        assert_eq!(nearest_line(700, &grid(240, 0.5)), 760);
        // Triplet grids have no straight lines between.
        assert_eq!(nearest_line(330, &grid(320, 0.0)), 320);
        assert_eq!(nearest_line(600, &grid(320, 0.0)), 640);
        assert_eq!(nearest_line(3, &grid(240, 0.0)), 0);
    }

    #[test]
    fn counting_events_comes_to_the_same_as_writing_them() {
        let mut seed = 1u64;
        let mut below = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % n
        };
        for _ in 0..2000 {
            let mut at = below(50) as Tick;
            let points: Vec<Point> = (0..below(12))
                .map(|_| {
                    let far = [5, 60, 900][below(3) as usize];
                    at += 1 + below(far) as Tick;
                    let value = below(1000) as f32 / 250.0 - 2.0;
                    Point { at, value }
                })
                .collect();
            let len = 1 + below(2000) as Tick;
            for detail in &DETAILS {
                let mut written = 0;
                trace(&points, len, detail.bend, detail, |_, _| written += 1);
                let counted = count(&points, len, detail.bend, detail);
                assert_eq!(counted, written, "{points:?} for {len}");
            }
        }
    }

    #[test]
    fn a_full_song_shares_what_there_is() {
        let cost = |events| Cost {
            notes: events / 10,
            events,
        };
        let share = |events: &[u64]| limit(events.iter().map(|e| cost(*e)));
        assert_eq!(share(&[]), 300_000);
        assert_eq!(
            share(&[5_000_000; 3]),
            300_000,
            "each is cut to its own size"
        );
        assert_eq!(
            share(&[200_000, 200_000, 200_000, 200_000, 200_000]),
            300_000
        );
        assert_eq!(share(&[250_000; 5]), 200_000);
        assert_eq!(share(&[u64::MAX / 32; 16]), 62_500);
    }

    #[test]
    fn lines_are_drawn_smoothly_and_end_with_the_note() {
        let points = [
            Point { at: 0, value: 0.0 },
            Point {
                at: 400,
                value: 2.0,
            },
        ];
        let mut out = vec![];
        let fine = &DETAILS[0];
        trace(&points, 300, fine.bend, fine, |at, v| out.push((at, v)));
        assert!(out.len() > 20);
        assert!(out
            .iter()
            .all(|(at, v)| *at < 300 && (v - *at as f32 / 200.0).abs() < 0.01));
        assert!(out
            .windows(2)
            .all(|w| w[1].0 > w[0].0 && w[1].1 - w[0].1 <= 0.0401 + 0.01));
    }
}
