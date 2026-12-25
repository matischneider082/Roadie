//! How picking strength becomes loudness.

use crate::picking::Picking;
use rh_model::PickFeel;

/// Where every note lands with [`PickFeel::Even`].
const EVEN: u8 = 96;

/// Map a picked velocity (1..=127) to the one a sound should play. `string` is 1..=6, or 0.
pub(crate) fn shape(vel: u8, string: u8, feel: PickFeel, picking: &Picking) -> u8 {
    match feel {
        PickFeel::Auto => picking.loudness(vel, string).round().clamp(1.0, 127.0) as u8,
        PickFeel::Natural => vel.clamp(1, 127),
        PickFeel::Even => EVEN,
        PickFeel::Soft => curve(vel, 0.6),
        PickFeel::Firm => curve(vel, 1.6),
    }
}

/// A slide or hammer-on takes over a string that is ringing already. The guitar measures only the
/// little the finger added, so the new note gets some of what the old one had left.
pub(crate) fn carried_on(loud: u8, before: u8, rang_for: f64) -> u8 {
    /// Share of the old note's loudness, and what each second of ringing takes off it.
    const SHARE: f32 = 0.55;
    const FADE_PER_SEC: f32 = 8.0;
    /// Never more than this on top of what was measured.
    const LIFT: f32 = 18.0;
    let carried = f32::from(before) * SHARE - FADE_PER_SEC * rang_for.clamp(0.0, 10.0) as f32;
    let lifted = carried.min(f32::from(loud) + LIFT);
    loud.max(lifted.max(1.0) as u8)
}

fn curve(vel: u8, power: f32) -> u8 {
    let x = f32::from(vel.min(127)) / 127.0;
    (x.powf(power) * 127.0).round().clamp(1.0, 127.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shaped(vel: u8, feel: PickFeel) -> u8 {
        shape(vel, 0, feel, &Picking::new())
    }

    #[test]
    fn curves_keep_order_and_ends() {
        for feel in [PickFeel::Soft, PickFeel::Natural, PickFeel::Firm] {
            let mapped: Vec<u8> = (1..=127).map(|v| shaped(v, feel)).collect();
            assert!(
                mapped.windows(2).all(|w| w[0] <= w[1]),
                "{feel:?} must never go backwards"
            );
            assert!(mapped[0] >= 1);
            assert_eq!(mapped[126], 127);
        }
    }

    #[test]
    fn soft_lifts_firm_holds_back_even_is_flat() {
        assert!(shaped(30, PickFeel::Soft) > 45);
        assert_eq!(shaped(30, PickFeel::Natural), 30);
        assert!(shaped(60, PickFeel::Firm) < 45);
        assert_eq!(shaped(5, PickFeel::Even), shaped(120, PickFeel::Even));
    }

    #[test]
    fn a_slide_keeps_a_ringing_string_alive_without_accenting_it() {
        assert_eq!(carried_on(30, 90, 0.3), 47);
        assert!(carried_on(30, 90, 3.0) < 40, "it has nearly rung out");
        assert_eq!(
            carried_on(70, 90, 0.3),
            70,
            "a firm hammer-on speaks for itself"
        );
        assert_eq!(carried_on(30, 40, 9.0), 30);
        assert!(carried_on(5, 120, 0.0) < 30);
    }
}
