//! Several regions at once, and which one an arrow key means. Plain calculations.

use rh_model::{Action, Project, Region, RegionId, Tick, TrackId};
use std::collections::HashSet;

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
