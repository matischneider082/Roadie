//! Left and right of a decaying note.
//!
//! With two microphones close to the strings, one note is much louder on the left, the next on the right,
//! and in some the two waves move against each other: those seem to come from nowhere and all but vanish
//! where both sides are added up, as in a phone or a television. Within a piano that is how it is; in a
//! melody it sounds like a player who keeps moving the piano.

use crate::{audio::Audio, db, gain};

/// How much of a note the comparison looks at, in seconds.
const LOOK_SECS: f32 = 2.0;

/// Turn waves that work against each other the same way round, and take away `amount`, 0..=1, of the
/// difference in level between the sides.
pub fn settle(audio: &mut Audio, amount: f32) {
    let look = ((LOOK_SECS * audio.rate) as usize).min(audio.len());
    let [left, right] = audio.sides.as_mut_slice() else {
        return;
    };
    let both: f64 = left[..look]
        .iter()
        .zip(&right[..look])
        .map(|(l, r)| *l as f64 * *r as f64)
        .sum();
    if both < 0.0 {
        right.iter_mut().for_each(|x| *x = -*x);
    }
    let off = db(rh_lab::rms(&left[..look])) - db(rh_lab::rms(&right[..look]));
    let change = 0.5 * amount.clamp(0.0, 1.0) * off.clamp(-24.0, 24.0);
    left.iter_mut().for_each(|x| *x *= gain(-change));
    right.iter_mut().for_each(|x| *x *= gain(change));
}

/// Bring the sides closer together: 1 leaves them as they are, 0 makes them the same. What both have in
/// common stays as loud as it was, so a note keeps its body on a single loudspeaker, too.
pub fn narrow(audio: &mut Audio, width: f32) {
    let width = width.clamp(0.0, 1.0);
    let [left, right] = audio.sides.as_mut_slice() else {
        return;
    };
    for (l, r) in left.iter_mut().zip(right) {
        let (middle, side) = (0.5 * (*l + *r), 0.5 * width * (*l - *r));
        (*l, *r) = (middle + side, middle - side);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(level: f32) -> Vec<f32> {
        (0..44_100)
            .map(|i| level * (i as f32 * 0.03).sin())
            .collect()
    }

    #[test]
    fn sides_agree_and_are_equally_loud() {
        let mut audio = Audio {
            rate: 44_100.0,
            sides: vec![sine(0.4), sine(-0.1)],
        };
        settle(&mut audio, 1.0);
        for (l, r) in audio.sides[0].iter().zip(&audio.sides[1]) {
            assert!((l - r).abs() < 1e-4 && l.abs() < 0.201);
        }
        settle(&mut audio, 0.0);
        assert!((rh_lab::peak(&audio.sides[0]) - 0.2).abs() < 1e-3);
    }

    #[test]
    fn narrowing_keeps_what_the_sides_have_in_common() {
        let pair = || Audio {
            rate: 44_100.0,
            sides: vec![vec![0.5, -0.2], vec![0.1, 0.4]],
        };
        let sides = |width: f32| {
            let mut audio = pair();
            narrow(&mut audio, width);
            audio.sides
        };
        let near = |a: &[Vec<f32>], b: [[f32; 2]; 2]| {
            let pairs = a.iter().flatten().zip(b.iter().flatten());
            pairs.for_each(|(x, y)| assert!((x - y).abs() < 1e-6, "{a:?}"));
        };
        near(&sides(1.0), [[0.5, -0.2], [0.1, 0.4]]);
        near(&sides(0.5), [[0.4, -0.05], [0.2, 0.25]]);
        near(&sides(0.0), [[0.3, 0.1], [0.3, 0.1]]);
        let mut one = Audio {
            rate: 44_100.0,
            sides: vec![vec![0.3]],
        };
        narrow(&mut one, 0.0);
        assert_eq!(one.sides, [[0.3]]);
    }

    #[test]
    fn one_side_stays_as_it_is() {
        let mut audio = Audio {
            rate: 44_100.0,
            sides: vec![sine(-0.4)],
        };
        let before = audio.clone();
        settle(&mut audio, 1.0);
        assert_eq!(audio, before);
    }
}
