//! Standard MIDI File export, format 1.
//!
//! Tracks without bends use one channel. Tracks with bends are written as MPE, each note on a
//! channel of its own with a bend range of 48, so that every string keeps its own bends after
//! import into another program.

use crate::compile::{compile, note_of};
use rh_model::*;
use std::collections::HashMap;

/// Channels are counted from 0 here.
const DRUMS: u8 = 9;
/// MPE member channels 2 to 15, without the one that many players reserve for drums.
const MEMBERS: [u8; 13] = [1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14];
/// How many member channels the MPE zone declares: 2 to 15.
const ZONE: u8 = 14;
const BEND_RANGE: f32 = 48.0;
const CENTRE: u16 = 0x2000;

pub fn export(project: &Project) -> Vec<u8> {
    let mut chunks = vec![conductor(project)];
    // One channel per track, stepping around the drum channel. They repeat after fifteen tracks.
    let mut channels = (0..16).filter(|c| *c != DRUMS).cycle();
    for track in &project.tracks {
        let is_drums = track.patch.category == Category::Drums;
        let channel = if is_drums {
            DRUMS
        } else {
            channels.next().unwrap_or(0)
        };
        chunks.push(write_track(track, channel));
    }
    let mut out = b"MThd\0\0\0\x06\0\x01".to_vec();
    out.extend((chunks.len() as u16).to_be_bytes());
    out.extend((PPQ as u16).to_be_bytes());
    for chunk in chunks {
        out.extend(b"MTrk");
        out.extend((chunk.len() as u32).to_be_bytes());
        out.extend(chunk);
    }
    out
}

/// Collects one track chunk. Events must come in order.
#[derive(Default)]
struct Chunk {
    bytes: Vec<u8>,
    at: Tick,
}

impl Chunk {
    fn event(&mut self, tick: Tick, data: &[u8]) {
        let delta = (tick - self.at).clamp(0, 0x0FFF_FFFF) as u32;
        self.at = self.at.max(tick);
        write_length(&mut self.bytes, delta);
        self.bytes.extend(data);
    }

    fn meta(&mut self, tick: Tick, kind: u8, data: &[u8]) {
        let mut event = vec![0xFF, kind];
        write_length(&mut event, data.len() as u32);
        event.extend(data);
        self.event(tick, &event);
    }

    fn control(&mut self, channel: u8, number: u8, value: u8) {
        self.event(self.at, &[0xB0 | channel, number, value]);
    }

    /// Set a registered parameter, then let go of it so that stray data entry cannot change it.
    fn parameter(&mut self, channel: u8, number: u8, value: u8) {
        for (number, value) in [
            (101, 0),
            (100, number),
            (6, value),
            (38, 0),
            (101, 127),
            (100, 127),
        ] {
            self.control(channel, number, value);
        }
    }

    fn finish(mut self, tick: Tick) -> Vec<u8> {
        self.meta(tick.max(self.at), 0x2F, &[]);
        self.bytes
    }
}

/// Seven bits per byte, high bit set on all but the last.
fn write_length(out: &mut Vec<u8>, value: u32) {
    for shift in [21, 14, 7] {
        if value >> shift > 0 {
            out.push((value >> shift) as u8 & 0x7F | 0x80);
        }
    }
    out.push(value as u8 & 0x7F);
}

fn conductor(p: &Project) -> Vec<u8> {
    let mut chunk = Chunk::default();
    chunk.meta(0, 0x03, p.name.as_bytes());
    let TimeSig { num, den } = p.time_sig;
    let clocks_per_click = if den == 8 && num % 3 == 0 {
        36
    } else {
        96 / den.max(1)
    };
    chunk.meta(
        0,
        0x58,
        &[num, den.max(1).ilog2() as u8, clocks_per_click, 8],
    );
    let micros = (60_000_000.0 / p.tempo as f64).round() as u32;
    chunk.meta(0, 0x51, &micros.to_be_bytes()[1..]);
    chunk.finish(0)
}

/// The General MIDI instrument that comes closest, for players without our sounds.
fn program(category: Category) -> u8 {
    match category {
        Category::Keys => 4,
        Category::Organ => 16,
        Category::Guitar => 24,
        Category::Bass => 33,
        Category::Pads => 89,
        Category::Leads => 80,
        Category::Drums => 0,
    }
}

fn write_track(track: &Track, channel: u8) -> Vec<u8> {
    let events = compile(&track.regions);
    let has_bends = events
        .iter()
        .any(|e| matches!(e.ev, PerfEvent::Bend { .. }));
    let mpe = has_bends && channel != DRUMS;
    let mut chunk = Chunk::default();
    chunk.meta(0, 0x03, track.name.as_bytes());
    let channels = if mpe { MEMBERS.to_vec() } else { vec![channel] };
    if mpe {
        chunk.parameter(0, 6, ZONE);
        for member in 1..=ZONE {
            chunk.parameter(member, 0, BEND_RANGE as u8);
        }
    }
    for &channel in &channels {
        chunk.event(0, &[0xC0 | channel, program(track.patch.category)]);
    }
    let mut voices = Voices::new(channels, mpe);
    // The bend a note starts with has to be in place before the note is.
    let mut starts_bent = HashMap::new();
    let mut on_at = HashMap::new();
    for e in &events {
        match e.ev {
            PerfEvent::On { note, .. } => {
                on_at.insert(note, e.tick);
            }
            PerfEvent::Bend { note, semis } if on_at.get(&note) == Some(&e.tick) => {
                starts_bent.insert(note, semis);
            }
            _ => {}
        }
    }
    for e in &events {
        let bend = starts_bent.get(&note_of(&e.ev)).copied().unwrap_or(0.0);
        voices.play(&mut chunk, e, bend);
    }
    let end = track.regions.last().map_or(0, crate::regions::end);
    chunk.finish(end)
}

/// Which note sounds on which channel.
struct Voices {
    channels: Vec<Voice>,
    mpe: bool,
    /// Channel index and key of every sounding note.
    notes: HashMap<NoteId, (usize, u8)>,
    clock: u64,
}

struct Voice {
    channel: u8,
    bend: u16,
    sounding: Vec<NoteId>,
    /// When it was last used, so that ringing tails are left alone for as long as possible.
    used: u64,
}

impl Voices {
    fn new(channels: Vec<u8>, mpe: bool) -> Self {
        let voice = |channel| Voice {
            channel,
            bend: CENTRE,
            sounding: vec![],
            used: 0,
        };
        let channels = channels.into_iter().map(voice).collect();
        Self {
            channels,
            mpe,
            notes: HashMap::new(),
            clock: 0,
        }
    }

    fn play(&mut self, chunk: &mut Chunk, e: &SeqEvent, starting_bend: f32) {
        self.clock += 1;
        match e.ev {
            PerfEvent::On { note, key, vel, .. } => {
                let best = self.channels.iter().enumerate();
                let i = best
                    .min_by_key(|(_, v)| (v.sounding.len(), v.used))
                    .map_or(0, |(i, _)| i);
                self.cut_same_key(chunk, e.tick, i, key);
                if self.mpe {
                    self.bend(chunk, e.tick, i, starting_bend);
                }
                let voice = &mut self.channels[i];
                voice.used = self.clock;
                voice.sounding.push(note);
                self.notes.insert(note, (i, key));
                chunk.event(e.tick, &[0x90 | voice.channel, key, vel]);
            }
            PerfEvent::Off { note } => self.end(chunk, e.tick, note),
            PerfEvent::Bend { note, semis } if self.mpe => {
                if let Some(&(i, _)) = self.notes.get(&note) {
                    self.bend(chunk, e.tick, i, semis);
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, chunk: &mut Chunk, tick: Tick, note: NoteId) {
        if let Some((i, key)) = self.notes.remove(&note) {
            let voice = &mut self.channels[i];
            voice.sounding.retain(|n| *n != note);
            voice.used = self.clock;
            chunk.event(tick, &[0x80 | voice.channel, key, 64]);
        }
    }

    /// A channel can only tell notes apart by key, so a repeated key ends the first one.
    fn cut_same_key(&mut self, chunk: &mut Chunk, tick: Tick, i: usize, key: u8) {
        let same = |n: &&NoteId| self.notes.get(n) == Some(&(i, key));
        if let Some(&note) = self.channels[i].sounding.iter().find(same) {
            self.end(chunk, tick, note);
        }
    }

    fn bend(&mut self, chunk: &mut Chunk, tick: Tick, i: usize, semis: f32) {
        let offset = (semis / BEND_RANGE * CENTRE as f32).round() as i32;
        let value = (CENTRE as i32 + offset).clamp(0, 0x3FFF) as u16;
        let voice = &mut self.channels[i];
        if voice.bend != value {
            voice.bend = value;
            let (low, high) = (value as u8 & 0x7F, (value >> 7) as u8);
            chunk.event(tick, &[0xE0 | voice.channel, low, high]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_use_as_few_bytes_as_possible() {
        let cases: [(u32, &[u8]); 6] = [
            (0, &[0]),
            (0x7F, &[0x7F]),
            (0x80, &[0x81, 0]),
            (0x2000, &[0xC0, 0]),
            (0x10_0000, &[0xC0, 0x80, 0]),
            (0x0FFF_FFFF, &[0xFF, 0xFF, 0xFF, 0x7F]),
        ];
        for (value, bytes) in cases {
            let mut out = vec![];
            write_length(&mut out, value);
            assert_eq!(out, bytes, "{value:#x}");
        }
    }
}
