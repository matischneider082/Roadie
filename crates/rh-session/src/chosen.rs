//! Several regions at once, and what was copied.
//!
//! A group is lifted out of its tracks first. Then the ground under each of its regions is cleared, and it is put
//! down. So a group can land on its own old place, and whatever lies in its gaps stays.
//!
//! A region that was cut out of a section can begin a hair before its bar line, with an early first beat, and end
//! as much before the next one, see `sections.rs`. It still counts as on the line, or its copies would be off the
//! beat.

use crate::{
    edit::{self, done, merging, Done, Outcome, Refusal},
    history::MergeKey,
    memory::EARLY,
    regions::*,
    sections,
};
use rh_model::*;
use std::collections::HashSet;

pub const TOO_LONG: &str = "The song cannot get any longer.";
const REPLACED: &str = "This replaced part of another block. Undo brings it back.";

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
    pub fn at_home(&self, p: &Project) -> Result<(Vec<Vec<Region>>, Option<String>), Refusal> {
        let lanes = p.tracks.iter().map(|track| {
            let lane = self.lanes.iter().find(|l| l.is_from(track));
            lane.map_or(vec![], |l| l.regions.clone())
        });
        let lanes: Vec<Vec<Region>> = lanes.collect();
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

/// `None` if nothing of it is there.
pub fn copy(p: &Project, what: &Chosen) -> Option<Clip> {
    let ids = match what {
        Chosen::Section { id } => return sections::copy(p, *id),
        Chosen::Regions { ids } => ids,
    };
    let group = find(p, ids);
    let (first, last) = span(&group)?;
    let bar = p.time_sig.bar_ticks();
    let start = first_line(first, last, bar);
    let lanes = p.tracks.iter().enumerate().filter_map(|(i, track)| {
        let theirs = group.iter().filter(|(t, _)| *t == i);
        let regions: Vec<Region> = theirs.map(|(_, r)| r.clone()).collect();
        (!regions.is_empty()).then(|| Lane::new(track, regions))
    });
    Some(Clip {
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
    let (lanes, left_out) = clip.at_home(p)?;
    let lanes = lanes.into_iter().enumerate();
    let group = lanes.flat_map(|(i, regions)| regions.into_iter().map(move |r| (i, r)));
    let mut done = put_copies(p, group.collect(), at - clip.start)?;
    done.label = label(&done, "Paste block", "Paste blocks");
    done.notice = [left_out, done.notice]
        .into_iter()
        .flatten()
        .reduce(|a, b| a + " " + &b);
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
    // One follows itself at once. Several stay in time with the song.
    let by = match group.len() {
        1 if last - first < bar => last - first,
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
    done(match (lift(p, ids).len(), cut) {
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
    let held = group.iter().find(|(_, r)| r.id == lead);
    let (_, held) = held.ok_or(Refusal::Ignored)?;
    let by = (start.clamp(0, MAX_TICK) - held.start).clamp(-first, MAX_TICK - last);
    // Drums that slip onto the bass because a finger did would be no use to anybody.
    let one_track = group.iter().all(|(track, _)| *track == group[0].0);
    let to = match one_track {
        true => Some(edit::track_index(p, to_track)?),
        false => None,
    };
    let count = group.len();
    for (track, mut region) in group {
        region.start += by;
        place(p, to.unwrap_or(track), region);
    }
    let label = if count == 1 {
        "Move block"
    } else {
        "Move blocks"
    };
    merging(label, key)
}

/// Put a region on a track, cutting away whatever is in its place. Returns true if that was more than the hair an
/// early first beat takes from the region before.
pub fn place(p: &mut Project, track: usize, mut region: Region) -> bool {
    let bar = p.time_sig.bar_ticks();
    let regions = &mut p.tracks[track].regions;
    let mut ids = Ids(&mut p.next_id);
    // The other way round, a first beat that comes a hair before the end of this one stays whole.
    let to = end(&region);
    let is_next = |r: &&Region| region.start < r.start && r.start < to && end(r) > to;
    let next = regions.iter().find(is_next).map(|r| r.start);
    if let Some(next) = next.filter(|start| nearly(*start, bar) == to) {
        sections::end_at(&mut region, next, &mut ids);
    }
    let (from, to) = (nearly(region.start, bar), end(&region));
    let replaced = regions.iter().any(|r| overlaps(r, from, to));
    carve(regions, region.start, to, &mut ids, |_| true);
    insert(regions, region);
    replaced
}

/// Copies of the regions that are there, each with the index of its track.
fn find(p: &Project, ids: &[RegionId]) -> Vec<(usize, Region)> {
    let ids: HashSet<RegionId> = ids.iter().copied().collect();
    let tracks = p.tracks.iter().enumerate();
    let regions = tracks.flat_map(|(i, t)| t.regions.iter().map(move |r| (i, r)));
    regions
        .filter(|(_, r)| ids.contains(&r.id))
        .map(|(i, r)| (i, r.clone()))
        .collect()
}

/// The same, but they are no longer in the song.
fn lift(p: &mut Project, ids: &[RegionId]) -> Vec<(usize, Region)> {
    let ids: HashSet<RegionId> = ids.iter().copied().collect();
    let mut group = vec![];
    for (i, track) in p.tracks.iter_mut().enumerate() {
        let all = std::mem::take(&mut track.regions).into_iter();
        let (chosen, others): (Vec<_>, Vec<_>) = all.partition(|r| ids.contains(&r.id));
        track.regions = others;
        group.extend(chosen.into_iter().map(|r| (i, r)));
    }
    group
}

/// From where the first of them starts to where the last one ends.
fn span(group: &[(usize, Region)]) -> Option<(Tick, Tick)> {
    let first = group.iter().map(|(_, r)| r.start).min()?;
    let last = group.iter().map(|(_, r)| end(r)).max()?;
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
fn put_copies(p: &mut Project, group: Vec<(usize, Region)>, by: Tick) -> Result<Done, Refusal> {
    let (_, last) = span(&group).ok_or(Refusal::Ignored)?;
    if last + by > MAX_TICK {
        return Err(Refusal::Because(TOO_LONG.into()));
    }
    let mut made = vec![];
    let mut replaced = false;
    for (track, mut region) in group {
        region.start += by;
        let mut ids = Ids(&mut p.next_id);
        ids.renew(&mut region);
        if region.start < 0 {
            sections::begin_with_the_song(&mut region, &mut ids);
        }
        made.push(region.id);
        replaced |= place(p, track, region);
    }
    Ok(Done {
        made: Some(Chosen::Regions { ids: made }),
        notice: replaced.then(|| REPLACED.into()),
        ..Done::default()
    })
}

fn label(done: &Done, one: &'static str, several: &'static str) -> &'static str {
    match &done.made {
        Some(Chosen::Regions { ids }) if ids.len() > 1 => several,
        _ => one,
    }
}
