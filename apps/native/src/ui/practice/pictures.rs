//! The page as it looks at one moment, for pictures of it without a device, a file or somebody who plays.

use super::{
    input::Way,
    run::{self, Rounds, Run, Turn},
    Practice, NO_OUTPUT,
};
use crate::studio::Studio;
use rh_practice::{Settings, Song};

impl crate::ui::Ui {
    /// Beside the four that always were there.
    pub(crate) const PRACTICE_STATES: [&'static str; 11] = [
        "counting",
        "keys",
        "rhythm",
        "rounds",
        "listening",
        "paused",
        "interrupted",
        "silent",
        "detour",
        "microphone",
        "recording",
    ];

    /// Detached screenshot scene, using the same score and screens as a run.
    pub(crate) fn picture_practice(&mut self, studio: &mut Studio, state: &str) {
        let page = self.practice.insert(Practice::default());
        if state == "chooser" {
            return;
        }
        let song = if state == "recording" {
            Song::open("Kitchen take.wav", &recording())
        } else {
            Song::from_project(&studio.view().project)
        };
        let Ok(song) = song else {
            return;
        };
        page.settings = Settings {
            part: 1.min(song.parts.len().saturating_sub(1)),
            level: if state == "rhythm" { 0 } else { 1 },
            speed: 80,
            guide: 0.65,
            ..Settings::default()
        };
        page.input.keys = matches!(state, "keys" | "counting");
        if matches!(state, "microphone" | "listening") {
            page.input.way = Way::Mic;
        }
        page.repeat = state == "rounds";
        if song.estimated {
            page.original = Some(song.clone());
        }
        page.song = Some(song);
        if matches!(state, "setup" | "microphone" | "recording") {
            return;
        }
        let Some(run) = page.pretend(studio, state) else {
            return;
        };
        page.run = Some(run);
        match state {
            "paused" | "interrupted" => {
                let why = if state == "paused" { "" } else { NO_OUTPUT };
                page.run.iter_mut().for_each(|run| run.pause(why.into()));
            }
            "results" | "silent" | "detour" => {
                page.finish(false, studio);
                if let (Some((_, finished)), "detour") = (&mut page.result, state) {
                    finished.turn.from = Some(page.settings);
                    (finished.turn.settings.first, finished.turn.settings.last) = (5, 8);
                }
            }
            _ => {}
        }
    }
}

impl Practice {
    /// A run in its fourth bar, in which most notes went well.
    fn pretend(&mut self, studio: &mut Studio, state: &str) -> Option<Run> {
        let turn = Turn {
            settings: self.settings,
            from: None,
            loops: self.repeat,
        };
        let rate = studio.practice_rate()?;
        let ready = run::silent(self.song.as_mut()?, turn, rate).ok()?;
        let mut run = Run::begin(ready, studio.practice_player())?;
        if matches!(state, "counting" | "silent") {
            return Some(run);
        }
        let chart = run.judge.chart.clone();
        let to = match state {
            "results" | "detour" => chart.duration,
            _ => chart.count_in + 3.53 * chart.bar,
        };
        let due = chart.cues.iter().take_while(|cue| cue.time < to);
        for (i, cue) in due.enumerate().filter(|(i, _)| i % 5 != 3) {
            run.follow(cue.time);
            let late = if i % 4 == 2 { 0.07 } else { 0.01 };
            let keys = if cue.keys.is_empty() {
                &[60][..]
            } else {
                &cue.keys
            };
            keys.iter()
                .for_each(|key| run.strike(cue.time + late, *key));
        }
        // The last one is hit while the picture is taken.
        run.jump(to - 0.25 * chart.bar);
        if state == "rounds" {
            let last = run.progress();
            run.rounds = Some(Rounds {
                count: 3,
                best: 91,
                last,
            });
        }
        Some(run)
    }
}

/// Twelve seconds of a melody that is nobody's, as a file.
fn recording() -> Vec<u8> {
    const RATE: u32 = 22_050;
    const KEYS: [u8; 8] = [57, 60, 64, 62, 60, 57, 55, 57];
    let step = RATE as usize / 2;
    let mut samples = Vec::new();
    for key in KEYS.iter().cycle().take(24) {
        let hz = 440.0 * 2.0_f64.powf((f64::from(*key) - 69.0) / 12.0);
        for i in 0..step {
            let at = i as f64 / f64::from(RATE);
            let fade = (at / 0.01).min(1.0) * (-3.0 * at).exp();
            let wave = (std::f64::consts::TAU * hz * at).sin();
            samples.push((wave * fade * 0.7 * f64::from(i16::MAX)) as i16);
        }
    }
    let data = samples.len() as u32 * 2;
    let mut file = Vec::with_capacity(44 + data as usize);
    file.extend(b"RIFF");
    file.extend((36 + data).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend([1, 0, 1, 0]);
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 2).to_le_bytes());
    file.extend([2, 0, 16, 0]);
    file.extend(b"data");
    file.extend(data.to_le_bytes());
    samples
        .iter()
        .for_each(|sample| file.extend(sample.to_le_bytes()));
    file
}
