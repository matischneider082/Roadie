//! Level meters that jump up and fall slowly.

use crate::{theme, ui::widgets::paint::Lines};
use eframe::egui::{lerp, Painter, Rangef, Ui};

/// Remembers how far the bars have fallen.
#[derive(Clone, Copy, Debug, Default)]
pub struct Meter([f32; 2]);

/// A linear peak as a share of the meter: silence is 0, full scale is 1, evenly in decibels.
pub fn loudness(peak: f32) -> f32 {
    const RANGE: f32 = 54.0;
    if peak < 1e-4 {
        return 0.0;
    }
    ((20.0 * peak.log10() + RANGE) / RANGE).clamp(0.0, 1.0)
}

impl Meter {
    /// Take the newest peaks and return the shares to draw.
    pub fn follow(&mut self, ui: &Ui, peaks: [f32; 2]) -> [f32; 2] {
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        for (shown, peak) in self.0.iter_mut().zip(peaks) {
            *shown = loudness(peak).max(*shown - dt * 0.9);
        }
        if self.0 != [0.0; 2] {
            theme::keep_moving(ui.ctx());
        }
        self.0
    }
}

/// Too loud from here on.
const HOT: f32 = 0.97;

/// A thin line that grows to the right.
pub fn paint_across(painter: &Painter, x: Rangef, y: f32, level: f32) {
    let ink = if level >= HOT {
        theme::IVORY
    } else {
        theme::QUIET
    };
    let mut lines = Lines::new(painter);
    lines.across(x, y, 2.0, theme::HAIR);
    if level > 0.0 {
        lines.across(x.min..=lerp(x, level), y, 2.0, ink);
    }
    lines.paint(painter);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_is_in_decibels() {
        assert_eq!(loudness(0.0), 0.0);
        assert_eq!(loudness(1.0), 1.0);
        assert!((loudness(0.5) - loudness(0.25) - (loudness(0.25) - loudness(0.125))).abs() < 1e-3);
    }
}
