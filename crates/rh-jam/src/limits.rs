//! How much of something a connection may use.

use crate::Ms;

/// Fills up steadily and can be emptied at once: many in a moment, or few all the time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bucket {
    size: f64,
    per_ms: f64,
    left: f64,
    at: Option<Ms>,
}

impl Bucket {
    pub fn new(size: f64, per_second: f64) -> Self {
        Self {
            size,
            per_ms: per_second / 1000.0,
            left: size,
            at: None,
        }
    }

    /// False when there is not enough left. Then nothing is taken.
    pub fn take(&mut self, now: Ms, amount: f64) -> bool {
        let passed = (now - self.at.unwrap_or(now)).max(0.0);
        self.at = Some(now);
        self.left = (self.left + passed * self.per_ms).min(self.size);
        let enough = amount <= self.left;
        if enough {
            self.left -= amount;
        }
        enough
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_and_then_a_steady_trickle() {
        let mut bucket = Bucket::new(10.0, 5.0);
        let burst = (0..100).filter(|_| bucket.take(0.0, 1.0)).count();
        assert_eq!(burst, 10);
        let steady = (0..1000)
            .filter(|i| bucket.take(*i as f64 * 10.0, 1.0))
            .count();
        assert!((49..=51).contains(&steady), "{steady}");
        assert!(!bucket.take(1e12, 11.0), "more than it ever holds");
        assert!(bucket.take(1e12, 10.0));
    }

    #[test]
    fn time_that_stands_still_or_goes_back_gives_nothing() {
        let mut bucket = Bucket::new(1.0, 1000.0);
        assert!(bucket.take(5000.0, 1.0));
        assert!(!bucket.take(4000.0, 1.0));
        assert!(!bucket.take(4000.0, 1.0));
    }
}
