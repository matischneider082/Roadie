//! Local, read-only practice runs. No Session actions or recording transport are involved.
mod fit;
mod judge;
mod midi;
mod render;

pub use fit::{Fit, Reach};
pub use judge::{Judge, Mic};
use rh_model::{ticks_to_secs, PracticeSong, Project};
pub use rh_model::{
    PracticeChart as Chart, PracticeCue as Cue, PracticePart as Part, PracticeProgress as Progress,
    PracticeSettings as Settings,
};
use rh_practice_audio::{analyse, decode, Audio};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

pub const MAX_BYTES: usize = 96 << 20;
const MAX_NOTES: usize = 60_000;
const MAX_SECONDS: f64 = 30.0 * 60.0;
const EMPTY: &str = "This song has no notes yet. Record something first, or choose another song.";

#[derive(Clone)]
enum Source {
    Score(Arc<Project>, Vec<usize>),
    Recording(Arc<Audio>),
}

#[derive(Clone)]
pub struct Song {
    data: PracticeSong,
    source: Source,
}
impl Deref for Song {
    type Target = PracticeSong;
    fn deref(&self) -> &Self::Target {
        &self.data
    }
}
impl DerefMut for Song {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.data
    }
}

// A stable local key, never sent to a service or used as a file name.
fn identity(bytes: &[u8]) -> String {
    let value = bytes.iter().fold(0xcbf29ce484222325u64, |acc, b| {
        (acc ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    });
    format!("p1-{value:016x}")
}

/// What a level asks for of the notes that are struck together, in order.
fn asked(keys: &[u8], level: u8) -> Vec<u8> {
    let mut keys: Vec<u8> = keys.iter().copied().filter(|key| *key < 128).collect();
    keys.sort_unstable();
    keys.dedup();
    match level {
        1 => keys.split_off(keys.len().saturating_sub(1)),
        2 => {
            keys.truncate(3);
            keys
        }
        _ => keys,
    }
}

fn group(out: &mut Vec<Cue>, time: f64, duration: f64, key: u8) {
    if let Some(last) = out.last_mut().filter(|c| (time - c.time).abs() < 0.001) {
        if !last.keys.contains(&key) {
            last.keys.push(key);
        }
        last.duration = last.duration.max(duration);
    } else {
        out.push(Cue {
            time,
            duration,
            keys: vec![key],
        });
    }
}

impl Song {
    pub fn from_project(project: &Project) -> Result<Self, String> {
        let mut parts = Vec::new();
        let mut indices = Vec::new();
        let mut count = 0u64;
        let mut duration: f64 = 0.0;
        let mut fingerprint = Vec::new();
        fingerprint.extend(project.tempo.to_le_bytes());
        fingerprint.extend([project.time_sig.num, project.time_sig.den]);
        for (index, track) in project.tracks.iter().enumerate() {
            count += rh_session::cost(&track.regions).notes;
            if count > MAX_NOTES as u64 {
                return Err("Choose a shorter arrangement with at most 60,000 notes.".into());
            }
            let mut notes = Vec::new();
            // Overlapping regions can interleave the individual attacks of two strums.
            let mut heard = rh_session::heard(track, project.tempo, 0, rh_session::MAX_TICK);
            heard.sort_by_key(|n| (n.chord, n.key));
            for n in heard {
                let time = ticks_to_secs(n.chord as f64, project.tempo);
                let end = ticks_to_secs(n.end as f64, project.tempo);
                duration = duration.max(end);
                group(&mut notes, time, end - time, n.key);
                fingerprint.extend(n.chord.to_le_bytes());
                fingerprint.extend([index as u8, n.key]);
            }
            if !notes.is_empty() {
                indices.push(index);
                parts.push(Part {
                    name: track.name.clone(),
                    notes,
                });
            }
        }
        if parts.is_empty() {
            return Err(EMPTY.into());
        }
        if duration > MAX_SECONDS {
            return Err("Choose a section under 30 minutes long.".into());
        }
        let data = PracticeSong {
            name: project.name.clone(),
            id: identity(&fingerprint),
            bpm: project.tempo * f32::from(project.time_sig.den) / 4.0,
            beats: project.time_sig.num,
            offset: 0.0,
            duration,
            estimated: false,
            parts,
        };
        Ok(Self {
            data,
            source: Source::Score(Arc::new(project.clone()), indices),
        })
    }

    pub fn open(name: &str, bytes: &[u8]) -> Result<Self, String> {
        if bytes.is_empty() || bytes.len() > MAX_BYTES {
            return Err("Choose a non-empty file up to 96 MB.".into());
        }
        let ext = name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let title: String = name
            .rsplit_once('.')
            .map_or(name, |v| v.0)
            .chars()
            .filter(|c| !c.is_control())
            .take(100)
            .collect();
        match ext.as_str() {
            "mid" | "midi" => Self::from_project(&midi::read(title, bytes)?),
            "json" => {
                let json = std::str::from_utf8(bytes).map_err(|_| "Choose a Roadie song file.")?;
                let (project, _) = rh_session::read_project(json)?;
                Self::from_project(&project)
            }
            "wav" | "mp3" => {
                let audio = decode(bytes)?;
                if audio.samples.iter().all(|v| v.abs() < 0.0001) {
                    return Err("This recording is silent. Choose another file.".into());
                }
                let analysis = analyse(&audio);
                let duration = audio.samples.len() as f64 / f64::from(audio.rate);
                let mut notes = Vec::new();
                for n in analysis
                    .notes
                    .into_iter()
                    .filter(|n| n.confidence >= 0.5)
                    .take(MAX_NOTES)
                {
                    group(&mut notes, n.time, n.duration, n.key);
                }
                let data = PracticeSong {
                    name: title,
                    id: identity(bytes),
                    bpm: analysis.bpm.clamp(30., 300.),
                    beats: 4,
                    offset: analysis.offset.clamp(0., duration),
                    duration,
                    estimated: true,
                    parts: vec![Part {
                        name: "Estimated notes".into(),
                        notes,
                    }],
                };
                Ok(Self {
                    data,
                    source: Source::Recording(Arc::new(audio)),
                })
            }
            _ => Err("Choose a Roadie song, MIDI, WAV or MP3 file.".into()),
        }
    }

    fn bar(&self) -> f64 {
        f64::from(self.beats) * 60. / f64::from(self.bpm)
    }
    pub fn bars(&self) -> u32 {
        ((self.duration - self.offset) / self.bar() - 1e-8)
            .ceil()
            .max(1.) as u32
    }
    fn start(&self, settings: &Settings) -> f64 {
        self.offset + f64::from(settings.first.saturating_sub(1)) * self.bar()
    }

    pub fn chart(&self, settings: &Settings) -> Result<Chart, String> {
        let part = self
            .parts
            .get(settings.part)
            .ok_or("Choose a playable part.")?;
        if !(15.0..=600.0).contains(&self.bpm)
            || !self.offset.is_finite()
            || self.offset < 0.
            || self.offset >= self.duration
            || !(1..=16).contains(&self.beats)
            || !(50..=110).contains(&settings.speed)
            || settings.level > 3
            || !(0.0..=1.0).contains(&settings.guide)
            || settings.first == 0
            || settings.first > self.bars()
            || (settings.last != 0
                && (settings.last < settings.first || settings.last > self.bars()))
        {
            return Err("Check the tempo, speed and bar range.".into());
        }
        let speed = f64::from(settings.speed) / 100.;
        let start = self.start(settings);
        let end = if settings.last == 0 {
            self.duration
        } else {
            self.duration
                .min(self.offset + f64::from(settings.last) * self.bar())
        };
        let bar = self.bar() / speed;
        let beat = bar / f64::from(self.beats);
        let duration = bar + (end - start) / speed;
        // A short tail lets the last attack land even if its release is at the very end.
        let mut chart = Chart {
            cues: vec![],
            count_in: bar,
            bar,
            duration: duration + 0.35,
            first: settings.first,
            level: settings.level,
        };
        if settings.level == 0 {
            let mut time = bar;
            while time < duration - 0.001 {
                chart.cues.push(Cue {
                    time,
                    duration: beat * 0.25,
                    keys: vec![],
                });
                time += beat;
            }
        } else {
            if part.notes.len() > MAX_NOTES {
                return Err("This part has too many notes.".into());
            }
            if self.estimated
                && part
                    .notes
                    .windows(2)
                    .any(|pair| pair[0].time > pair[1].time)
            {
                return Err("Check the order of the edited notes.".into());
            }
            let mut previous = f64::NEG_INFINITY;
            for note in &part.notes {
                if !note.time.is_finite()
                    || (self.estimated && !(0.0..self.duration).contains(&note.time))
                    || !note.duration.is_finite()
                    || note.duration <= 0.
                    || note.keys.is_empty()
                    || note.keys.len() > 128
                    || note.keys.iter().any(|k| *k > 127)
                {
                    return Err("Check the edited notes.".into());
                }
                if note.time + 1e-7 < start || note.time >= end {
                    continue;
                }
                let time = bar + (note.time - start).max(0.) / speed;
                let gap = match settings.level {
                    1 => beat * 0.8,
                    2 => beat * 0.35,
                    _ => 0.,
                };
                if time < previous + gap {
                    continue;
                }
                chart.cues.push(Cue {
                    time,
                    duration: (note.duration / speed).min(duration - time),
                    keys: asked(&note.keys, settings.level),
                });
                previous = time;
            }
        }
        if chart.cues.is_empty() {
            return Err("No clear notes in this section. Try Rhythm or another section.".into());
        }
        Ok(chart)
    }
}
