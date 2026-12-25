//! Turns stepped control changes into smooth curves, so knobs never click or zip.

use super::parts::ease;

/// A control value that glides to its target. Two followers in a row, so even the slope of the
/// curve has no jumps.
#[derive(Clone, Copy)]
pub struct Smooth {
    target: f32,
    mid: f32,
    now: f32,
    k: f32,
}

impl Smooth {
    /// Starts settled at `value`. A change is about 90 % done after `2 * secs`.
    pub fn new(sample_rate: f32, secs: f32, value: f32) -> Self {
        Self {
            target: value,
            mid: value,
            now: value,
            k: ease(sample_rate, secs * 0.5),
        }
    }
    pub fn set(&mut self, target: f32) {
        if target.is_finite() {
            self.target = target;
        }
    }
    /// The value for the next sample.
    #[inline]
    pub fn tick(&mut self) -> f32 {
        if !self.settled() {
            self.mid += (self.target - self.mid) * self.k;
            self.now += (self.mid - self.now) * self.k;
            // Generous enough that rounding cannot stall it at high sample rates.
            if (self.target - self.now).abs() + (self.target - self.mid).abs() < 2e-4 {
                self.snap();
            }
        }
        self.now
    }
    #[inline]
    pub fn settled(&self) -> bool {
        self.now == self.target && self.mid == self.target
    }
    #[inline]
    pub fn now(&self) -> f32 {
        self.now
    }
    pub fn target(&self) -> f32 {
        self.target
    }
    /// Take off from `value` towards the target.
    pub fn start_at(&mut self, value: f32) {
        self.mid = value;
        self.now = value;
    }
    /// Jump to the target. Only for use in silence.
    pub fn snap(&mut self) {
        self.mid = self.target;
        self.now = self.target;
    }
    /// Settled at zero: whatever this controls can be skipped.
    #[inline]
    pub fn off(&self) -> bool {
        self.target == 0.0 && self.settled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glides_without_jumps_and_arrives_exactly() {
        let mut s = Smooth::new(48000.0, 0.02, 0.0);
        s.set(1.0);
        let mut last = 0.0;
        for _ in 0..48000 {
            let v = s.tick();
            assert!(v >= last && v - last < 0.002);
            last = v;
        }
        assert_eq!(last, 1.0);
        assert!(s.settled());
        s.set(f32::NAN);
        assert_eq!(s.tick(), 1.0);
    }
}
