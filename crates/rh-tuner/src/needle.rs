//! What makes a tuner pleasant to follow: a needle that is quick when far away and calm when close,
//! a strobe, and a green light that does not flicker.

/// Cents either side that count as in tune, and how far a tuned string may wander before it no
/// longer does.
pub const CLOSE: f64 = 2.0;
pub const WANDER: f64 = 3.5;
/// Seconds a string must stay close.
pub const HOLD: f64 = 0.4;

/// Seconds the needle takes to cover most of the way, when far from its goal and when near.
const QUICK: f64 = 0.045;
const CALM: f64 = 0.22;
/// Cents of distance at which it changes from one to the other.
const NEAR: f64 = 3.0;
/// The strobe turns once a second for this many cents.
const CENTS_PER_TURN: f64 = 20.0;
/// Faster than this it would seem to run backwards on a screen.
const MOST_TURNS: f64 = 6.0;
/// A longer gap between two frames means that nobody was looking.
const LONGEST_FRAME: f64 = 0.1;

#[derive(Clone, Copy, Debug, Default)]
pub struct Needle {
    pub cents: f64,
    /// 0..1.
    pub strobe: f64,
    /// Seconds spent close to the target.
    held: f64,
    pub tuned: bool,
}

impl Needle {
    /// Start on another string, without sweeping across from the last one.
    pub fn place(&mut self, cents: f64) {
        self.cents = cents;
        self.held = 0.0;
        self.tuned = false;
    }

    /// One frame. `steady` is false while the pitch is still on the move, when being close to the
    /// target is no more than passing through.
    pub fn follow(&mut self, goal: f64, steady: bool, secs: f64) {
        let secs = secs.clamp(0.0, LONGEST_FRAME);
        let distance = goal - self.cents;
        let nearness = 1.0 / (1.0 + (distance / NEAR).powi(2));
        let time = QUICK + (CALM - QUICK) * nearness;
        self.cents += distance * (1.0 - (-secs / time).exp());

        let turns = (self.cents / CENTS_PER_TURN).clamp(-MOST_TURNS, MOST_TURNS);
        self.strobe = (self.strobe + turns * secs).rem_euclid(1.0);

        let off = self.cents.abs();
        if self.tuned {
            self.tuned = off <= WANDER;
            if !self.tuned {
                self.held = 0.0;
            }
        } else if off <= CLOSE && steady {
            self.held += secs;
            self.tuned = self.held >= HOLD - 1e-6;
        } else {
            // One stray reading costs a little time, not all of it.
            self.held = (self.held - 2.0 * secs).max(0.0);
        }
    }

    /// Progress towards being tuned, 0..=1.
    pub fn hold(&self) -> f64 {
        if self.tuned {
            1.0
        } else {
            (self.held / HOLD).min(1.0)
        }
    }

    pub fn close(&self) -> bool {
        self.held > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1.0 / 60.0;

    fn run(needle: &mut Needle, goal: f64, secs: f64) {
        for _ in 0..(secs / FRAME).round() as usize {
            needle.follow(goal, true, FRAME);
        }
    }

    #[test]
    fn covers_a_long_way_fast_and_shrugs_off_small_wobbles() {
        let mut needle = Needle::default();
        run(&mut needle, 40.0, 0.15);
        assert!(needle.cents > 34.0, "{}", needle.cents);
        run(&mut needle, 40.0, 1.0);
        let mut most: f64 = 0.0;
        for i in 0..240 {
            let wobble = if i / 2 % 2 == 0 { 1.0 } else { -1.0 };
            needle.follow(40.0 + wobble, true, FRAME);
            most = most.max((needle.cents - 40.0).abs());
        }
        assert!(most < 0.2, "{most}");
    }

    #[test]
    fn the_light_needs_time_and_then_stays_on() {
        let mut needle = Needle::default();
        needle.place(1.0);
        run(&mut needle, 1.0, 0.3);
        assert!(!needle.tuned && needle.close());
        assert!((0.6..0.9).contains(&needle.hold()));
        run(&mut needle, 1.0, 0.15);
        assert!(needle.tuned && needle.hold() == 1.0);
        run(&mut needle, 3.2, 3.0);
        assert!(needle.tuned, "a little drift is no news");
        run(&mut needle, 4.0, 3.0);
        assert!(!needle.tuned);
        run(&mut needle, 2.6, 3.0);
        assert!(!needle.tuned, "coming back takes more than staying");
    }

    #[test]
    fn passing_through_is_not_being_in_tune() {
        let mut needle = Needle::default();
        needle.place(0.0);
        for _ in 0..120 {
            needle.follow(0.0, false, FRAME);
        }
        assert!(!needle.tuned && !needle.close());
    }

    #[test]
    fn the_strobe_rises_when_sharp_and_stands_still_in_tune() {
        let turns = |cents: f64| {
            let mut needle = Needle::default();
            needle.place(cents);
            let (mut turned, mut last) = (0.0, needle.strobe);
            for _ in 0..60 {
                needle.follow(cents, true, FRAME);
                let step = (needle.strobe - last + 0.5).rem_euclid(1.0) - 0.5;
                turned += step;
                last = needle.strobe;
            }
            turned
        };
        assert!((turns(10.0) - 0.5).abs() < 1e-6);
        assert!((turns(-20.0) + 1.0).abs() < 1e-6);
        assert_eq!(turns(0.0), 0.0);
        assert!((turns(4000.0) - MOST_TURNS).abs() < 1e-6);
    }
}
