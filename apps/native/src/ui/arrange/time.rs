//! Time along the horizontal axis: where a moment is drawn, and which lines a finger snaps to.
//!
//! Plain numbers, no egui state, so that the timeline and the editor agree and can be tested.

use rh_model::{Region, Tick, TimeSig, PPQ};

/// Room before bar 1, so that its number and the playhead are not cut off.
pub const LEAD: f32 = 14.0;
/// Lines a finger can still tell apart.
const SNAP_GAP: f64 = 22.0;
/// How close something has to come to an edge to stick to it.
const MAGNET: f64 = 9.0;
/// From a whole album in view to a single sixteenth note under the thumb.
const SCALES: (f64, f64) = (2.0 / (PPQ * 4) as f64, 520.0 / PPQ as f64);

/// A horizontal window onto the song.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// Logical pixels per tick.
    pub scale: f64,
    /// The moment at the left edge, not counting [`LEAD`].
    pub from: f64,
}

impl Axis {
    /// Distance from the left edge of the view.
    pub fn x(&self, tick: f64) -> f32 {
        ((tick - self.from) * self.scale) as f32 + LEAD
    }

    pub fn tick(&self, x: f32) -> f64 {
        (x - LEAD) as f64 / self.scale + self.from
    }

    pub fn width(&self, len: Tick) -> f32 {
        (len as f64 * self.scale) as f32
    }

    /// Zoom while the moment under `x` stays where it is.
    pub fn zoom(&mut self, x: f32, factor: f32) {
        let held = self.tick(x);
        self.scale = (self.scale * factor as f64).clamp(SCALES.0, SCALES.1);
        self.from = held - (x - LEAD) as f64 / self.scale;
    }

    pub fn scroll(&mut self, dx: f32) {
        self.from -= dx as f64 / self.scale;
    }

    /// Show `from..to` in `width` pixels.
    pub fn fit(from: Tick, to: Tick, width: f32) -> Self {
        let room = (width - 2.0 * LEAD).max(40.0) as f64;
        let scale = room / (to - from).max(1) as f64;
        Self {
            scale: scale.clamp(SCALES.0, SCALES.1),
            from: from as f64,
        }
    }

    /// Keep the view over `0..end`, but let the end come to the middle of the view.
    pub fn confine(&mut self, end: Tick, width: f32) {
        let half = width as f64 * 0.5 / self.scale;
        self.from = self.from.min(end as f64 - half).max(0.0);
    }

    /// The grid for this zoom: whole bars from afar, beats and then parts of them from close by.
    pub fn step(&self, sig: TimeSig) -> Tick {
        let beat = sig.beat_ticks();
        [PPQ / 8, PPQ / 4, PPQ / 2, beat]
            .into_iter()
            .filter(|step| *step <= beat)
            .find(|step| *step as f64 * self.scale >= SNAP_GAP)
            .unwrap_or(sig.bar_ticks())
    }

    /// The grid line nearest to `tick`, or one of `edges` if it is closer or very close.
    pub fn snap(&self, tick: f64, step: Tick, edges: impl IntoIterator<Item = Tick>) -> Tick {
        let line = nearest(tick, step);
        let reach = MAGNET / self.scale;
        edges
            .into_iter()
            .filter(|e| (*e as f64 - tick).abs() <= reach)
            .min_by(|a, b| {
                (*a as f64 - tick)
                    .abs()
                    .total_cmp(&(*b as f64 - tick).abs())
            })
            .unwrap_or(line)
    }
}

/// The multiple of `step` nearest to `tick`, never before the start of the song.
pub fn nearest(tick: f64, step: Tick) -> Tick {
    let step = step.max(1);
    ((tick / step as f64).round() as Tick * step).max(0)
}

/// The multiple of `step` at or before `tick`.
pub fn floor(tick: f64, step: Tick) -> Tick {
    let step = step.max(1);
    ((tick / step as f64).floor() as Tick * step).max(0)
}

/// So many lines further on. From between two of them the first step goes to the one on that side.
pub fn beside(tick: Tick, step: Tick, lines: i64) -> Tick {
    let line = floor(tick as f64, step);
    let to = match lines {
        0 => tick,
        n if n > 0 || line == tick => line + n * step,
        n => line + (n + 1) * step,
    };
    to.max(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// The first beat of a bar; the number is given when there is room for it.
    Bar(Option<i64>),
    Beat,
    /// Parts of a beat.
    Part,
}

/// Bars between two numbers on the ruler.
pub fn label_every(scale: f64, bar: Tick) -> i64 {
    const ROOM: f64 = 46.0;
    let wide = bar as f64 * scale;
    let mut every = 1;
    while (every as f64) * wide < ROOM {
        every *= 2;
    }
    every
}

/// The lines between two moments at this zoom, in order.
pub fn lines(axis: &Axis, sig: TimeSig, from: f64, to: f64) -> Vec<(Tick, Line)> {
    let (bar, beat) = (sig.bar_ticks(), sig.beat_ticks());
    let fits = |step: Tick, gap: f64| step as f64 * axis.scale >= gap;
    let every = label_every(axis.scale, bar);
    let step = if fits(PPQ / 4, 18.0) {
        PPQ / 4
    } else if fits(PPQ / 2, 18.0) && PPQ / 2 < beat {
        PPQ / 2
    } else if fits(beat, 12.0) {
        beat
    } else if fits(bar, 9.0) {
        bar
    } else {
        bar * every
    };
    let first = floor(from.max(0.0), step);
    let count = ((to - first as f64) / step as f64)
        .ceil()
        .clamp(0.0, 4000.0) as i64;
    (0..=count)
        .map(|i| first + i * step)
        .map(|tick| {
            let line = if tick % bar == 0 {
                let n = tick / bar;
                Line::Bar((n % every == 0).then_some(n + 1))
            } else if tick % beat == 0 {
                Line::Beat
            } else {
                Line::Part
            };
            (tick, line)
        })
        .collect()
}

/// Where the song ends, for scrolling and for "Show all": a few bars after the last thing in it.
pub fn song_end<'a>(regions: impl Iterator<Item = &'a Region>, also: Tick, bar: Tick) -> Tick {
    let last = regions.map(|r| r.start + r.len).max().unwrap_or(0);
    (last.max(also) + 8 * bar).max(24 * bar)
}

/// Where the view should go so that the playhead stays visible, or `None` if it can stay.
///
/// The view turns like a page: a moving timeline is hard to read from across the room.
pub fn follow(axis: &Axis, playhead: f64, width: f32) -> Option<f64> {
    let x = axis.x(playhead);
    let turn = width - 40.0_f32.max(width * 0.04);
    if (0.0..turn).contains(&x) {
        return None;
    }
    Some((playhead - (width * 0.08) as f64 / axis.scale).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: Tick = PPQ * 4;
    const FOUR: TimeSig = TimeSig { num: 4, den: 4 };

    fn axis(px_per_bar: f64) -> Axis {
        Axis {
            scale: px_per_bar / BAR as f64,
            from: 0.0,
        }
    }

    #[test]
    fn pixels_and_moments_are_two_ways_to_say_the_same() {
        let a = Axis {
            from: 1234.0,
            ..axis(100.0)
        };
        for x in [0.0, 17.5, 900.0] {
            assert!((a.x(a.tick(x)) - x).abs() < 0.01);
        }
    }

    #[test]
    fn zooming_keeps_the_moment_between_the_fingers() {
        let mut a = axis(100.0);
        let held = a.tick(400.0);
        a.zoom(400.0, 1.7);
        assert!((a.tick(400.0) - held).abs() < 0.01);
        assert!((a.width(BAR) - 170.0).abs() < 0.1);
        for _ in 0..100 {
            a.zoom(400.0, 2.0);
        }
        assert!(a.width(PPQ) <= 521.0, "there is a limit");
    }

    #[test]
    fn the_grid_follows_the_zoom() {
        assert_eq!(axis(40.0).step(FOUR), BAR, "far away: bars");
        assert_eq!(axis(100.0).step(FOUR), PPQ, "closer: beats");
        assert_eq!(axis(200.0).step(FOUR), PPQ / 2);
        assert_eq!(axis(400.0).step(FOUR), PPQ / 4);
        let six = TimeSig { num: 6, den: 8 };
        assert_eq!(axis(30.0).step(six), six.bar_ticks());
        assert_eq!(axis(200.0).step(six), PPQ / 2);
        assert!((0..60).all(|i| {
            let step = axis(10.0 * 1.15f64.powi(i)).step(FOUR);
            BAR % step == 0
        }));
    }

    #[test]
    fn snapping_prefers_an_edge_that_is_very_close() {
        let a = axis(100.0);
        assert_eq!(a.snap(1000.0, PPQ, []), 960);
        assert_eq!(a.snap(1000.0, PPQ, [1100, 9000]), 1100);
        assert_eq!(a.snap(1000.0, PPQ, [2000]), 960);
        assert_eq!(a.snap(-500.0, PPQ, []), 0, "not before the song");
    }

    #[test]
    fn steps_go_from_line_to_line_and_from_between_two_to_the_one_on_that_side() {
        assert_eq!(beside(BAR, BAR, 1), 2 * BAR);
        assert_eq!(beside(BAR, BAR, -1), 0);
        assert_eq!(beside(BAR + 100, BAR, 1), 2 * BAR);
        assert_eq!(beside(BAR + 100, BAR, -1), BAR);
        assert_eq!(beside(BAR + 100, BAR, -2), 0);
        assert_eq!(beside(BAR + 100, BAR, 0), BAR + 100);
        assert_eq!(beside(0, BAR, -1), 0, "not before the song");
    }

    #[test]
    fn bar_numbers_have_room_and_beats_appear_when_there_is_space() {
        for px in [2.0, 7.0, 30.0, 90.0, 700.0] {
            let a = axis(px);
            let all = lines(&a, FOUR, 0.0, a.tick(1500.0));
            assert!(all.len() < 400, "{px}: {}", all.len());
            let numbers: Vec<f32> = all
                .iter()
                .filter(|(_, l)| matches!(l, Line::Bar(Some(_))))
                .map(|(t, _)| a.x(*t as f64))
                .collect();
            assert!(numbers.windows(2).all(|w| w[1] - w[0] >= 45.0), "{px}");
            assert_eq!(all[0], (0, Line::Bar(Some(1))));
        }
        let near = lines(&axis(400.0), FOUR, 0.0, BAR as f64);
        assert_eq!(near[1], (240, Line::Part));
        assert_eq!(near[4], (960, Line::Beat));
    }

    #[test]
    fn the_view_turns_the_page_before_the_playhead_leaves() {
        let mut a = axis(100.0);
        assert_eq!(follow(&a, 0.0, 1000.0), None);
        let near_the_edge = a.tick(975.0);
        a.from = follow(&a, near_the_edge, 1000.0).expect("turns");
        assert!((60.0..140.0).contains(&a.x(near_the_edge)));
        assert_eq!(follow(&a, near_the_edge, 1000.0), None, "and rests");
        assert_eq!(follow(&a, 0.0, 1000.0), Some(0.0), "back for a new round");
    }

    #[test]
    fn the_view_cannot_get_lost() {
        let mut a = axis(100.0);
        a.from = -5000.0;
        a.confine(32 * BAR, 1000.0);
        assert_eq!(a.from, 0.0);
        a.from = 1e9;
        a.confine(32 * BAR, 1000.0);
        assert!((a.x(32.0 * BAR as f64) - 500.0 - LEAD).abs() < 1.0);
    }
}
