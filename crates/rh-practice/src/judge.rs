use super::{Chart, Fit, Progress};

/// So far beyond the window a note is still taken for the one it was meant to be.
const SLIP: f64 = 0.2;

/// Inputs use the speaker clock, never a frame number or the arrival time of a UI redraw.
pub struct Judge {
    /// What is asked of the player, where the player can reach it.
    pub chart: Chart,
    /// The keys of each cue as they are in the song.
    written: Vec<Vec<u8>>,
    window: f64,
    // Remaining pitches per onset. Rhythm cues accept one key of any pitch.
    pending: Vec<u128>,
    // Those of them that were struck too early once, which costs nothing.
    early: Vec<u128>,
    cursor: usize,
    progress: Progress,
    wrong: u32,
    // Of four bars each: the notes that were hit, and those that were due so far.
    phrases: Vec<(u32, u32)>,
    last_feedback: f64,
    reached: f64,
    // Before this, a note that is not asked for costs nothing.
    free: f64,
}

fn mask(keys: &[u8]) -> u128 {
    keys.iter().fold(0, |mask, &key| {
        mask | 1u128.checked_shl(u32::from(key)).unwrap_or(0)
    })
}

/// As the page and the lanes write it: 44 is G#2.
fn name(key: u8) -> String {
    let names = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        names[usize::from(key % 12)],
        i32::from(key / 12) - 1
    )
}

impl Judge {
    pub fn new(chart: Chart) -> Self {
        let pending: Vec<u128> = chart
            .cues
            .iter()
            .map(|c| if chart.level == 0 { 1 } else { mask(&c.keys) })
            .collect();
        let phrases = chart
            .cues
            .iter()
            .map(|cue| Self::phrase(&chart, cue.time) + 1)
            .max()
            .unwrap_or(0);
        let progress = Progress {
            total: pending.iter().map(|keys| keys.count_ones()).sum(),
            weak: chart.first,
            ..Progress::default()
        };
        Self {
            window: [0.160, 0.130, 0.100, 0.080][usize::from(chart.level.min(3))],
            written: chart.cues.iter().map(|cue| cue.keys.clone()).collect(),
            early: vec![0; pending.len()],
            pending,
            cursor: 0,
            progress,
            wrong: 0,
            phrases: vec![(0, 0); phrases],
            last_feedback: -1.,
            reached: 0.,
            free: chart.count_in,
            chart,
        }
    }
    fn phrase(chart: &Chart, time: f64) -> usize {
        (((time - chart.count_in) / (4. * chart.bar) + 1e-7).floor() as usize).min(10000)
    }

    /// Brings what is still to come within reach, always from the notes as they are in the song.
    pub fn fit(&mut self, fit: &Fit) {
        if self.chart.level == 0 {
            return;
        }
        for i in self.cursor..self.pending.len() {
            // A chord that is half played stays as it is.
            if self.pending[i] != mask(&self.chart.cues[i].keys) {
                continue;
            }
            let keys = fit.keys(&self.written[i]);
            self.progress.total -= self.pending[i].count_ones();
            self.pending[i] = mask(&keys);
            self.progress.total += self.pending[i].count_ones();
            self.early[i] = 0;
            self.chart.cues[i].keys = keys;
        }
    }

    /// After a pause: when the music goes on, on a beat, once a bar has been counted in before it.
    /// At 0 the first count-in starts again. No note is lost to a pause, and none is asked for twice.
    pub fn resume(&mut self, beats: u8) -> f64 {
        self.progress.feedback.clear();
        self.last_feedback = -1.;
        let begin = self.chart.count_in;
        if self.reached < begin {
            return 0.;
        }
        self.free = self.reached;
        let open = (self.cursor..self.pending.len()).find(|&i| self.pending[i] != 0);
        let from = open.map_or(self.reached, |i| self.chart.cues[i].time.min(self.reached));
        let beat = self.chart.bar / f64::from(beats.max(1));
        let time = begin + ((from - begin) / beat + 1e-6).floor().max(0.) * beat;
        if time.is_finite() {
            time
        } else {
            begin
        }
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
            let i = self.cursor;
            if self.pending[i] != 0 {
                self.progress.streak = 0;
                self.phrases[Self::phrase(&self.chart, self.chart.cues[i].time)].1 +=
                    self.pending[i].count_ones();
                // Whoever was too early has been told what to do better.
                if self.early[i] == 0 {
                    self.feedback("Missed", self.chart.cues[i].time + self.window);
                }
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
            if time >= self.free {
                self.beside(time, key, mask);
            }
            return;
        };
        self.pending[i] &= !mask;
        self.progress.hits += 1;
        let onset = self.chart.cues[i].time;
        let phrase = &mut self.phrases[Self::phrase(&self.chart, onset)];
        phrase.0 += 1;
        phrase.1 += 1;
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

    /// Nothing within the window waits for this key.
    fn beside(&mut self, time: f64, key: u8, mask: u128) {
        let feedback = if self.chart.level == 0 {
            "Off beat".to_string()
        } else {
            let far = self.window + SLIP;
            let from = self.chart.cues.partition_point(|c| c.time < time - far);
            let mut near: Vec<usize> = (from..self.pending.len())
                .take_while(|&i| self.chart.cues[i].time <= time + far)
                .filter(|&i| self.pending[i] != 0)
                .collect();
            near.sort_by(|&a, &b| {
                let away = |i: usize| (self.chart.cues[i].time - time).abs();
                away(a).total_cmp(&away(b))
            });
            if let Some(&i) = near.iter().find(|&&i| self.pending[i] & mask != 0) {
                if i < self.cursor {
                    // It has been counted as missed already.
                    self.pending[i] &= !mask;
                    return self.feedback("Right note, too late", time);
                }
                if self.early[i] & mask == 0 {
                    self.early[i] |= mask;
                    return self.feedback("Right note, too early", time);
                }
            }
            near.first()
                .and_then(|&i| {
                    (0..128u8)
                        .filter(|&due| self.pending[i] >> due & 1 != 0 && due != key)
                        .min_by_key(|due| due.abs_diff(key))
                })
                .map_or("Extra note".to_string(), |due| {
                    format!("Wrong note, {} was due", name(due))
                })
        };
        self.progress.streak = 0;
        self.wrong += 1;
        self.feedback(&feedback, time);
    }

    pub fn advance(&mut self, time: f64) -> Progress {
        // Leave time for microphone pitch confirmation and queued MIDI events.
        let finished = time >= self.chart.duration;
        self.expire(if finished { f64::INFINITY } else { time - 0.18 });
        self.reached = self.reached.max(time);
        if (time - self.last_feedback).abs() > 0.7 {
            self.progress.feedback.clear();
        }
        // Whoever stops early is not measured by what was still to come.
        let due: u32 = self.phrases.iter().map(|phrase| phrase.1).sum();
        self.progress.accuracy = (100.0 * f64::from(self.progress.hits)
            / f64::from((due + self.wrong).max(1)))
        .round() as u8;
        if let Some((index, _)) = self
            .phrases
            .iter()
            .enumerate()
            .filter(|(_, p)| p.1 > 0)
            .min_by_key(|(_, p)| u64::from(p.0) * 1_000_000 / u64::from(p.1))
        {
            self.progress.weak = self.chart.first + index as u32 * 4;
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
