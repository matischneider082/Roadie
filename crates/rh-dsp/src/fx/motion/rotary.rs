//! Two-rotor speaker cabinet: a treble horn and a bass drum turning opposite ways past two
//! microphones. Motion below 0.5 turns them slowly, above it fast, and the heavier drum takes
//! longer to follow.

use super::Modulator;
use crate::fx::parts::{ease, sin_turn, Line, OnePole, Phase, Svf};

/// Where the two microphones stand, in turns away from straight ahead.
const MICS: [f32; 2] = [-0.17, 0.17];
/// Resting path to the microphones, long enough for the doppler swing.
const PATH_MS: f32 = 1.1;

pub struct Rotary {
    split: Svf,
    horn: Rotor,
    drum: Rotor,
    horn_line: Line,
    drum_line: Line,
    /// Darkens each microphone as the horn turns away from it.
    shade: [OnePole; 2],
    shade_coef: f32,
    per_ms: f32,
    per_hz: f32,
}

struct Rotor {
    phase: Phase,
    /// Turns per second, right now.
    speed: f32,
    speed_up: f32,
    slow_down: f32,
}

impl Rotor {
    #[inline]
    fn turn(&mut self, target: f32, per_hz: f32) -> f32 {
        let k = if target > self.speed {
            self.speed_up
        } else {
            self.slow_down
        };
        self.speed += (target - self.speed) * k;
        self.phase.step(self.speed * per_hz)
    }
}

fn horn_speed(amount: f32) -> f32 {
    if amount > 0.5 {
        6.2 + 0.8 * amount
    } else {
        0.65 + 0.4 * amount
    }
}

fn drum_speed(amount: f32) -> f32 {
    if amount > 0.5 {
        5.2 + 0.7 * amount
    } else {
        0.55 + 0.35 * amount
    }
}

impl Rotary {
    pub fn new(sample_rate: f32, amount: f32) -> Self {
        let per_ms = sample_rate / 1000.0;
        let rotor = |speed, up, down| Rotor {
            phase: Phase::default(),
            speed,
            speed_up: ease(sample_rate, up),
            slow_down: ease(sample_rate, down),
        };
        Self {
            // With this damping the two bands add up to a flat response.
            split: Svf::new(sample_rate, 800.0, 0.5),
            horn: rotor(horn_speed(amount), 0.55, 0.8),
            drum: rotor(drum_speed(amount), 1.7, 1.3),
            horn_line: Line::new((3.0 * per_ms) as usize),
            drum_line: Line::new((3.0 * per_ms) as usize),
            shade: Default::default(),
            shade_coef: OnePole::coef(sample_rate, 2_200.0),
            per_ms,
            per_hz: 1.0 / sample_rate,
        }
    }
}

impl Modulator for Rotary {
    #[inline]
    fn tick(&mut self, l: f32, r: f32, amount: f32) -> (f32, f32) {
        let still = 1.0 - amount;
        let depth = 1.0 - still * still * still * still;
        let horn = self.horn.turn(horn_speed(amount), self.per_hz);
        let drum = self.drum.turn(drum_speed(amount), self.per_hz);

        let (low, high) = self.split.split(0.5 * (l + r));
        self.horn_line.push(-high);
        self.drum_line.push(low);

        let mut out = [0.0; 2];
        for (i, y) in out.iter_mut().enumerate() {
            // 1 when the rotor points at this microphone, -1 when it points away.
            let facing = sin_turn(horn + MICS[i] + 0.25);
            let path = PATH_MS - 0.42 * depth * facing;
            let horn = self.horn_line.read(path * self.per_ms);
            let away = 0.5 - 0.5 * facing;
            let dull = self.shade[i].low(horn, self.shade_coef);
            let horn = horn + (dull - horn) * 0.55 * depth * away;
            // Squaring makes the horn flash past and linger behind, as it does in the room.
            let horn = horn * (1.0 - depth * (0.62 * away * (0.6 + 0.4 * away)));

            // The drum turns the other way.
            let facing = sin_turn(MICS[i] - drum + 0.25);
            let path = PATH_MS - 0.2 * depth * facing;
            let drum = self.drum_line.read(path * self.per_ms);
            let drum = drum * (1.0 - 0.36 * depth * (0.5 - 0.5 * facing));
            // Makeup for the time each rotor spends facing away.
            *y = horn * (1.0 + 0.62 * depth) + drum * (1.0 + 0.3 * depth);
        }
        (out[0], out[1])
    }
    fn clear(&mut self) {
        self.split.reset();
        self.horn_line.clear();
        self.drum_line.clear();
        self.shade = Default::default();
    }
    fn skip(&mut self, frames: usize, amount: f32) {
        // Coasting: coarse steps are fine when nobody can hear them.
        let n = frames as f32;
        for (rotor, target) in [
            (&mut self.horn, horn_speed(amount)),
            (&mut self.drum, drum_speed(amount)),
        ] {
            let k = if target > rotor.speed {
                rotor.speed_up
            } else {
                rotor.slow_down
            };
            rotor.speed += (target - rotor.speed) * (k * n).min(1.0);
            rotor.phase.step(rotor.speed * self.per_hz * n);
        }
    }
}
