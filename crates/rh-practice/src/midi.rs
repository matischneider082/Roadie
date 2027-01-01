//! A bounded SMF reader for practice. Convert the tempo map to elapsed time before building
//! the fixed-tempo playback project, so a ritardando does not move later targets off the music.
use super::MAX_NOTES;
use rh_model::*;
use std::collections::BTreeMap;

const INVALID: &str = "Roadie cannot read this MIDI file. Export it again as a standard MIDI file, or try another one.";
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (result, rest) = self.0.split_at_checked(n).ok_or(INVALID)?;
        self.0 = rest;
        Ok(result)
    }
    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn data(&mut self) -> Result<u8, String> {
        let v = self.byte()?;
        if v > 127 {
            return Err(INVALID.into());
        }
        Ok(v)
    }
    fn number(&mut self, n: usize) -> Result<u32, String> {
        Ok(self
            .take(n)?
            .iter()
            .fold(0, |v, b| (v << 8) | u32::from(*b)))
    }
    fn vlq(&mut self) -> Result<u32, String> {
        let mut v = 0;
        for _ in 0..4 {
            let b = self.byte()?;
            v = (v << 7) | u32::from(b & 127);
            if b < 128 {
                return Ok(v);
            }
        }
        Err(INVALID.into())
    }
    fn chunk(&mut self, tag: &[u8]) -> Result<Reader<'a>, String> {
        if self.take(4)? != tag {
            return Err(INVALID.into());
        }
        let n = self.number(4)? as usize;
        Ok(Reader(self.take(n)?))
    }
}

#[derive(Default)]
struct Channel {
    program: u8,
    active: BTreeMap<u8, (u32, u8)>,
    notes: Vec<(u32, u32, u8, u8)>,
}
impl Channel {
    fn end(&mut self, key: u8, at: u32) {
        if let Some((start, velocity)) = self.active.remove(&key) {
            self.notes.push((start, at, key, velocity));
        }
    }
}

pub(super) fn read(name: String, bytes: &[u8]) -> Result<Project, String> {
    if bytes.len() > 8 << 20 {
        return Err("Choose a MIDI file up to 8 MB.".into());
    }
    let mut file = Reader(bytes);
    let mut header = file.chunk(b"MThd")?;
    let format = header.number(2)?;
    let count = header.number(2)?;
    let division = header.number(2)?;
    if format > 1
        || !(1..=128).contains(&count)
        || (format == 0 && count != 1)
        || !(1..=32767).contains(&division)
    {
        return Err(INVALID.into());
    }
    let mut total = 0;
    let mut events = 0;
    let mut sig = TimeSig::default();
    let mut tempos = BTreeMap::from([(0u32, 500_000u32)]);
    let mut tracks = Vec::new();
    for track in 0..count {
        let mut stream = file.chunk(b"MTrk")?;
        let mut channels: BTreeMap<u8, Channel> = BTreeMap::new();
        let mut label = String::new();
        let mut tick = 0u32;
        let mut status = 0;
        // Only a complete End of Track event may terminate the chunk.
        loop {
            events += 1;
            if events > 500_000 {
                return Err("This MIDI file contains too many events.".into());
            }
            tick = tick.checked_add(stream.vlq()?).ok_or(INVALID)?;
            let first = *stream.0.first().ok_or(INVALID)?;
            if first >= 128 {
                status = stream.byte()?;
            }
            match status {
                0xff => {
                    let what = stream.byte()?;
                    let len = stream.vlq()? as usize;
                    let bytes = stream.take(len)?;
                    match (what, bytes) {
                        (0x03, _) => {
                            label = String::from_utf8_lossy(&bytes[..bytes.len().min(240)])
                                .chars()
                                .filter(|c| !c.is_control())
                                .take(64)
                                .collect()
                        }
                        (0x51, [_, _, _]) => {
                            let micros = Reader(bytes).number(3)?;
                            if micros == 0 {
                                return Err(INVALID.into());
                            }
                            tempos.insert(tick, micros);
                        }
                        (0x58, [n @ 1..=16, d @ 1..=3, ..]) if tick == 0 => {
                            sig = TimeSig {
                                num: *n,
                                den: 1 << d,
                            }
                        }
                        (0x2f, []) if stream.0.is_empty() => break,
                        (0x2f, _) => return Err(INVALID.into()),
                        _ => {}
                    }
                    status = 0;
                }
                0xf0 | 0xf7 => {
                    let len = stream.vlq()? as usize;
                    stream.take(len)?;
                    status = 0;
                }
                0x80..=0xef => {
                    let kind = status >> 4;
                    let a = stream.data()?;
                    let b = if matches!(kind, 12 | 13) {
                        0
                    } else {
                        stream.data()?
                    };
                    let c = channels.entry(status & 15).or_default();
                    if kind == 8 || kind == 9 {
                        c.end(a, tick);
                        if kind == 9 && b > 0 {
                            total += 1;
                            if total > MAX_NOTES {
                                return Err("Choose a MIDI file with at most 60,000 notes.".into());
                            }
                            c.active.insert(a, (tick, b));
                        }
                    } else if kind == 12 {
                        c.program = a;
                    }
                }
                _ => return Err(INVALID.into()),
            }
        }
        for (ch, mut c) in channels {
            while let Some(&key) = c.active.keys().next() {
                c.end(key, tick);
            }
            if c.notes.is_empty() {
                continue;
            }
            if tracks.len() == MAX_TRACKS {
                return Err("Choose a MIDI file with up to 16 parts.".into());
            }
            let title = if label.trim().is_empty() {
                format!("Track {}", track + 1)
            } else {
                label.clone()
            };
            tracks.push((format!("{} · Ch {}", title, ch + 1), ch, c));
        }
    }
    if !file.0.is_empty() {
        return Err(INVALID.into());
    }
    let tempo = (60_000_000. / tempos[&0] as f32).clamp(30., 300.);
    let mut spans = Vec::new();
    let (mut last, mut seconds, mut per_tick) = (0, 0., 0.);
    for (at, micros) in tempos {
        seconds += f64::from(at - last) * per_tick;
        per_tick = f64::from(micros) / 1e6 / f64::from(division);
        spans.push((at, seconds, per_tick));
        last = at;
    }
    let position = |at: u32| {
        let (base, seconds, per_tick) = spans[spans.partition_point(|s| s.0 <= at) - 1];
        secs_to_ticks(seconds + f64::from(at - base) * per_tick, tempo).round() as Tick
    };
    let mut project = Project {
        version: PROJECT_VERSION,
        name,
        tempo,
        time_sig: sig,
        cycle: Cycle::default(),
        metronome: Metronome::default(),
        master_volume: 0.72,
        tracks: vec![],
        sections: vec![],
        next_id: 1,
    };
    let mut index = 0;
    let mut id = || {
        index += 1;
        index
    };
    for (name, ch, c) in tracks {
        let category = if ch == 9 {
            Category::Drums
        } else {
            match c.program {
                16..=23 => Category::Organ,
                24..=31 => Category::Guitar,
                32..=39 => Category::Bass,
                80..=87 => Category::Leads,
                88..=95 => Category::Pads,
                _ => Category::Keys,
            }
        };
        let patch = rh_dsp::factory_patches()
            .iter()
            .find(|p| {
                p.category == category
                    && p.layers
                        .iter()
                        .all(|l| !matches!(l.voice, VoiceParams::Live { .. }))
            })
            .ok_or("No matching sound.")?
            .clone();
        let mut notes = Vec::new();
        let mut length = 1;
        for (begin, end, key, vel) in c.notes {
            let start = position(begin);
            let len = (position(end) - start).max(1);
            length = length.max(start + len);
            if length > rh_session::MAX_TICK
                || ticks_to_secs(length as f64, tempo) > super::MAX_SECONDS
            {
                return Err("Choose a MIDI file under 30 minutes long.".into());
            }
            notes.push(Note {
                id: id(),
                start,
                len,
                key,
                vel,
                string: 0,
                bends: vec![],
                expr: vec![],
            });
        }
        notes.sort_by_key(|n| (n.start, n.key));
        let r = Region {
            id: id(),
            start: 0,
            len: length,
            content_len: length,
            name: name.clone(),
            muted: false,
            quantize: Quantize::default(),
            transpose: 0,
            notes,
        };
        project.tracks.push(Track {
            id: id(),
            name,
            patch,
            mix: Mix::default(),
            regions: vec![r],
        });
    }
    project.next_id = id();
    Ok(project)
}
