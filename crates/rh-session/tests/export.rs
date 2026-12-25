//! MIDI files, read back by a parser that trusts nothing, and WAV files.

mod common;

use common::*;
use rh_model::*;
use std::collections::HashMap;

/// `(tick, status, data)`; meta events have status 0xFF and their kind as first data byte.
type Event = (Tick, u8, Vec<u8>);

struct Smf {
    division: u16,
    tracks: Vec<Vec<Event>>,
}

fn number(bytes: &mut &[u8], len: usize) -> u32 {
    let (head, rest) = bytes.split_at(len);
    *bytes = rest;
    head.iter().fold(0, |n, b| n << 8 | *b as u32)
}

fn length(bytes: &mut &[u8]) -> u32 {
    let mut value = 0;
    loop {
        let byte = number(bytes, 1);
        value = value << 7 | byte & 0x7F;
        if byte < 0x80 {
            return value;
        }
    }
}

fn parse(mut bytes: &[u8]) -> Smf {
    assert_eq!(number(&mut bytes, 4), u32::from_be_bytes(*b"MThd"));
    assert_eq!(number(&mut bytes, 4), 6);
    assert_eq!(number(&mut bytes, 2), 1, "format 1");
    let count = number(&mut bytes, 2);
    let division = number(&mut bytes, 2) as u16;
    let tracks = (0..count).map(|_| {
        assert_eq!(number(&mut bytes, 4), u32::from_be_bytes(*b"MTrk"));
        let len = number(&mut bytes, 4) as usize;
        let (mut chunk, rest) = bytes.split_at(len);
        bytes = rest;
        parse_track(&mut chunk)
    });
    let tracks = tracks.collect();
    assert!(bytes.is_empty(), "nothing after the last track");
    Smf { division, tracks }
}

fn parse_track(chunk: &mut &[u8]) -> Vec<Event> {
    let mut events = vec![];
    let mut tick = 0;
    while !chunk.is_empty() {
        tick += length(chunk) as Tick;
        let status = number(chunk, 1) as u8;
        assert!(status >= 0x80, "no running status expected");
        let mut data = vec![];
        let len = match status >> 4 {
            0xF => {
                assert_eq!(status, 0xFF);
                data.push(number(chunk, 1) as u8);
                length(chunk) as usize
            }
            0xC | 0xD => 1,
            _ => 2,
        };
        let (head, rest) = chunk.split_at(len);
        assert!(status == 0xFF || head.iter().all(|b| *b < 0x80));
        data.extend(head);
        *chunk = rest;
        events.push((tick, status, data));
    }
    let last = events.last().expect("an end of track");
    assert_eq!((last.1, last.2[0]), (0xFF, 0x2F));
    events
}

fn meta(track: &[Event], kind: u8) -> &[u8] {
    let found = track.iter().find(|e| e.1 == 0xFF && e.2[0] == kind);
    &found.unwrap_or_else(|| panic!("no meta event {kind:#x}")).2[1..]
}

/// `(channel, start, end, key, bend curve)` with channels from 1 and bends in semitones, as a
/// synth would play it.
type Heard = (u8, Tick, Tick, u8, Vec<(Tick, f32)>);

fn listen(track: &[Event]) -> Vec<Heard> {
    let mut ranges: HashMap<u8, f32> = HashMap::new();
    let mut parameter: HashMap<u8, (u8, u8)> = HashMap::new();
    let mut bends: HashMap<u8, f32> = HashMap::new();
    let mut sounding: Vec<Heard> = vec![];
    let mut done = vec![];
    for (tick, status, data) in track.iter().filter(|e| e.1 < 0xF0) {
        let channel = (status & 0xF) + 1;
        match status >> 4 {
            0x9 => {
                assert!(data[1] > 0);
                let twin = sounding.iter().any(|n| n.0 == channel && n.3 == data[0]);
                assert!(!twin, "key {} started twice on channel {channel}", data[0]);
                let bend = bends.get(&channel).copied().unwrap_or(0.0);
                sounding.push((channel, *tick, 0, data[0], vec![(*tick, bend)]));
            }
            0x8 => {
                let i = sounding
                    .iter()
                    .position(|n| n.0 == channel && n.3 == data[0]);
                let mut note = sounding.remove(i.expect("an end without a start"));
                note.2 = *tick;
                done.push(note);
            }
            0xB => match data[0] {
                101 => parameter.entry(channel).or_default().0 = data[1],
                100 => parameter.entry(channel).or_default().1 = data[1],
                6 if parameter[&channel] == (0, 0) => {
                    ranges.insert(channel, data[1] as f32);
                }
                _ => {}
            },
            0xE => {
                let raw = (data[1] as i32) << 7 | data[0] as i32;
                let range = ranges.get(&channel).copied().unwrap_or(2.0);
                let semis = (raw - 8192) as f32 / 8192.0 * range;
                bends.insert(channel, semis);
                sounding
                    .iter_mut()
                    .filter(|n| n.0 == channel)
                    .for_each(|n| n.4.push((*tick, semis)));
            }
            _ => {}
        }
    }
    assert!(sounding.is_empty(), "notes left hanging");
    done.sort_by_key(|n| (n.1, n.3));
    done
}

#[test]
fn a_plain_song_reads_back_note_for_note() {
    let mut p = Player::new(Template::SlowSoul);
    p.act(Action::SetTimeSig {
        sig: TimeSig { num: 6, den: 8 },
    });
    let bass = p.project().tracks[1].clone();
    let region = bass.regions[0].id;
    p.act(Action::QuantizeRegion {
        region,
        quantize: Quantize {
            grid: 240,
            strength: 1.0,
            swing: 0.0,
        },
    });
    p.act(Action::ResizeRegion {
        region,
        len: 12 * BAR,
    });
    let smf = parse(&p.s.export_midi());
    assert_eq!(smf.division, 960);
    assert_eq!(smf.tracks.len(), 1 + 4);
    assert_eq!(
        meta(&smf.tracks[0], 0x51),
        &697_674u32.to_be_bytes()[1..],
        "86 bpm"
    );
    assert_eq!(meta(&smf.tracks[0], 0x58), [6, 3, 36, 8]);
    for (track, chunk) in p.project().tracks.iter().zip(&smf.tracks[1..]) {
        assert_eq!(meta(chunk, 0x03), track.name.as_bytes());
        let notes: Vec<_> = listen(chunk).iter().map(|n| (n.1, n.2, n.3)).collect();
        assert_eq!(notes, played(&p.s, track.id), "{}", track.name);
        let is_drums = track.patch.category == Category::Drums;
        assert!(listen(chunk).iter().all(|n| (n.0 == 10) == is_drums));
    }
    let looped = listen(&smf.tracks[2]);
    assert!(
        looped.iter().any(|n| n.1 > 8 * BAR),
        "loops are written out"
    );
    assert!(
        looped.iter().all(|n| n.1 % 240 == 0),
        "quantizing is applied"
    );
}

#[test]
fn overlapping_bends_stay_with_their_notes() {
    let mut p = Player::new(Template::JustPlay);
    p.start_recording(0);
    // Six strings ring together, each bent differently, twice.
    let bend = |string: usize, t: Tick| string as f32 * 1.5 - 3.0 + (t as f32 / 200.0).sin();
    for round in 0..2 {
        let from = round * 2 * PPQ;
        let strings: Vec<_> = (0..6)
            .map(|s| p.on(from + s * 10, true, 50 + s as u8 * 3, 90))
            .collect();
        for t in (60..1800).step_by(12) {
            for (s, note) in strings.iter().enumerate() {
                let ev = PerfEvent::Bend {
                    note: *note,
                    semis: bend(s, t),
                };
                p.perform(from + t, true, ev);
            }
        }
        for note in strings {
            p.off(from + 1850, true, note);
        }
    }
    p.stop_recording(BAR);
    let smf = parse(&p.s.export_midi());
    let notes = listen(&smf.tracks[1]);
    assert_eq!(notes.len(), 12);
    for (i, (channel, start, end, key, curve)) in notes.iter().enumerate() {
        assert!((2..=15).contains(channel) && *channel != 10);
        let together = notes
            .iter()
            .filter(|n| n.1 < *end && n.2 > *start && n.0 == *channel);
        assert_eq!(together.count(), 1, "note {i} shares its channel");
        let (string, from) = ((*key as usize - 50) / 3, start / (2 * PPQ) * 2 * PPQ);
        for (tick, semis) in curve
            .iter()
            .filter(|c| c.0 - from >= 70 && c.0 < from + 1780)
        {
            let wanted = bend(string, tick - from);
            assert!(
                (semis - wanted).abs() < 0.08,
                "{semis} instead of {wanted} at {tick}"
            );
        }
        assert!(curve.len() > 20);
    }
}

#[test]
fn a_repeated_key_on_one_channel_ends_first() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    p.act(Action::AddRegion {
        track,
        start: 0,
        len: BAR,
    });
    let region = p.regions()[0].id;
    p.act(Action::AddNote {
        region,
        note: new_note(0, 2000, 60),
    });
    p.act(Action::AddNote {
        region,
        note: new_note(1000, 500, 60),
    });
    let smf = parse(&p.s.export_midi());
    let notes: Vec<_> = listen(&smf.tracks[1]).iter().map(|n| (n.1, n.2)).collect();
    assert_eq!(notes, [(0, 1000), (1000, 1500)]);
}

#[test]
fn an_empty_song_is_still_a_valid_file() {
    let p = Player::new(Template::Empty);
    assert_eq!(parse(&p.s.export_midi()).tracks.len(), 1);
}

#[test]
fn wav_is_24_bit_stereo() {
    let mut p = Player::new(Template::JustPlay);
    let track = p.armed();
    p.act(Action::AddRegion {
        track,
        start: 0,
        len: BAR,
    });
    let region = p.regions()[0].id;
    p.act(Action::AddNote {
        region,
        note: new_note(0, 960, 60),
    });
    let wav = p.s.export_wav(44_100);
    let word = |at: usize| u16::from_le_bytes([wav[at], wav[at + 1]]);
    let long = |at: usize| u32::from_le_bytes(wav[at..at + 4].try_into().unwrap());
    assert_eq!(
        (&wav[0..4], &wav[8..16], &wav[36..40]),
        (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..])
    );
    assert_eq!((word(20), word(22), long(24), word(34)), (1, 2, 44_100, 24));
    assert_eq!(
        (long(4) as usize, long(40) as usize),
        (wav.len() - 8, wav.len() - 44)
    );
}
