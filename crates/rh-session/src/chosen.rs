//! Several regions at once, and what was copied.
//!
//! A group is lifted out of its tracks first. Then the ground under each of its regions is cleared, and it is put
//! down. So a group can land on its own old place, and whatever lies in its gaps stays.
//!
//! A region that was cut out of a section can begin a hair before its bar line, with an early first beat, and end
//! as much before the next one, see `sections.rs`. It still counts as on the line, or its copies would be off the
//! beat. The region before it makes way, and what is heard of that one in the hair goes on in the later one.

use crate::{
    edit::{self, done, Done, Outcome, Refusal},
    files::MAX_FILE_BYTES,
    history::MergeKey,
    memory::EARLY,
    regions::*,
    sections,
};
use rh_model::*;
use std::collections::{HashSet, VecDeque};

pub const TOO_LONG: &str = "The song cannot get any longer.";
pub const TOO_LARGE: &str =
    "This would make the song too large to open again, so nothing was changed.";
const REPLACED: &str = "This replaced part of another block. Undo brings it back.";
const TOO_EARLY: &str = "Notes that would come before the first bar were left out.";

/// For every track of a song some of its regions, or some that go onto it.
type Lanes = Vec<Vec<Region>>;

/// What is no longer heard after regions were put somewhere.
#[derive(Clone, Copy, Default)]
pub struct Losses {
    /// Something lay in their place.
    pub replaced: bool,
    /// An early first beat came in the place of other notes, and they could not go on beside it.
    pub silenced: bool,
    /// Notes would be over before the song begins.
    pub too_early: bool,
    /// What was written out of loops, in about as many bytes as it takes in a file.
    written: usize,
}

impl Losses {
    /// A small file can hold loops that would come to billions of notes. All that one edit writes out of them has to
    /// fit into a song. When it does not, nothing more is written, and [`Losses::within_reason`] refuses the edit.
    pub fn write(&mut self, notes: usize, points: usize) {
        self.written += 100 * notes + 40 * points;
    }

    pub fn is_too_much(&self) -> bool {
        self.written > MAX_FILE_BYTES
    }

    /// To be asked before anything is made of what was cut and moved.
    pub fn within_reason(&self) -> Result<(), Refusal> {
        match self.is_too_much() {
            true => Err(Refusal::Because(TOO_LARGE.into())),
            false => Ok(()),
        }
    }

    pub fn notice(self) -> Option<String> {
        let early = self.too_early.then(|| TOO_EARLY.into());
        let replaced = (self.replaced || self.silenced).then(|| REPLACED.into());
        both(early, replaced)
    }
}

/// One sentence after the other.
pub fn both(first: Option<String>, second: Option<String>) -> Option<String> {
    let all = first.into_iter().chain(second);
    all.reduce(|a, b| a + " " + &b)
}

/// What was copied, as it was at that moment.
pub struct Clip {
    /// Where it is counted from: the bar line before the first region, or the one where the section began.
    pub start: Tick,
    /// From there to a bar line.
    pub len: Tick,
    /// The name of the section, if it is one.
    pub section: Option<String>,
    pub lanes: Vec<Lane>,
}

/// The part of a clip that comes from one track. Its regions are where they were in the song.
pub struct Lane {
    track: TrackId,
    name: String,
    sound: String,
    drums: bool,
    pub regions: Vec<Region>,
}

impl Lane {
    pub fn new(track: &Track, regions: Vec<Region>) -> Self {
        Self {
            track: track.id,
            name: track.name.clone(),
            sound: track.patch.id.clone(),
            drums: track.patch.category == Category::Drums,
            regions,
        }
    }

    /// Undo can give the id of a track away again, so the id alone does not make it the same one.
    fn is_from(&self, track: &Track) -> bool {
        // A sound that was made up on the way may have no id.
        let same_sound = track.patch.id == self.sound && !self.sound.is_empty();
        track.id == self.track
            && (track.patch.category == Category::Drums) == self.drums
            && (track.name == self.name || same_sound)
    }
}

impl Clip {
    /// How much time it takes in a song with bars of this length, which may be others than when it was copied.
    pub fn whole_bars(&self, bar: Tick) -> Tick {
        bar_ceil(self.len, bar)
    }

    fn count(&self) -> usize {
        self.lanes.iter().map(|l| l.regions.len()).sum()
    }

    pub fn info(&self, bar: Tick) -> ClipInfo {
        let name = match &self.section {
            Some(name) => name.clone(),
            None if self.count() == 1 => self.lanes[0].regions[0].name.clone(),
            None => String::new(),
        };
        ClipInfo {
            name,
            section: self.section.is_some(),
            regions: self.count() as u32,
            len: self.whole_bars(bar),
        }
    }

    /// For every track of the song the regions that go onto it, and a sentence about those whose track is gone.
    pub fn at_home(&self, p: &Project) -> Result<(Lanes, Option<String>), Refusal> {
        let lanes = p.tracks.iter().map(|track| {
            let lane = self.lanes.iter().find(|l| l.is_from(track));
            lane.map_or(vec![], |l| l.regions.clone())
        });
        let lanes: Lanes = lanes.collect();
        let left_out = self.count() - lanes.iter().map(Vec::len).sum::<usize>();
        let notice = match left_out {
            0 => None,
            all if all == self.count() => {
                return Err(Refusal::Because("The tracks of this copy are gone.".into()))
            }
            1 => Some("1 block was left out, because its track is gone.".into()),
            n => Some(format!(
                "{n} blocks were left out, because their track is gone."
            )),
        };
        Ok((lanes, notice))
    }
}

/// Ignored if nothing of it is there.
pub fn copy(p: &Project, what: &Chosen) -> Result<Clip, Refusal> {
    let ids = match what {
        Chosen::Section { id } => return sections::copy(p, *id),
        Chosen::Regions { ids } => ids,
    };
    let group = find(p, ids);
    let (first, last) = span(&group).ok_or(Refusal::Ignored)?;
    let bar = p.time_sig.bar_ticks();
    let start = first_line(first, last, bar);
    let lanes = p.tracks.iter().zip(group);
    let lanes = lanes.filter(|(_, regions)| !regions.is_empty());
    let lanes = lanes.map(|(track, regions)| Lane::new(track, regions));
    Ok(Clip {
        start,
        len: bar_ceil(last, bar) - start,
        section: None,
        lanes: lanes.collect(),
    })
}

pub fn paste(p: &mut Project, clip: &Clip, at: Tick) -> Outcome {
    let at = bar_floor(at.clamp(0, MAX_TICK), p.time_sig.bar_ticks());
    if clip.section.is_some() {
        return sections::paste(p, clip, at);
    }
    let (group, left_out) = clip.at_home(p)?;
    let mut done = put_copies(p, group, at - clip.start)?;
    done.label = label(&done, "Paste block", "Paste blocks");
    done.notice = both(left_out, done.notice);
    Ok(done)
}

pub fn duplicate(p: &mut Project, what: &Chosen) -> Outcome {
    let ids = match what {
        Chosen::Section { id } => return sections::duplicate(p, *id),
        Chosen::Regions { ids } => ids,
    };
    let group = find(p, ids);
    let (first, last) = span(&group).ok_or(Refusal::Ignored)?;
    let bar = p.time_sig.bar_ticks();
    // One follows itself at once, and on the beat if it ends there. Several stay in time with the song.
    let ends_on_the_line = nearly(last, bar) % bar == 0;
    let by = match group.iter().flatten().count() {
        1 if last - first < bar || !ends_on_the_line => last - first,
        1 => nearly(last, bar) - nearly(first, bar),
        _ => bar_ceil(last, bar) - first_line(first, last, bar),
    };
    let mut done = put_copies(p, group, by)?;
    done.label = label(&done, "Duplicate block", "Duplicate blocks");
    Ok(done)
}

/// `cut` if what is removed was copied before.
pub fn delete(p: &mut Project, what: &Chosen, cut: bool) -> Outcome {
    let ids = match what {
        Chosen::Section { id } => return sections::delete(p, *id, cut),
        Chosen::Regions { ids } => ids,
    };
    let gone = lift(p, ids);
    done(match (gone.iter().flatten().count(), cut) {
        (0, _) => return Err(Refusal::Ignored),
        (1, false) => "Delete block",
        (_, false) => "Delete blocks",
        (1, true) => "Cut block",
        (_, true) => "Cut blocks",
    })
}

pub fn mute(p: &mut Project, ids: &[RegionId], muted: bool) -> Outcome {
    let ids: HashSet<RegionId> = ids.iter().copied().collect();
    let mut count = 0;
    let regions = p.tracks.iter_mut().flat_map(|t| &mut t.regions);
    for region in regions.filter(|r| ids.contains(&r.id)) {
        region.muted = muted;
        count += 1;
    }
    done(match (count, muted) {
        (0, _) => return Err(Refusal::Ignored),
        (1, true) => "Mute block",
        (_, true) => "Mute blocks",
        (1, false) => "Unmute block",
        (_, false) => "Unmute blocks",
    })
}

/// The same for every step of a drag, whichever way round the regions are listed.
pub fn move_key(ids: &[RegionId], lead: RegionId) -> MergeKey {
    let mut ids: Vec<RegionId> = ids.iter().copied().chain([lead]).collect();
    ids.sort_unstable();
    ids.dedup();
    MergeKey::Move(ids)
}

/// `lead` goes to `start`, and the others keep their distance from it. The group stops as a whole at both ends of
/// time.
pub fn move_to(
    p: &mut Project,
    ids: &[RegionId],
    lead: RegionId,
    to_track: TrackId,
    start: Tick,
) -> Outcome {
    let key = move_key(ids, lead);
    let all: Vec<RegionId> = ids.iter().copied().chain([lead]).collect();
    let group = lift(p, &all);
    let (first, last) = span(&group).ok_or(Refusal::Ignored)?;
    let held = group.iter().flatten().find(|r| r.id == lead);
    let held = held.ok_or(Refusal::Ignored)?;
    let by = (start.clamp(0, MAX_TICK) - held.start).clamp(-first, MAX_TICK - last);
    // Drums that slip onto the bass because a finger did would be no use to anybody.
    let one_track = group.iter().filter(|lane| !lane.is_empty()).count() == 1;
    let to = match one_track {
        true => Some(edit::track_index(p, to_track)?),
        false => None,
    };
    let label = match group.iter().flatten().count() {
        1 => "Move block",
        _ => "Move blocks",
    };
    let mut losses = Losses::default();
    for (track, mut lane) in group.into_iter().enumerate() {
        lane.iter_mut().for_each(|r| r.start += by);
        let track = to.filter(|_| !lane.is_empty()).unwrap_or(track);
        place(p, track, lane, &mut losses);
    }
    losses.within_reason()?;
    // Whoever drags blocks sees what they cover.
    losses.replaced = false;
    Ok(Done {
        label,
        merge: Some(key),
        notice: losses.notice(),
        ..Done::default()
    })
}

/// Put regions that follow each other on a track, cutting away whatever is in their place. Goes through the track
/// only once, as a drag does this for everything that is chosen at every step.
pub fn place(p: &mut Project, track: usize, new: Vec<Region>, losses: &mut Losses) {
    if new.is_empty() {
        return;
    }
    let bar = p.time_sig.bar_ticks();
    let regions = &mut p.tracks[track].regions;
    let mut ids = Ids(&mut p.next_id);
    let mut row = Vec::with_capacity(regions.len() + new.len());
    let mut coming = VecDeque::from(new);
    for old in std::mem::take(regions) {
        if losses.is_too_much() {
            // It will be refused.
            return;
        }
        let mut rest = Some(old);
        while let Some(mut old) = rest.take() {
            while coming.front().is_some_and(|r| end(r) <= old.start) {
                row.extend(coming.pop_front());
            }
            let Some(new) = coming.front_mut().filter(|r| r.start < end(&old)) else {
                row.push(old);
                break;
            };
            let (from, to) = (new.start, end(new));
            let line = nearly(from, bar);
            if end(&old) <= line && line < to {
                // They share nothing but the hair that an early first beat takes.
                let left = sections::make_way(old, new, losses, &mut ids);
                row.extend(left.filter(sections::is_worth_keeping));
                break;
            }
            // The other way round, a first beat that comes a hair before the end of the new one stays whole.
            let is_next = from < old.start && to < end(&old) && nearly(old.start, bar) == to;
            if is_next && coming.get(1).is_none_or(|r| r.start > to) {
                let new = coming.pop_front();
                row.extend(new.and_then(|r| sections::make_way(r, &mut old, losses, &mut ids)));
                rest = Some(old);
                continue;
            }
            losses.replaced = true;
            let before = old.notes.len();
            let (left, right) = without(old, from, to, &mut ids);
            let after = left
                .iter()
                .chain(&right)
                .map(|r| r.notes.len())
                .sum::<usize>();
            losses.write(after.saturating_sub(before), 0);
            row.extend(left);
            rest = right;
        }
    }
    row.extend(coming);
    *regions = row;
}

/// Copies of the regions that are there.
fn find(p: &Project, ids: &[RegionId]) -> Lanes {
    let ids: HashSet<RegionId> = ids.iter().copied().collect();
    let chosen = |track: &Track| {
        let regions = track.regions.iter().filter(|r| ids.contains(&r.id));
        regions.cloned().collect()
    };
    p.tracks.iter().map(chosen).collect()
}

/// The same, but they are no longer in the song.
fn lift(p: &mut Project, ids: &[RegionId]) -> Lanes {
    let ids: HashSet<RegionId> = ids.iter().copied().collect();
    let lift = |track: &mut Track| {
        let all = std::mem::take(&mut track.regions).into_iter();
        let (chosen, others) = all.partition(|r| ids.contains(&r.id));
        track.regions = others;
        chosen
    };
    p.tracks.iter_mut().map(lift).collect()
}

/// From where the first of them starts to where the last one ends.
fn span(group: &Lanes) -> Option<(Tick, Tick)> {
    let first = group.iter().flatten().map(|r| r.start).min()?;
    let last = group.iter().flatten().map(end).max()?;
    Some((first, last))
}

/// The bar line that comes a hair after `tick`, if there is one.
fn nearly(tick: Tick, bar: Tick) -> Tick {
    let line = bar_ceil(tick, bar);
    if line - tick <= EARLY {
        line
    } else {
        tick
    }
}

/// The bar line before `first`, where a group begins that ends at `last`.
fn first_line(first: Tick, last: Tick, bar: Tick) -> Tick {
    let line = bar_floor(nearly(first, bar), bar);
    if line < last {
        line
    } else {
        bar_floor(first, bar)
    }
}

/// Put copies on their tracks, `by` later than they are. The label is still missing.
fn put_copies(p: &mut Project, group: Lanes, by: Tick) -> Result<Done, Refusal> {
    let (_, last) = span(&group).ok_or(Refusal::Ignored)?;
    if last + by > MAX_TICK {
        return Err(Refusal::Because(TOO_LONG.into()));
    }
    let mut made = vec![];
    let mut losses = Losses::default();
    for (track, lane) in group.into_iter().enumerate() {
        let mut ids = Ids(&mut p.next_id);
        let copies = lane.into_iter().filter_map(|mut region| {
            region.start += by;
            ids.renew(&mut region);
            sections::begin_with_the_song(region, &mut losses, &mut ids)
        });
        let copies: Vec<Region> = copies.collect();
        made.extend(copies.iter().map(|r| r.id));
        place(p, track, copies, &mut losses);
    }
    losses.within_reason()?;
    if made.is_empty() {
        return Err(Refusal::Because(
            "This would end before the first bar.".into(),
        ));
    }
    Ok(Done {
        made: Some(Chosen::Regions { ids: made }),
        notice: losses.notice(),
        ..Done::default()
    })
}

fn label(done: &Done, one: &'static str, several: &'static str) -> &'static str {
    match &done.made {
        Some(Chosen::Regions { ids }) if ids.len() > 1 => several,
        _ => one,
    }
}
