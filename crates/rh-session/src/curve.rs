//! Bend and envelope lines.
//!
//! A guitar sends hundreds of bend messages a second. They are stored as a few points joined by
//! straight lines that stay within a hair of what was played. Before its first point a line rests:
//! at 0 for bends, at 1 for the envelope.

use rh_model::*;

pub const BEND_REST: f32 = 0.0;
pub const EXPR_REST: f32 = 1.0;
/// Two hundredths of a semitone; nobody hears that.
const BEND_TOLERANCE: f32 = 0.02;
const EXPR_TOLERANCE: f32 = 0.02;
/// After this much silence a new value is a jump, not the end of a long slide.
const PAUSE: Tick = 40;
const JUMP: Tick = 8;

/// Append a value that arrived `at` this time. Works for ticks and for milliseconds.
pub fn extend(points: &mut Vec<Point>, at: Tick, value: f32, rest: f32) {
    if !value.is_finite() {
        return;
    }
    let at = at.max(0);
    let last = points.last().copied();
    if last.is_none() && (value - rest).abs() < 1e-3 {
        return;
    }
    match points.last_mut() {
        Some(p) if at <= p.at + 2 => {
            p.value = value;
            return;
        }
        _ => {}
    }
    let from = last.unwrap_or(Point { at: 0, value: rest });
    if at - from.at > PAUSE {
        points.push(Point {
            at: at - JUMP,
            value: from.value,
        });
    } else if last.is_none() && at > 0 {
        points.push(from);
    }
    points.push(Point { at, value });
}

/// Start a line `by` later, keeping the shape of the rest.
pub fn cut_start(points: &mut Vec<Point>, by: Tick) {
    let passed = points.partition_point(|p| p.at <= by);
    points.drain(..passed.saturating_sub(1));
    points.iter_mut().for_each(|p| p.at = (p.at - by).max(0));
}

pub fn thin(note: &mut Note) {
    note.bends = simplify(&note.bends, BEND_TOLERANCE, BEND_REST);
    note.expr = simplify(&note.expr, EXPR_TOLERANCE, EXPR_REST);
}

/// Keep only the points needed for the line to pass within `tolerance` of every original one.
///
/// Walks along while a straight line from the last kept point can still satisfy all points passed,
/// narrowing the range of slopes that do.
fn simplify(points: &[Point], tolerance: f32, rest: f32) -> Vec<Point> {
    if points.iter().all(|p| (p.value - rest).abs() <= tolerance) {
        return vec![];
    }
    let mut kept = vec![points[0]];
    let mut anchor = points[0];
    let mut last = points[0];
    let (mut lo, mut hi) = (f32::NEG_INFINITY, f32::INFINITY);
    for &p in &points[1..] {
        let slope = |from: Point, value: f32| (value - from.value) / (p.at - from.at).max(1) as f32;
        let direct = slope(anchor, p.value);
        if direct < lo || direct > hi {
            kept.push(last);
            anchor = last;
            (lo, hi) = (f32::NEG_INFINITY, f32::INFINITY);
        }
        lo = lo.max(slope(anchor, p.value - tolerance));
        hi = hi.min(slope(anchor, p.value + tolerance));
        last = p;
    }
    if last.at > anchor.at {
        kept.push(last);
    }
    kept
}

/// The value of a line at a moment.
#[cfg(test)]
pub fn value_at(points: &[Point], at: Tick, rest: f32) -> f32 {
    let i = points.partition_point(|p| p.at <= at);
    match (i.checked_sub(1).map(|i| points[i]), points.get(i)) {
        (None, _) => rest,
        (Some(a), None) => a.value,
        (Some(a), Some(b)) => {
            a.value + (b.value - a.value) * (at - a.at) as f32 / (b.at - a.at) as f32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vibrato_shrinks_but_keeps_its_shape() {
        let wave = |at: Tick| 1.0 + 0.4 * (at as f32 / 170.0 * std::f32::consts::TAU).sin();
        let mut raw = vec![];
        for at in (0..4000).step_by(7) {
            extend(&mut raw, at, wave(at), BEND_REST);
        }
        let thin = simplify(&raw, BEND_TOLERANCE, BEND_REST);
        assert!(
            thin.len() * 5 < raw.len() * 2,
            "{} of {}",
            thin.len(),
            raw.len()
        );
        for at in (20..3990).step_by(7) {
            assert!((value_at(&thin, at, BEND_REST) - wave(at)).abs() < 0.03);
        }
    }

    #[test]
    fn a_hammer_on_stays_a_jump() {
        let mut raw = vec![];
        extend(&mut raw, 1000, 2.0, BEND_REST);
        extend(&mut raw, 3000, 0.0, BEND_REST);
        let line = simplify(&raw, BEND_TOLERANCE, BEND_REST);
        for (at, value) in [(0, 0.0), (980, 0.0), (1000, 2.0), (2900, 2.0), (3000, 0.0)] {
            assert_eq!(value_at(&line, at, BEND_REST), value, "at {at}: {line:?}");
        }
    }

    #[test]
    fn a_straight_note_has_no_points() {
        let mut raw = vec![];
        for at in 0..300 {
            extend(
                &mut raw,
                at * 9,
                if at % 2 == 0 { 0.012 } else { -0.012 },
                BEND_REST,
            );
        }
        assert_eq!(simplify(&raw, BEND_TOLERANCE, BEND_REST), vec![]);
        assert_eq!(simplify(&[], BEND_TOLERANCE, BEND_REST), vec![]);
    }

    #[test]
    fn cutting_the_start_keeps_the_current_value() {
        let mut line = vec![
            Point { at: 0, value: 1.0 },
            Point { at: 50, value: 2.0 },
            Point {
                at: 200,
                value: 0.0,
            },
        ];
        cut_start(&mut line, 80);
        assert_eq!(
            line,
            [
                Point { at: 0, value: 2.0 },
                Point {
                    at: 120,
                    value: 0.0
                }
            ]
        );
    }
}
