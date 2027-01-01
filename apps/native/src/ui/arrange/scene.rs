//! Where things are in Arrange, and what a finger on them means. Plain geometry.

use super::time::Axis;
use crate::theme;
use eframe::egui::{pos2, vec2, Pos2, Rangef, Rect};
use rh_model::{Cycle, Project, Region, RegionId, Tick, TrackId};

/// The least a track needs for its name and, below it, what one does with it.
pub const ROW: f32 = 96.0;
/// The same while the notes of a region are open: one line.
pub const LINE: f32 = 52.0;
pub const CYCLE: f32 = 36.0;
pub const RULER: f32 = 40.0;
/// Of both together: the zone in which the ends of the cycle can be taken.
pub const ZONE: f32 = CYCLE + RULER;
/// What can be added, and the deeds of the selected region beside it.
pub const FOOT: f32 = 64.0;
/// What a deed will do to the rest of the song, above the foot, when there is no room for it on the button.
pub const LINE_ABOVE_FOOT: f32 = 24.0;
/// How far a handle reaches out of its region, and into it.
const REACH_OUT: f32 = 26.0;
const REACH_IN: f32 = 24.0;

/// The headers of the tracks, from the left edge of the view. The first bar line stands where the strings at the foot
/// of the window begin.
pub fn heads_width(window: f32) -> f32 {
    let first_bar = if theme::measures_at(window).wide {
        328.0
    } else {
        270.0
    };
    first_bar - super::time::LEAD
}

/// The parts of the arrangement.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub corner: Rect,
    pub heads: Rect,
    pub foot: Rect,
    pub cycle: Rect,
    pub ruler: Rect,
    pub lanes: Rect,
    /// The height of a track. They share what there is.
    pub row: f32,
    /// Where the text of the window begins, and where that of the headers ends.
    pub text: Rangef,
    /// There is room for larger letters.
    pub wide: bool,
}

impl Scene {
    /// `window` is the width that decides about the design; a panel beside the view does not change it. While
    /// `editing` there is no foot, and every track is a single line.
    pub fn new(area: Rect, window: f32, tracks: usize, editing: bool) -> Self {
        let look = theme::measures_at(window);
        let x = area.left() + heads_width(window);
        let y = area.top() + ZONE;
        let foot_top = area.bottom() - if editing { 0.0 } else { FOOT };
        let rect = |a: Pos2, b: Pos2| Rect::from_min_max(a, b.max(a));
        let row = if editing {
            LINE
        } else {
            let most = if look.wide { 138.0 } else { 120.0 };
            let share = (foot_top - y) / tracks.max(1) as f32;
            share.floor().clamp(ROW, most)
        };
        Self {
            corner: rect(area.min, pos2(x, y)),
            heads: rect(pos2(area.left(), y), pos2(x, foot_top)),
            foot: rect(pos2(area.left(), foot_top), area.max),
            cycle: rect(pos2(x, area.top()), pos2(area.right(), area.top() + CYCLE)),
            ruler: rect(pos2(x, area.top() + CYCLE), pos2(area.right(), y)),
            lanes: rect(pos2(x, y), pos2(area.right(), foot_top)),
            row,
            text: Rangef::new(
                area.left() + look.left,
                x - if look.wide { 22.0 } else { 16.0 },
            ),
            wide: look.wide,
        }
    }

    /// The same with room for so many lines of words above the foot. What can be touched there stays where it is.
    pub fn with_lines_above_foot(self, lines: usize, tracks: usize) -> Self {
        if lines == 0 {
            return self;
        }
        let bottom = self.foot.top() - lines as f32 * LINE_ABOVE_FOOT;
        let share = (bottom - self.lanes.top()) / tracks.max(1) as f32;
        let end = |r: Rect| r.with_max_y(bottom.max(r.top()));
        Self {
            heads: end(self.heads),
            lanes: end(self.lanes),
            row: self.row.min(share.floor().max(ROW)),
            ..self
        }
    }

    /// Every track is a single line.
    pub fn in_lines(&self) -> bool {
        self.row < ROW
    }

    /// Between a region and the ends of its row.
    pub fn pad(&self) -> f32 {
        if self.in_lines() {
            4.0
        } else {
            (self.row * 0.05).round()
        }
    }

    /// Everything that shares the time axis.
    pub fn timed(&self) -> Rect {
        self.cycle.union(self.lanes)
    }

    pub fn row_top(&self, index: usize, scroll: f32) -> f32 {
        self.lanes.top() + index as f32 * self.row - scroll
    }

    pub fn lane(&self, index: usize, scroll: f32) -> Rect {
        let top = self.row_top(index, scroll);
        let size = vec2(self.lanes.width(), self.row);
        Rect::from_min_size(pos2(self.lanes.left(), top), size)
    }

    pub fn head(&self, index: usize, scroll: f32) -> Rect {
        let top = self.row_top(index, scroll);
        let size = vec2(self.heads.width(), self.row);
        Rect::from_min_size(pos2(self.heads.left(), top), size)
    }

    /// The row at this height; may be past the last track or, above the first, negative.
    pub fn row_at(&self, y: f32, scroll: f32) -> i64 {
        ((y - self.lanes.top() + scroll) / self.row).floor() as i64
    }

    /// How far the list of `tracks` can scroll.
    pub fn deepest(&self, tracks: usize) -> f32 {
        let list = tracks as f32 * self.row;
        let seen = self.heads.height();
        (list - seen).max(0.0)
    }

    pub fn region(&self, axis: &Axis, index: usize, scroll: f32, start: Tick, len: Tick) -> Rect {
        let lane = self.lane(index, scroll);
        let left = lane.left() + axis.x(start as f64);
        let right = left + axis.width(len);
        let pad = self.pad();
        Rect::from_min_max(
            // A hair between neighbours, and the bar line beside it stays free.
            pos2(left + 1.0, lane.top() + pad),
            pos2((right - 1.0).max(left + 3.0), lane.bottom() - pad),
        )
    }
}

/// The part of a region that a drag takes hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Body,
    Left,
    Right,
}

/// What a drag starting at `x` takes hold of. The handles of the selected region are wide enough for
/// a thumb; a mouse can also use the edges of any other region.
pub fn grip(x: f32, left: f32, right: f32, selected: bool, touch: bool) -> Option<Grip> {
    let (out, into) = match (selected, touch) {
        (true, _) => (REACH_OUT, REACH_IN.min((right - left) * 0.25)),
        (false, false) => (0.0, 7.0_f32.min((right - left) * 0.2)),
        (false, true) => (0.0, 0.0),
    };
    if x < left - out || x > right + out {
        None
    } else if x < left + into {
        Some(Grip::Left)
    } else if x > right - into {
        Some(Grip::Right)
    } else {
        Some(Grip::Body)
    }
}

/// The region of a track under `x`, given the axis. Slivers are easier to hit than they look.
pub fn region_at<'a>(regions: &'a [Region], axis: &Axis, x: f32) -> Option<&'a Region> {
    let tick = axis.tick(x);
    let inside = regions
        .iter()
        .find(|r| (r.start as f64..(r.start + r.len) as f64).contains(&tick));
    inside.or_else(|| {
        let distance = |r: &Region| {
            let (a, b) = (axis.x(r.start as f64), axis.x((r.start + r.len) as f64));
            (b - a < 32.0).then(|| (a - x).max(x - b))
        };
        regions
            .iter()
            .filter_map(|r| Some((distance(r)?, r)))
            .filter(|(d, _)| *d <= 12.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, r)| r)
    })
}

/// Where a region is: the index of its track, and the region.
pub fn find(project: &Project, id: RegionId) -> Option<(usize, &Region)> {
    project.tracks.iter().enumerate().find_map(|(i, t)| {
        let region = t.regions.iter().find(|r| r.id == id)?;
        Some((i, region))
    })
}

/// Where the last region of the song ends.
pub fn last_end(project: &Project) -> Tick {
    let regions = project.tracks.iter().flat_map(|t| &t.regions);
    regions.map(|r| r.start + r.len).max().unwrap_or(0)
}

pub fn track_index(project: &Project, id: TrackId) -> Option<usize> {
    project.tracks.iter().position(|t| t.id == id)
}

/// The part of the cycle strip that a drag takes hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CycleGrip {
    Body,
    Start,
    End,
    /// Outside: draw a new one from here.
    New,
}

pub fn cycle_grip(x: f32, left: f32, right: f32) -> CycleGrip {
    let into = 24.0_f32.min((right - left) * 0.25);
    if x < left - 24.0 || x > right + 24.0 {
        CycleGrip::New
    } else if x < left + into {
        CycleGrip::Start
    } else if x > right - into {
        CycleGrip::End
    } else {
        CycleGrip::Body
    }
}

/// The cycle while it is dragged. `from` and `to` are where the finger was and is, `snap` the grid.
pub fn drag_cycle(
    was: Cycle,
    grip: CycleGrip,
    from: f64,
    to: f64,
    shortest: Tick,
    snap: impl Fn(f64) -> Tick,
) -> Cycle {
    let len = was.end - was.start;
    let (start, end) = match grip {
        CycleGrip::Body => {
            let start = snap(was.start as f64 + to - from);
            (start, start + len)
        }
        CycleGrip::Start => (
            snap(was.start as f64 + to - from).min(was.end - shortest),
            was.end,
        ),
        CycleGrip::End => (
            was.start,
            snap(was.end as f64 + to - from).max(was.start + shortest),
        ),
        CycleGrip::New => {
            let (a, b) = (snap(from.min(to)), snap(from.max(to)));
            (a, b.max(a + shortest))
        }
    };
    Cycle {
        on: was.on || grip == CycleGrip::New,
        start: start.max(0),
        end,
    }
}

/// The free space around a moment on a track, for offering a new region: whole bars, up to `most`.
pub fn free_slot(regions: &[Region], tick: f64, bar: Tick, most: Tick) -> Option<(Tick, Tick)> {
    let start = super::time::floor(tick, bar);
    let taken = |t: Tick| regions.iter().any(|r| r.start <= t && t < r.start + r.len);
    // Start where a region ends in the middle of this bar.
    let start = regions
        .iter()
        .map(|r| r.start + r.len)
        .filter(|end| *end > start && (*end as f64) <= tick)
        .max()
        .unwrap_or(start);
    if taken(start) {
        return None;
    }
    let next = regions
        .iter()
        .map(|r| r.start)
        .filter(|s| *s >= start)
        .min();
    let len = next.map_or(most, |n| (n - start).min(most));
    (len > 0).then_some((start, len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_model::{Quantize, PPQ};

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

    #[test]
    fn handles_are_wide_enough_and_leave_room_for_the_body() {
        for width in [12.0, 40.0, 90.0, 600.0] {
            let at = |x| grip(x, 100.0, 100.0 + width, true, true);
            let right = (0..2000)
                .map(|i| i as f32 * 0.5)
                .filter(|x| at(*x) == Some(Grip::Right))
                .count() as f32
                * 0.5;
            let body = (0..2000)
                .map(|i| i as f32 * 0.5)
                .filter(|x| at(*x) == Some(Grip::Body))
                .count() as f32
                * 0.5;
            assert!(width < 60.0 || right >= 40.0, "{width}: {right}");
            assert!(right >= 26.0, "{width}: {right}");
            assert!(body >= width * 0.45, "{width}: {body}");
        }
        assert_eq!(
            grip(101.0, 100.0, 400.0, false, true),
            Some(Grip::Body),
            "a finger never resizes a region that is not selected"
        );
        assert_eq!(grip(101.0, 100.0, 400.0, false, false), Some(Grip::Left));
    }

    #[test]
    fn slivers_can_be_hit_but_do_not_steal_from_their_neighbours() {
        let axis = Axis {
            scale: 1.0 / BAR as f64,
            from: 0.0,
        };
        let regions = [region(1, 10, 1), region(2, 20, 100)];
        let at = |x: f32| region_at(&regions, &axis, axis.x(0.0) + x).map(|r| r.id);
        assert_eq!(at(3.0), Some(1));
        assert_eq!(at(17.0), Some(1));
        assert_eq!(at(20.5), Some(2));
        assert_eq!(at(140.0), None);
    }

    #[test]
    fn a_cycle_is_moved_stretched_and_drawn() {
        let was = Cycle {
            on: false,
            start: BAR,
            end: 3 * BAR,
        };
        let snap = |t: f64| super::super::time::nearest(t, BAR);
        let drag = |grip, from: f64, to: f64| {
            let c = drag_cycle(was, grip, from * BAR as f64, to * BAR as f64, BAR, snap);
            (c.on, c.start / BAR, c.end / BAR)
        };
        assert_eq!(drag(CycleGrip::Body, 2.0, 4.1), (false, 3, 5));
        assert_eq!(drag(CycleGrip::Body, 2.0, -9.0), (false, 0, 2));
        assert_eq!(drag(CycleGrip::Start, 1.0, 7.0), (false, 2, 3));
        assert_eq!(drag(CycleGrip::End, 3.0, 5.9), (false, 1, 6));
        assert_eq!(drag(CycleGrip::New, 9.0, 6.0), (true, 6, 9));
        assert_eq!(cycle_grip(100.0, 100.0, 400.0), CycleGrip::Start);
        assert_eq!(cycle_grip(420.0, 100.0, 400.0), CycleGrip::End);
        assert_eq!(cycle_grip(250.0, 100.0, 400.0), CycleGrip::Body);
        assert_eq!(cycle_grip(450.0, 100.0, 400.0), CycleGrip::New);
    }

    #[test]
    fn a_new_region_fits_between_the_others() {
        let regions = [region(1, 0, 4), region(2, 6, 2)];
        let slot = |bar: f64| {
            free_slot(&regions, bar * BAR as f64, BAR, 4 * BAR).map(|(a, b)| (a / BAR, b / BAR))
        };
        assert_eq!(slot(4.5), Some((4, 2)));
        assert_eq!(slot(9.2), Some((9, 4)));
        assert_eq!(slot(2.0), None);
    }
}
