//! Playing a finished pack through the app's own sampler and measuring what comes out.
//!
//! The picture shows, over the keys from low to high: how loud each velocity is (a smooth slope is
//! good, patches and stripes are not), then tuning, attack time and where the recordings are.

use crate::{build, db, Result};
use rh_dsp::{
    bank::key_hz,
    samples::{self, Part, SampleSet},
    TrackSound,
};
use rh_model::{Category, SampledParams, VoiceParams};
use std::{fmt::Write, path::Path};

const RATE: f32 = 48_000.0;
/// Velocities played.
const VELS: [u8; 9] = [8, 20, 35, 50, 65, 80, 95, 110, 125];
/// Velocity of the notes that are looked at closely.
const FIRM: usize = 6;

/// One key at all velocities.
struct Row {
    key: u8,
    /// Loudness in dB for each of [`VELS`].
    loud: Vec<f32>,
    cents: Option<f32>,
    attack_ms: f32,
    /// Seconds for the held note to fall 40 dB, if it does within the time listened to.
    ring_secs: Option<f32>,
}

pub struct Report {
    pub text: String,
    pub warnings: Vec<String>,
    rows: Vec<Row>,
    roots: Vec<(f32, u8)>,
}

/// Play the instrument and write down what it does.
pub fn check(set: SampleSet) -> Report {
    let info = set.info.clone();
    let drums = info.category == Category::Drums;
    let note = |z: &&samples::Zone| z.part == Part::Note;
    let roots: Vec<(f32, u8)> = set
        .zones
        .iter()
        .filter(note)
        // Drums may be tuned; the key is what tells them apart.
        .map(|z| (if drums { z.keys[0] as f32 } else { z.root }, z.vels[1]))
        .collect();
    let holds = set
        .zones
        .iter()
        .filter(note)
        .any(|z| z.looped.is_some() && z.fall == 0.0);
    let bytes = set.bytes();
    let id = format!("{}-being-checked", info.id);
    let mut copy = set;
    copy.info.id = id.clone();
    let about = describe(&copy);
    samples::install(copy);
    let voice = VoiceParams::Sampled(SampledParams {
        instrument: id.clone(),
        ..SampledParams::default()
    });
    let mut keys: Vec<u8> = (info.low_key..=info.high_key).collect();
    if drums {
        keys.retain(|k| roots.iter().any(|(root, _)| root.round() as u8 == *k));
    }
    let rows: Vec<Row> = keys
        .iter()
        .map(|k| listen(&voice, info.category, *k))
        .collect();
    samples::uninstall(&id);

    let mut report = Report {
        text: format!(
            "{} ({}), {:.1} MB, {:.0} MB in memory\n{about}\n",
            info.name,
            info.id,
            info.size_mb,
            bytes as f32 / 1e6
        ),
        warnings: vec![],
        rows,
        roots,
    };
    report.judge(drums, holds);
    report
}

fn describe(set: &SampleSet) -> String {
    let count = |part: Part| set.zones.iter().filter(|z| z.part == part).count();
    let mut vels: Vec<[u8; 2]> = set.zones.iter().map(|z| z.vels).collect();
    vels.sort_unstable();
    vels.dedup();
    let rounds = set.zones.iter().map(|z| z.round).max().unwrap_or(0) as usize + 1;
    let loops = set.zones.iter().filter(|z| z.looped.is_some()).count();
    format!(
        "{} notes, {} releases, {} noises; {} velocity ranges, rounds up to {rounds}, {loops} loops; {:+.1} dB overall",
        count(Part::Note),
        count(Part::Release),
        count(Part::Noise),
        vels.len(),
        set.habits.gain_db
    )
}

fn listen(voice: &VoiceParams, category: Category, key: u8) -> Row {
    let play = |vel: u8, secs: f32| {
        let mut sound = TrackSound::new(RATE, &build::patch(voice.clone(), category));
        sound.note_on(1, key, vel);
        build::render(&mut sound, secs)
    };
    let loud = VELS
        .iter()
        .map(|vel| {
            let (l, r) = play(*vel, 0.7);
            rh_lab::loudness(&l, &r, RATE)
        })
        .collect();
    let (l, r) = play(VELS[FIRM], 5.0);
    let mono: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
    let steps: Vec<f32> = mono.chunks(96).map(rh_lab::rms).collect();
    let early = &steps[..steps.len().min(300)];
    let top = early.iter().copied().fold(0.0, f32::max);
    let attack = early.iter().position(|s| *s > 0.5 * top).unwrap_or(0);
    let long: Vec<f32> = mono.chunks(4_800).map(|c| db(rh_lab::rms(c))).collect();
    let most = long.iter().copied().fold(f32::MIN, f32::max);
    let gone = long
        .iter()
        .rposition(|l| *l > most - 40.0)
        .map_or(0, |i| i + 1);
    let measure = match category {
        Category::Guitar | Category::Bass => crate::plucked::settled,
        Category::Pads | Category::Leads | Category::Organ => crate::pitch::settled,
        _ => crate::pitch::struck,
    };
    Row {
        key,
        loud,
        cents: measure(&mono, RATE, key as f32)
            .map(|heard| (heard - key as f32) * 100.0)
            .filter(|_| category != Category::Drums),
        attack_ms: attack as f32 * 2.0,
        ring_secs: (gone < long.len()).then_some(gone as f32 * 0.1),
    }
}

impl Report {
    // Flag tuning, dynamic order, attack, loudness step, coverage, and held-sustain problems.
    fn judge(&mut self, drums: bool, holds: bool) {
        let mut warn = vec![];
        for row in &self.rows {
            let key = row.key;
            if row.loud.iter().any(|l| *l < -60.0 || !l.is_finite()) && row.loud[FIRM] < -45.0 {
                warn.push(format!("key {key}: silent or nearly so"));
            }
            if let Some(cents) = row.cents.filter(|c| c.abs() > 6.0) {
                warn.push(format!("key {key}: {cents:+.0} cents out of tune"));
            }
            for (i, pair) in row.loud.windows(2).enumerate() {
                if pair[1] < pair[0] - 1.0 {
                    let vel = VELS[i + 1];
                    warn.push(format!(
                        "key {key}: velocity {vel} is softer than {}",
                        VELS[i]
                    ));
                }
            }
            if row.attack_ms > 120.0 && !holds {
                warn.push(format!("key {key}: takes {:.0} ms to speak", row.attack_ms));
            }
            // Warn when a held instrument stops sustaining within the 5 s check window.
            if !drums && holds {
                if let Some(secs) = row.ring_secs {
                    warn.push(format!("key {key}: stops holding after {secs:.1} s"));
                }
            } else if !drums && row.ring_secs.is_some_and(|s| s < 0.5) {
                warn.push(format!(
                    "key {key}: ends after {:.1} s",
                    row.ring_secs.unwrap_or(0.0)
                ));
            }
        }
        if !drums {
            for pair in self.rows.windows(2) {
                let step = pair[1].loud[FIRM] - pair[0].loud[FIRM];
                if step.abs() > 3.0 {
                    let (a, b) = (pair[0].key, pair[1].key);
                    warn.push(format!("keys {a} and {b}: {step:+.1} dB apart"));
                }
            }
            for row in &self.rows {
                let near = |r: &(f32, u8)| (r.0 - row.key as f32).abs();
                let away = self.roots.iter().map(near).fold(f32::MAX, f32::min);
                if away > 6.0 {
                    warn.push(format!(
                        "key {}: the nearest recording is {away:.0} keys away",
                        row.key
                    ));
                }
            }
        }
        self.warnings = warn;
        self.write_table();
    }

    fn write_table(&mut self) {
        let text = &mut self.text;
        let _ = write!(
            text,
            "\n key    hz   cents  attack   rings  |  loudness (dB) at velocity"
        );
        for vel in VELS {
            let _ = write!(text, "{vel:>5} ");
        }
        for row in &self.rows {
            let cents = row.cents.map_or("    -".into(), |c| format!("{c:+5.1}"));
            let ring = row
                .ring_secs
                .map_or("  >5 s".into(), |s| format!("{s:4.1} s"));
            let hz = key_hz(row.key as f32);
            let _ = write!(
                text,
                "\n{:>4} {hz:>6.0}  {cents}  {:>4.0} ms  {ring}  |                            ",
                row.key, row.attack_ms
            );
            for loud in &row.loud {
                let _ = write!(text, "{loud:>5.0} ");
            }
        }
        text.push('\n');
    }

    /// The report as a picture.
    pub fn draw(&self, path: &Path) -> Result<()> {
        const KEY: usize = 12;
        const CELL: usize = 22;
        const PLOT: usize = 90;
        const GAP: usize = 14;
        let (count, vels) = (self.rows.len().max(1), VELS.len());
        let (w, heat) = (count * KEY + 2 * GAP, vels * CELL);
        let h = heat + 3 * PLOT + 5 * GAP;
        let mut img = Image::new(w, h);
        let column = |i: usize| GAP + i * KEY;
        for (i, row) in self.rows.iter().enumerate() {
            for (v, loud) in row.loud.iter().enumerate() {
                let y = GAP + (vels - 1 - v) * CELL;
                img.fill(column(i), y, KEY, CELL, heat_colour((loud + 60.0) / 50.0));
            }
        }
        // Tuning: 20 cents up and down around the line.
        let middle = heat + 2 * GAP + PLOT / 2;
        img.fill(GAP, middle, count * KEY, 1, [90, 90, 90]);
        // Attack time, up to 200 ms, and the roots of the recordings by velocity.
        let (attack, places) = (heat + 3 * GAP + 2 * PLOT, heat + 4 * GAP + 2 * PLOT);
        img.fill(GAP, attack, count * KEY, 1, [90, 90, 90]);
        for (i, row) in self.rows.iter().enumerate() {
            if let Some(cents) = row.cents {
                let y = middle as f32 - cents.clamp(-20.0, 20.0) * PLOT as f32 / 40.0;
                let fine = cents.abs() < 6.0;
                let colour = if fine { [120, 220, 140] } else { [240, 90, 80] };
                img.fill(column(i) + 3, y as usize - 3, KEY - 6, 6, colour);
            }
            let tall = (row.attack_ms.min(200.0) / 200.0 * PLOT as f32) as usize + 1;
            img.fill(column(i) + 2, attack - tall, KEY - 4, tall, [255, 193, 99]);
            for (_, vel) in self.roots.iter().filter(|r| r.0.round() as u8 == row.key) {
                let y = places + PLOT - 6 - *vel as usize * (PLOT - 8) / 127;
                img.fill(column(i) + 3, y, KEY - 6, 5, [110, 170, 255]);
            }
        }
        rh_lab::write_png(path, w, h, &img.rgb).map_err(|e| format!("{}: {e}", path.display()))
    }
}

struct Image {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
}

impl Image {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            rgb: vec![18; w * h * 3],
        }
    }
    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, colour: [u8; 3]) {
        for row in y..(y + h).min(self.h) {
            for column in x..(x + w).min(self.w) {
                let at = (row * self.w + column) * 3;
                self.rgb[at..at + 3].copy_from_slice(&colour);
            }
        }
    }
}

/// Dark blue through orange to white, for 0..=1.
fn heat_colour(x: f32) -> [u8; 3] {
    let x = x.clamp(0.0, 1.0);
    let part = |from: f32, to: f32| (((x - from) / (to - from)).clamp(0.0, 1.0) * 235.0) as u8 + 20;
    [
        part(0.05, 0.6),
        part(0.35, 0.95),
        part(0.0, 0.25).min(90).max(part(0.8, 1.0)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verify held instruments emit a warning when any key drops out before 5 s.
    #[test]
    fn judge_warns_when_held_key_stops_early() {
        // One key drops out at 3.2 s while its neighbour sustains across the full 5 s window.
        let mut report = Report {
            text: String::new(),
            warnings: vec![],
            rows: vec![
                Row {
                    key: 60,
                    loud: vec![
                        -40.0, -35.0, -30.0, -27.0, -24.0, -22.0, -20.0, -18.0, -16.0,
                    ],
                    cents: Some(0.0),
                    attack_ms: 20.0,
                    ring_secs: Some(3.2),
                },
                Row {
                    key: 61,
                    loud: vec![
                        -40.0, -35.0, -30.0, -27.0, -24.0, -22.0, -20.0, -18.0, -16.0,
                    ],
                    cents: Some(0.0),
                    attack_ms: 20.0,
                    ring_secs: None,
                },
            ],
            roots: vec![(60.0, 127), (61.0, 127)],
        };
        report.judge(false, true);
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("key 60: stops holding after 3.2 s")),
            "{:?}",
            report.warnings
        );
        assert!(
            !report.warnings.iter().any(|w| w.contains("key 61:")),
            "{:?}",
            report.warnings
        );
    }
}
