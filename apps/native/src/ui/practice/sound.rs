//! Something short to hear outside of a run: a bar of a recording, or the clicks that measure a delay.

use crate::host::practice::{Clock, Player};
use std::sync::{atomic::Ordering, Arc};

/// It ends with this value.
pub(super) struct Sound {
    clock: Arc<Clock>,
    rate: u32,
    length: f64,
}

impl Sound {
    pub fn start(player: &mut Player, samples: Vec<f32>, rate: u32) -> Option<Self> {
        let length = samples.len() as f64 / f64::from(rate.max(1));
        let clock = player.start(samples, rate)?;
        Some(Self {
            clock,
            rate,
            length,
        })
    }

    /// Seconds of it that were heard.
    pub fn at(&self) -> f64 {
        self.clock.seconds(self.rate)
    }

    pub fn is_over(&self) -> bool {
        self.at() >= self.length
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.clock.stop.store(true, Ordering::Release);
    }
}
