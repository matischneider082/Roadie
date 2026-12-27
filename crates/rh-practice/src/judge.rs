use super::{Chart, Progress};

/// Inputs use the speaker clock, never a frame number or the arrival time of a UI redraw.
pub struct Judge {
    pub chart: Chart,
    window: f64,
    // Remaining pitches per onset. Rhythm cues accept one key of any pitch.
    pending: Vec<u128>,
    cursor: usize,
    progress: Progress,
    wrong: u32,
    phrases: Vec<(u32, u32)>,
    last_feedback: f64,
}

impl Judge {
    pub fn new(chart: Chart) -> Self {
        let pending: Vec<u128> = chart
            .cues
            .iter()
            .map(|c| {
                if chart.level == 0 {
                    1
                } else {
                    c.keys.iter().fold(0, |mask, &key| {
                        mask | 1u128.checked_shl(u32::from(key)).unwrap_or(0)
                    })
                }
            })
            .collect();
        let mut phrases = Vec::new();
        let mut total = 0;
        for (i, cue) in chart.cues.iter().enumerate() {
            let phrase = Self::phrase(&chart, cue.time);
            phrases.resize(phrase + 1, (0, 0));
            let count = pending[i].count_ones();
            phrases[phrase].1 += count;
            total += count;
        }
        let progress = Progress {
            total,
            weak: chart.first,
            ..Progress::default()
        };
        Self {
            window: [0.160, 0.130, 0.100, 0.080][usize::from(chart.level.min(3))],
            chart,
            pending,
            cursor: 0,
            progress,
            wrong: 0,
            phrases,
            last_feedback: -1.,
        }
    }
    fn phrase(chart: &Chart, time: f64) -> usize {
        (((time - chart.count_in) / (4. * chart.bar) + 1e-7).floor() as usize).min(10000)
    }

    fn feedback(&mut self, text: &str, now: f64) {
        self.progress.feedback.clear();
        self.progress.feedback.push_str(text);
        self.last_feedback = now;
    }

    fn expire(&mut self, now: f64) {
        while self.cursor < self.pending.len()
            && self.chart.cues[self.cursor].time + self.window < now
        {
            if self.pending[self.cursor] != 0 {
                self.progress.streak = 0;
                self.feedback("Missed", self.chart.cues[self.cursor].time + self.window);
            }
            self.cursor += 1;
        }
    }

    pub fn hit(&mut self, time: f64, key: u8) {
        if !time.is_finite()
            || key > 127
            || time < self.chart.count_in - self.window
            || time >= self.chart.duration
        {
            return;
        }
        self.expire(time);
        let mask = if self.chart.level == 0 {
            1
        } else {
            1u128 << key
        };
        let mut found = None;
        let mut nearest = self.window + 1e-9;
        for i in self.cursor..self.pending.len() {
            let delta = self.chart.cues[i].time - time;
            if delta > self.window + 1e-9 {
                break;
            }
            if self.pending[i] & mask != 0 && delta.abs() < nearest {
                nearest = delta.abs();
                found = Some(i);
            }
        }
        let Some(i) = found else {
            // The first cue has the same early window as the others. Unrelated notes
            // played while counting in still have no effect on the score.
            if time < self.chart.count_in {
                return;
            }
            self.progress.streak = 0;
            self.wrong += 1;
            self.feedback(
                if self.chart.level == 0 {
                    "Off beat"
                } else {
                    "Try again"
                },
                time,
            );
            return;
        };
        self.pending[i] &= !mask;
        self.progress.hits += 1;
        let onset = self.chart.cues[i].time;
        self.phrases[Self::phrase(&self.chart, onset)].0 += 1;
        if self.pending[i] == 0 {
            self.progress.streak += 1;
            self.progress.best = self.progress.best.max(self.progress.streak);
        }
        let feedback = if nearest <= self.window * 0.45 {
            "In time"
        } else if time < onset {
            "Early"
        } else {
            "Late"
        };
        self.feedback(feedback, time);
    }

    pub fn advance(&mut self, time: f64) -> Progress {
        // Leave time for microphone pitch confirmation and queued MIDI events.
        let finished = time >= self.chart.duration;
        self.expire(if finished { f64::INFINITY } else { time - 0.18 });
        if time - self.last_feedback > 0.7 {
            self.progress.feedback.clear();
        }
        self.progress.accuracy = (100.0 * f64::from(self.progress.hits)
            / f64::from((self.progress.total + self.wrong).max(1)))
        .round() as u8;
        if finished {
            if let Some((index, _)) = self
                .phrases
                .iter()
                .enumerate()
                .filter(|(_, p)| p.1 > 0)
                .min_by_key(|(_, p)| u64::from(p.0) * 1_000_000 / u64::from(p.1))
            {
                self.progress.weak = self.chart.first + index as u32 * 4;
            }
        }
        self.progress.clone()
    }
}

/// PitchFinder reports a pluck before it can reliably identify its pitch, especially on bass.
/// Preserve that timestamp and consume the attack once, even if the string rings for seconds.
#[derive(Default)]
pub struct Mic {
    pluck: Option<u32>,
    pending: Option<f64>,
}
impl Mic {
    pub fn hear(&mut self, time: f64, pluck: u32, hz: f32, clarity: f32) -> Option<(f64, u8)> {
        if !time.is_finite() {
            return None;
        }
        if self.pluck != Some(pluck) {
            self.pluck = Some(pluck);
            self.pending = Some(time);
        }
        let onset = self.pending?;
        if time - onset > 0.18 || !(27.0..=1500.0).contains(&hz) || !(0.72..=1.0).contains(&clarity)
        {
            return None;
        }
        self.pending = None;
        let pitch = (69.0 + 12.0 * (hz / 440.0).log2()).round() as u8;
        Some((onset, pitch))
    }
}
