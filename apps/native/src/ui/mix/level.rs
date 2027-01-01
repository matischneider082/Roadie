//! Loudness in decibels, and meters that move like meters.

use eframe::egui::{Id, Ui};
use rh_model::{fader_gain, EngineStatus, TrackId};
use std::collections::HashMap;

/// Marks beside a fader.
pub const MARKS: [f32; 6] = [6.0, 0.0, -6.0, -12.0, -24.0, -48.0];
/// The quietest thing worth drawing.
const FLOOR: f32 = -60.0;
/// The top of the scale; the fader's top is +6 dB as well.
const TOP: f32 = 6.0;

pub fn decibels(gain: f32) -> f32 {
    if gain <= 1e-5 {
        f32::NEG_INFINITY
    } else {
        20.0 * gain.log10()
    }
}

/// The loudness of a fader position in words: `-3.2 dB`, `0 dB`, `Off`.
pub fn fader_words(position: f32) -> String {
    words(decibels(fader_gain(position)))
}

pub fn words(db: f32) -> String {
    if db < -80.0 {
        return "Off".into();
    }
    let db = (db * 10.0).round() / 10.0;
    if db == 0.0 {
        "0 dB".into()
    } else if db > 0.0 {
        format!("+{db:.1} dB")
    } else {
        // A real minus sign is as wide as the plus.
        format!("\u{2212}{:.1} dB", -db)
    }
}

/// The fader position with this loudness: the inverse of [`fader_gain`].
pub fn fader_position(db: f32) -> f32 {
    let p = if db >= 0.0 {
        0.8 + db / 6.0 * 0.2
    } else {
        0.8 * 10f32.powf(db / 60.0)
    };
    p.clamp(0.0, 1.0)
}

/// Where a level is drawn, as a share of the scale. The meter shares the fader's scale, so that a
/// mark means the same for both.
pub fn share(gain: f32) -> f32 {
    let db = decibels(gain);
    if db <= FLOOR {
        0.0
    } else {
        fader_position(db.min(TOP))
    }
}

/// A level that jumps up and falls slowly, with a mark that stays at the peak for a while.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meter {
    /// Linear gain.
    pub level: f32,
    pub peak: f32,
    held_for: f32,
}

impl Meter {
    /// Decibels per second.
    const FALL: f32 = 26.0;
    const HOLD: f32 = 1.4;

    pub fn feed(&mut self, now: f32, dt: f32) {
        let fall = 10f32.powf(-Self::FALL * dt / 20.0);
        self.level = now.max(self.level * fall);
        if now >= self.peak {
            (self.peak, self.held_for) = (now, 0.0);
        } else {
            self.held_for += dt;
            if self.held_for > Self::HOLD {
                self.peak = (self.peak * fall).max(self.level);
            }
        }
        if self.level < 2e-4 {
            self.level = 0.0;
        }
        if self.peak < 2e-4 {
            self.peak = 0.0;
        }
    }

    pub fn moving(&self) -> bool {
        self.peak > 0.0
    }
}

pub const TOO_LOUD: &str = "Too loud";
pub const ABOUT_TOO_LOUD: &str =
    "The loudest moments are held back. Turn Main down, or some of the tracks.";

/// Whether the whole song is too loud, or was just now; `peaks` are the newest ones of it. Nothing louder than a certain
/// peak leaves the engine: it presses the loudest moments down to that, which can be heard, and nobody would look for
/// the reason at a meter.
pub fn too_loud(ui: &Ui, peaks: [f32; 2]) -> bool {
    /// What was held back has this peak.
    const HELD_BACK: f32 = 0.96;
    /// Long enough to be read between two strokes of a drum.
    const STAYS: f64 = 3.0;
    let now = ui.input(|i| i.time);
    let id = Id::unique("too loud until");
    if peaks.into_iter().any(|peak| peak >= HELD_BACK) {
        ui.ctx().data_mut(|d| d.insert_temp(id, now + STAYS));
    }
    let until: Option<f64> = ui.ctx().data(|d| d.get_temp(id));
    let left = until.map_or(0.0, |until| until - now);
    if left > 0.0 {
        ui.ctx().request_repaint_after_secs(left as f32 + 0.01);
    }
    left > 0.0
}

/// The meters of all tracks and the master.
#[derive(Default)]
pub struct Meters {
    tracks: HashMap<TrackId, Meter>,
    pub master: [Meter; 2],
    last: Option<f64>,
}

impl Meters {
    /// Call once per frame. Returns true while something is still falling.
    pub fn feed(&mut self, status: &EngineStatus, now: f64) -> bool {
        let dt = self.last.map_or(0.0, |t| (now - t) as f32).clamp(0.0, 0.25);
        if self.last.replace(now) == Some(now) {
            return self.moving();
        }
        for (meter, peak) in self.master.iter_mut().zip(status.master_peak) {
            meter.feed(peak, dt);
        }
        for track in status.tracks.iter().filter(|t| t.id != 0) {
            self.tracks
                .entry(track.id)
                .or_default()
                .feed(track.peak, dt);
        }
        self.tracks
            .retain(|id, _| status.tracks.iter().any(|t| t.id == *id));
        self.moving()
    }

    pub fn track(&self, id: TrackId) -> Meter {
        self.tracks.get(&id).copied().unwrap_or_default()
    }

    fn moving(&self) -> bool {
        self.master.iter().any(Meter::moving) || self.tracks.values().any(Meter::moving)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_matches_the_fader() {
        assert_eq!(fader_words(0.8), "0 dB");
        assert_eq!(fader_words(1.0), "+6.0 dB");
        assert_eq!(fader_words(0.0), "Off");
        assert_eq!(fader_words(0.5), "\u{2212}12.2 dB");
        for db in [-48.0, -24.0, -12.0, -6.0, 0.0, 3.0, 6.0] {
            let there = decibels(fader_gain(fader_position(db)));
            assert!((there - db).abs() < 0.01, "{db}: {there}");
        }
        let marks: Vec<f32> = MARKS.iter().map(|db| fader_position(*db)).collect();
        assert!(marks.windows(2).all(|w| w[0] - w[1] > 0.05), "{marks:?}");
        assert_eq!(share(1.0), 0.8);
        assert_eq!(share(0.0), 0.0);
        assert_eq!(share(9.0), 1.0);
    }

    #[test]
    fn a_meter_jumps_up_and_falls_slowly_while_its_peak_waits() {
        let mut m = Meter::default();
        m.feed(0.5, 0.016);
        assert_eq!((m.level, m.peak), (0.5, 0.5));
        for _ in 0..30 {
            m.feed(0.0, 1.0 / 60.0);
        }
        assert!((0.08..0.2).contains(&m.level), "{}", m.level);
        assert_eq!(m.peak, 0.5);
        for _ in 0..600 {
            m.feed(0.0, 1.0 / 60.0);
        }
        assert!(!m.moving(), "comes to rest, so the window can too");
    }
}
