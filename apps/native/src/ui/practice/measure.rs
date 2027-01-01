//! How long a pluck takes until Roadie knows about it, from plucking along with eight clicks.

use super::{input::close, sound::Sound};
use crate::{
    host::ear::{Ear, Report},
    studio::Studio,
};
use rh_practice::Mic;
use std::time::Instant;

pub(super) const CLICKS: usize = 8;
/// Seconds from one click to the next, and before the first one, as a hand has to get to the string.
const APART: f64 = 0.6;
const LEAD: f64 = 1.2;
/// So many plucks have to agree as closely as a steady hand can, before they say anything about the microphone.
const ENOUGH: usize = 4;
const CLOSE: f64 = 0.06;

pub(super) struct Measure {
    ear: Option<Ear>,
    mic: Mic,
    /// It begins once the microphone is open.
    clicks: Option<Sound>,
    late: [Option<f64>; CLICKS],
}

/// Milliseconds, and how many plucks say so.
pub(super) type Measured = Result<(i32, usize), String>;

impl Drop for Measure {
    fn drop(&mut self) {
        close(self.ear.take());
    }
}

impl Measure {
    pub fn begin(studio: &Studio, microphone: Option<String>) -> Self {
        Self {
            ear: Some(studio.practice_ear(microphone)),
            mic: Mic::default(),
            clicks: None,
            late: [None; CLICKS],
        }
    }

    /// Clicks that a pluck was heard with.
    pub fn heard(&self) -> usize {
        self.late.iter().flatten().count()
    }

    /// Once per picture. It answers when it is done.
    pub fn follow(&mut self, studio: &mut Studio) -> Option<Measured> {
        let ear = self.ear.as_mut()?;
        while let Some(report) = ear.next_report() {
            match report {
                Report::Failed(trouble) => return Some(Err(trouble.explain())),
                Report::Listening(_) if self.clicks.is_none() => {
                    let clicks = studio.practice_rate().and_then(|rate| {
                        Sound::start(studio.practice_player(), clicks(rate), rate)
                    });
                    if clicks.is_none() {
                        return Some(Err(super::NO_OUTPUT.into()));
                    }
                    self.clicks = clicks;
                }
                _ => {}
            }
        }
        let clicks = self.clicks.as_ref();
        let (now, at) = (Instant::now(), clicks.map_or(0.0, Sound::at) - LEAD);
        while let Some((sound, when)) = ear.next_heard() {
            let time = at - now.saturating_duration_since(when).as_secs_f64();
            let pluck = self.mic.hear(time, sound.pluck, sound.hz, sound.clarity);
            if let (Some((onset, _)), true) = (pluck, clicks.is_some()) {
                note(&mut self.late, onset);
            }
        }
        clicks
            .is_some_and(Sound::is_over)
            .then(|| judge(&self.late))
    }
}

/// A pluck that was heard so long after the first click belongs to the click before it, or to one that comes just after
/// it. Only the first one for each click counts.
fn note(late: &mut [Option<f64>; CLICKS], onset: f64) {
    let earliest = f64::from(*super::input::Input::DELAY.start()) / 1000.0 - 0.05;
    let click = ((onset - earliest) / APART).floor();
    if (0.0..CLICKS as f64).contains(&click) {
        late[click as usize].get_or_insert(onset - click * APART);
    }
}

/// What most plucks agree on. A slip or a second pluck does not count.
fn judge(late: &[Option<f64>; CLICKS]) -> Measured {
    const AGAIN: &str = "once with each click, and measure again.";
    let plucks: Vec<f64> = late.iter().flatten().copied().collect();
    if plucks.len() < ENOUGH {
        let heard = match plucks.len() {
            0 => "no pluck".to_owned(),
            1 => "only one pluck".to_owned(),
            few => format!("only {few} plucks"),
        };
        return Err(format!(
            "Roadie heard {heard}. Play louder or closer to the microphone, {AGAIN}"
        ));
    }
    let middle = median(&plucks);
    let agree = |late: &&f64| (**late - middle).abs() <= CLOSE;
    let agreeing: Vec<f64> = plucks.iter().filter(agree).copied().collect();
    if agreeing.len() < ENOUGH {
        return Err(format!(
            "Your plucks were too uneven to measure. Pluck {AGAIN}"
        ));
    }
    let delay = (median(&agreeing) * 1000.0 / 5.0).round() as i32 * 5;
    let range = super::input::Input::DELAY;
    Ok((delay.clamp(*range.start(), *range.end()), agreeing.len()))
}

fn median(numbers: &[f64]) -> f64 {
    let mut sorted = numbers.to_vec();
    sorted.sort_by(f64::total_cmp);
    let half = sorted.len() / 2;
    if sorted.len() % 2 == 0 {
        (sorted[half - 1] + sorted[half]) / 2.0
    } else {
        sorted[half]
    }
}

/// Clicks like those of the count-in.
fn clicks(rate: u32) -> Vec<f32> {
    let rate = f64::from(rate);
    let mut samples = vec![0.0; (rate * (LEAD + CLICKS as f64 * APART)) as usize];
    let long = 0.055 * rate;
    for click in 0..CLICKS {
        let from = (rate * (LEAD + click as f64 * APART)).round() as usize;
        for (i, sample) in samples[from..].iter_mut().take(long as usize).enumerate() {
            let at = i as f64;
            let wave = (std::f64::consts::TAU * 840.0 * at / rate).sin();
            *sample = (0.28 * (1.0 - at / long).powi(2) * wave) as f32;
        }
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured(plucks: &[f64]) -> Measured {
        let mut late = [None; CLICKS];
        plucks.iter().for_each(|at| note(&mut late, *at));
        judge(&late)
    }

    #[test]
    fn eight_plucks_say_how_late_the_microphone_is() {
        let steady: Vec<f64> = (0..8).map(|i| f64::from(i) * APART + 0.083).collect();
        assert_eq!(measured(&steady), Ok((85, 8)));
        // One slip and one missing click say nothing about the microphone.
        let mut slip = steady.clone();
        slip[2] += 0.2;
        slip.remove(6);
        assert_eq!(measured(&slip), Ok((85, 6)));
        // A second pluck on the same click does not count, and neither does one before the clicks or after them.
        let mut twice = steady.clone();
        twice.insert(3, steady[2] + 0.1);
        twice.extend([-0.9, 5.4]);
        assert_eq!(measured(&twice), Ok((85, 8)));
        // Whoever plucks ahead of the click.
        let early: Vec<f64> = steady.iter().map(|at| at - 0.2).collect();
        assert_eq!(measured(&early), Ok((-115, 8)));
    }

    #[test]
    fn too_few_or_uneven_plucks_say_what_to_do() {
        let heard = |plucks: &[f64]| measured(plucks).unwrap_err();
        assert!(heard(&[]).starts_with("Roadie heard no pluck."));
        assert!(heard(&[0.1]).starts_with("Roadie heard only one pluck."));
        assert!(heard(&[0.1, 0.7, 1.3]).starts_with("Roadie heard only 3 plucks."));
        let uneven = [0.0, 0.75, 1.2, 2.1, 2.4, 3.3, 3.6, 4.45];
        assert!(heard(&uneven).starts_with("Your plucks were too uneven"));
    }

    #[test]
    fn the_clicks_leave_time_to_get_to_the_string() {
        let samples = clicks(48_000);
        let first = samples
            .iter()
            .position(|sample| sample.abs() > 0.01)
            .unwrap();
        assert!((first as f64 / 48_000.0 - LEAD).abs() < 0.002);
        let loud = |from: f64| {
            let from = (from * 48_000.0) as usize;
            samples[from..from + 2_000].iter().any(|s| s.abs() > 0.2)
        };
        for click in 0..CLICKS {
            assert!(loud(LEAD + click as f64 * APART), "{click}");
        }
    }
}
