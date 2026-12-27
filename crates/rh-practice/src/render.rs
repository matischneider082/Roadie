//! Prepare bounded, mono playback on a worker. Only the finished samples reach the audio
//! callback. Incoming live notes keep the musician's normal stereo signal path.
use super::{Chart, Settings, Song, Source};
use rh_engine::{prepare, Engine};
use rh_model::{secs_to_ticks, EngineCmd, InputConfig};
use rh_practice_audio::{stretch, Audio};
use std::f32::consts::TAU;

impl Song {
    pub fn render(&self, settings: &Settings, rate: u32) -> Result<Vec<f32>, String> {
        let chart = self.chart(settings)?;
        if !(8_000..=192_000).contains(&rate) || chart.duration * f64::from(rate) > 48_000_000. {
            return Err("Choose a shorter section to practise at this speed.".into());
        }
        let frames = |time: f64| (time * f64::from(rate)).round() as usize;
        let mut out = vec![0.; frames(chart.duration)];
        let beginning = frames(chart.count_in);
        let play = &mut out[beginning..];
        let start = self.start(settings);
        let speed = f64::from(settings.speed) / 100.;
        match &self.source {
            Source::Score(project, indices) => {
                let mut score = rh_session::engine_project(project, None, InputConfig::default());
                score.cycle.on = false;
                score.metronome.on = false;
                let selected = indices[settings.part];
                let solo = score.tracks.iter().any(|t| t.mix.solo);
                let from = secs_to_ticks(start, project.tempo).round() as i64;
                for (i, track) in score.tracks.iter_mut().enumerate() {
                    if i == selected {
                        track.mix.mute = settings.guide == 0.;
                        track.mix.volume *= settings.guide.cbrt();
                    } else {
                        track.mix.mute |= solo && !track.mix.solo;
                    }
                    track.mix.solo = false;
                    // Flatten the practice speed into the timeline, including bends and envelopes.
                    // This keeps 50% of a slow song below the normal editing tempo minimum.
                    for event in &mut track.events {
                        event.tick = (event.tick as f64 / speed).round() as i64;
                    }
                }
                score.tracks.retain(|t| !t.mix.mute && !t.events.is_empty());
                if !score.tracks.is_empty() {
                    let sr = rate as f32;
                    let mut engine = Engine::new(sr);
                    for cmd in [
                        EngineCmd::Load { project: score },
                        EngineCmd::Seek {
                            tick: (from as f64 / speed).round() as i64,
                        },
                        EngineCmd::Play,
                    ] {
                        engine.apply(prepare(cmd, sr));
                    }
                    let (mut left, mut right) = ([0.; 1024], [0.; 1024]);
                    for chunk in play.chunks_mut(1024) {
                        let n = chunk.len();
                        engine.process(&mut left[..n], &mut right[..n]);
                        for (i, v) in chunk.iter_mut().enumerate() {
                            *v = 0.38 * (left[i] + right[i]);
                        }
                        while engine.take_garbage().is_some() {}
                        while engine.poll_event().is_some() {}
                    }
                }
            }
            Source::Recording(audio) => {
                let index = |t: f64| {
                    ((t * f64::from(audio.rate)).round() as usize).min(audio.samples.len())
                };
                let end = start + (chart.duration - chart.count_in - 0.35) * speed;
                let section = Audio {
                    samples: audio.samples[index(start)..index(end)].to_vec(),
                    rate: audio.rate,
                };
                let slowed = if settings.speed == 100 {
                    section
                } else {
                    stretch(&section, speed as f32)
                };
                for (i, v) in play.iter_mut().enumerate() {
                    let at = i as f64 * f64::from(slowed.rate) / f64::from(rate);
                    let j = at as usize;
                    let Some(a) = slowed.samples.get(j) else {
                        break;
                    };
                    let b = slowed.samples.get(j + 1).unwrap_or(a);
                    *v = 0.65 * (a + (b - a) * (at - j as f64) as f32);
                }
                if settings.level > 0 && settings.guide > 0. {
                    guide(&mut out, &chart, rate, settings.guide);
                }
            }
        }
        for i in 0..self.beats {
            let t = chart.count_in * f64::from(i) / f64::from(self.beats);
            tone(
                &mut out,
                rate,
                t,
                0.055,
                if i == 0 { 1180. } else { 840. },
                0.28,
            );
        }
        if settings.level == 0 {
            for cue in &chart.cues {
                tone(&mut out, rate, cue.time, 0.04, 780., settings.guide * 0.17);
            }
        }
        let fade = (rate / 200) as usize;
        let end = frames(chart.duration - 0.35);
        for (i, sample) in out.iter_mut().enumerate() {
            if i >= beginning {
                let edge = (i - beginning).min(end.saturating_sub(i)).min(fade);
                *sample *= edge as f32 / fade as f32;
            }
            *sample = if sample.is_finite() {
                sample.clamp(-0.95, 0.95)
            } else {
                0.
            };
        }
        Ok(out)
    }
}

fn guide(out: &mut [f32], chart: &Chart, rate: u32, volume: f32) {
    for cue in &chart.cues {
        for &key in &cue.keys {
            let hz = 440.0 * ((f32::from(key) - 69.) / 12.).exp2();
            tone(
                out,
                rate,
                cue.time,
                cue.duration.clamp(0.065, 0.45),
                hz,
                volume * 0.16 / (cue.keys.len() as f32).sqrt(),
            );
        }
    }
}

fn tone(out: &mut [f32], rate: u32, at: f64, seconds: f64, hz: f32, level: f32) {
    let start = (at * f64::from(rate)).round() as usize;
    let n = (seconds * f64::from(rate)) as usize;
    let step = TAU * hz / rate as f32;
    if let Some(tail) = out.get_mut(start..) {
        for (i, v) in tail.iter_mut().take(n).enumerate() {
            let gain = (1. - i as f32 / n as f32).powi(2);
            *v += (i as f32 * step).sin() * gain * level;
        }
    }
}
