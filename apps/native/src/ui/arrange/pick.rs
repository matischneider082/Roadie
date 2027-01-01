//! Several regions at once, and which one an arrow key means. Plain calculations.

use rh_model::{Action, Category, Project, Region, RegionId, Tick, TrackId, PPQ};
use std::{collections::HashSet, ops::Range};

/// These regions and the rows they are in, from the top and as they stand on their tracks.
pub fn found<'a>(project: &'a Project, ids: &[RegionId]) -> Vec<(usize, &'a Region)> {
    let ids: HashSet<RegionId> = ids.iter().copied().collect();
    let rows = project.tracks.iter().enumerate();
    rows.flat_map(|(row, t)| t.regions.iter().map(move |r| (row, r)))
        .filter(|(_, r)| ids.contains(&r.id))
        .collect()
}

/// What regions that are moved together have in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    /// The one that begins first, and its row.
    pub first: RegionId,
    pub row: usize,
    pub start: Tick,
    /// Where the last of them ends.
    pub end: Tick,
    /// They are all on one track. Only then can they go to another one.
    pub one_track: bool,
}

impl Group {
    pub fn of(regions: &[(usize, &Region)]) -> Option<Self> {
        let (row, first) = regions.iter().min_by_key(|(row, r)| (r.start, *row))?;
        Some(Self {
            first: first.id,
            row: *row,
            start: first.start,
            end: regions.iter().map(|(_, r)| r.start + r.len).max()?,
            one_track: regions.iter().all(|(other, _)| other == row),
        })
    }
}

/// Move `lead` there and the others with it.
pub fn moved(mut regions: Vec<RegionId>, lead: RegionId, to_track: TrackId, start: Tick) -> Action {
    if regions.len() < 2 {
        let region = lead;
        return Action::MoveRegion {
            region,
            to_track,
            start,
        };
    }
    // Always in one order, so that a drag stays one step however they were chosen.
    regions.sort_unstable();
    Action::MoveRegions {
        regions,
        lead,
        to_track,
        start,
    }
}

/// An early first beat may come so long before its bar line, and what makes way for it is not lost.
const EARLY: Tick = PPQ / 8;

/// What the song would lose to regions that land here, each on a track and for some time. It goes on from the place
/// and is said before it happens: `replaces Pad`, `replaces part of Pad`, `replaces parts of 3 blocks`.
pub fn what_goes(
    project: &Project,
    landings: &[(usize, Range<Tick>)],
    moving: &[RegionId],
) -> Option<String> {
    let mut hit = vec![];
    for (row, track) in project.tracks.iter().enumerate() {
        for region in track.regions.iter().filter(|r| !moving.contains(&r.id)) {
            let here = landings.iter().filter(|(on, _)| *on == row);
            let covered: Tick = here
                .map(|(_, at)| at.end.min(region.start + region.len) - at.start.max(region.start))
                .map(|shared| shared.max(0))
                .sum();
            if covered > EARLY {
                hit.push((region, covered < region.len - EARLY));
            }
        }
    }
    let some_stays = hit.iter().any(|(_, part)| *part);
    Some(match (&hit[..], some_stays) {
        ([], _) => return None,
        ([(only, _)], false) => format!("replaces {}", only.name),
        ([(only, _)], true) => format!("replaces part of {}", only.name),
        (all, false) => format!("replaces {}", super::words::blocks(all.len())),
        (all, true) => format!("replaces parts of {}", super::words::blocks(all.len())),
    })
}

/// The row of the track that takes a drummer's pattern: the one that is played, if it is for drums, or the first that
/// is. Without one the song gets a new track.
pub fn drums(project: &Project, armed: Option<TrackId>) -> Option<usize> {
    let rows = project.tracks.iter().enumerate();
    let mut rows = rows.filter(|(_, t)| t.patch.category == Category::Drums);
    let played = rows.clone().find(|(_, t)| Some(t.id) == armed);
    played.or_else(|| rows.next()).map(|(row, _)| row)
}

/// Where an arrow key points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

/// How far it is from a moment to a region. Nothing if it is there.
fn away(region: &Region, from: Tick, to: Tick) -> Tick {
    (region.start - to)
        .max(from - region.start - region.len + 1)
        .max(0)
}

/// The first region to take on a track: the one beside `last`, which was let go of just before, or else the one at
/// this moment, the next in that direction, or the nearest.
pub fn first(regions: &[Region], at: Tick, last: Option<RegionId>, way: Way) -> Option<RegionId> {
    if let Some(i) = regions.iter().position(|r| Some(r.id) == last) {
        let beside = match way {
            Way::Left => i.checked_sub(1),
            _ => Some(i + 1),
        };
        return beside.and_then(|i| regions.get(i)).map(|r| r.id).or(last);
    }
    let ahead = |r: &&Region| match way {
        Way::Left => r.start <= at,
        _ => r.start + r.len > at,
    };
    let near = |r: &&Region| away(r, at, at);
    let next = regions.iter().filter(ahead).min_by_key(near);
    next.or_else(|| regions.iter().min_by_key(near))
        .map(|r| r.id)
}

/// The region that comes next in this direction from the one that was added last, leaving out those that are
/// selected already.
pub fn next(project: &Project, selected: &[RegionId], way: Way) -> Option<RegionId> {
    let (row, from) = super::scene::find(project, *selected.last()?)?;
    let free = |row: usize| {
        let regions = project.tracks[row].regions.iter();
        regions.filter(|r| !selected.contains(&r.id))
    };
    let (start, end) = (from.start, from.start + from.len - 1);
    let beside = |row: usize| free(row).min_by_key(|r| (away(r, start, end), r.start));
    let next = match way {
        Way::Left => free(row)
            .filter(|r| r.start < start)
            .max_by_key(|r| r.start),
        Way::Right => free(row)
            .filter(|r| r.start > start)
            .min_by_key(|r| r.start),
        Way::Up => (0..row).rev().find_map(beside),
        Way::Down => (row + 1..project.tracks.len()).find_map(beside),
    };
    next.map(|r| r.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_model::{Quantize, Template, PPQ};

    const BAR: Tick = PPQ * 4;

    fn region(id: u32, start: Tick, len: Tick) -> Region {
        Region {
            id,
            start: start * BAR,
            len: len * BAR,
            content_len: len * BAR,
            name: String::new(),
            muted: false,
            quantize: Quantize::default(),
            transpose: 0,
            notes: vec![],
        }
    }

    /// Three tracks: two regions with a gap, none, and two others.
    fn song() -> Project {
        let mut session = rh_session::Session::new();
        let template = Template::SlowSoul;
        session.dispatch(Action::NewProject { template });
        let mut project = session.view().project.clone();
        project.tracks.truncate(3);
        project.tracks[0].regions = vec![region(1, 0, 4), region(2, 8, 4)];
        project.tracks[1].regions = vec![];
        project.tracks[2].regions = vec![region(3, 2, 2), region(4, 9, 8)];
        project
    }

    #[test]
    fn a_group_knows_its_ends_and_whether_it_can_change_tracks() {
        let song = song();
        let group = |ids: &[RegionId]| Group::of(&found(&song, ids));
        assert_eq!(group(&[]), None);
        assert_eq!(group(&[99]), None);
        let both = group(&[2, 1]).unwrap();
        assert_eq!((both.first, both.row), (1, 0));
        assert_eq!((both.start, both.end), (0, 12 * BAR));
        assert!(both.one_track);
        let across = group(&[4, 2]).unwrap();
        assert_eq!((across.first, across.end), (2, 17 * BAR));
        assert!(!across.one_track);
    }

    #[test]
    fn one_region_moves_as_ever_and_several_as_one_step() {
        assert_eq!(
            moved(vec![4], 4, 7, BAR),
            Action::MoveRegion {
                region: 4,
                to_track: 7,
                start: BAR
            }
        );
        assert_eq!(
            moved(vec![4, 2], 4, 7, BAR),
            Action::MoveRegions {
                regions: vec![2, 4],
                lead: 4,
                to_track: 7,
                start: BAR
            }
        );
    }

    #[test]
    fn what_would_go_is_named() {
        let mut song = song();
        for (track, name) in [(0, "Pad"), (2, "Bass")] {
            (song.tracks[track].regions.iter_mut()).for_each(|r| r.name = name.into());
        }
        let goes = |landings: &[(usize, Range<Tick>)], moving: &[RegionId]| {
            what_goes(&song, landings, moving).unwrap_or_default()
        };
        let bars = |from: Tick, to: Tick| from * BAR..to * BAR;
        assert_eq!(goes(&[(0, bars(4, 8))], &[]), "", "between two of them");
        assert_eq!(goes(&[(1, bars(0, 20))], &[]), "", "an empty track");
        assert_eq!(goes(&[(0, bars(0, 4))], &[]), "replaces Pad");
        assert_eq!(goes(&[(0, bars(3, 5))], &[]), "replaces part of Pad");
        assert_eq!(goes(&[(0, bars(0, 12))], &[]), "replaces 2 blocks");
        let both = [(0, bars(0, 4)), (2, bars(0, 3))];
        assert_eq!(goes(&both, &[]), "replaces parts of 2 blocks");
        assert_eq!(
            goes(&both, &[1]),
            "replaces part of Bass",
            "itself is no loss"
        );
        let early = 4 * BAR - PPQ / 8..8 * BAR;
        assert_eq!(goes(&[(0, early)], &[]), "", "the hair of an early beat");
    }

    #[test]
    fn a_drummer_goes_to_the_drums_that_are_played() {
        let mut song = song();
        let armed = song.tracks.last().map(|t| t.id);
        assert_eq!(drums(&song, armed), None, "a new track");
        for row in [1, 2] {
            song.tracks[row].patch.category = Category::Drums;
        }
        assert_eq!(drums(&song, armed), Some(2));
        assert_eq!(drums(&song, Some(song.tracks[0].id)), Some(1), "the first");
        assert_eq!(drums(&song, None), Some(1));
    }

    #[test]
    fn the_first_arrow_takes_what_is_near() {
        let song = song();
        let regions = &song.tracks[0].regions;
        let at = |bar: Tick, way| first(regions, bar * BAR, None, way);
        for way in [Way::Left, Way::Right] {
            assert_eq!(at(1, way), Some(1), "the playhead is on it");
            assert_eq!(at(9, way), Some(2));
            assert_eq!(at(30, way), Some(2), "there is nothing further on");
        }
        assert_eq!(at(4, Way::Left), Some(1));
        assert_eq!(at(4, Way::Right), Some(2));
        assert_eq!(first(&song.tracks[1].regions, 0, None, Way::Right), None);
        // Beside the last one, wherever the playhead is.
        let beside = |last, way| first(regions, 0, Some(last), way);
        assert_eq!(beside(1, Way::Right), Some(2));
        assert_eq!(beside(2, Way::Right), Some(2));
        assert_eq!(beside(2, Way::Left), Some(1));
        assert_eq!(beside(99, Way::Left), Some(1), "that one is gone");
    }

    #[test]
    fn shift_with_an_arrow_goes_on_from_the_last_one() {
        let song = song();
        let on = |ids: &[RegionId], way| next(&song, ids, way);
        assert_eq!(on(&[1], Way::Right), Some(2));
        assert_eq!(on(&[1, 2], Way::Right), None);
        assert_eq!(on(&[2], Way::Left), Some(1));
        assert_eq!(on(&[1], Way::Left), None);
        assert_eq!(on(&[1], Way::Down), Some(3), "past the empty track");
        assert_eq!(on(&[2], Way::Down), Some(4));
        assert_eq!(on(&[4], Way::Up), Some(2));
        assert_eq!(on(&[1, 3], Way::Down), None);
        assert_eq!(on(&[], Way::Right), None);
    }
}
