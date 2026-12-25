//! A pretend Jamstik plugged into a [`GuitarInput`], for tests that read like playing. It does what a real
//! one was seen to do: the high e on the first channel, strings a few cents off, a bend just before every
//! note and a reset just before every release.
#![allow(dead_code)] // each test file uses its own part of this

pub mod recording;

use rh_guitar::{GuitarInput, InputEvent};
use rh_model::*;
use std::collections::HashMap;

pub const OPEN: [u8; 6] = [64, 59, 55, 50, 45, 40];

/// Chord shapes from the low E to the high e; -1 is a string not played.
pub const E: [i8; 6] = [0, 2, 2, 1, 0, 0];
pub const C: [i8; 6] = [-1, 3, 2, 0, 1, 0];
pub const D: [i8; 6] = [-1, -1, 0, 2, 3, 2];
pub const A_MINOR: [i8; 6] = [-1, 0, 2, 2, 1, 0];
pub const B_BARRE_7: [i8; 6] = [7, 9, 9, 8, 7, 7];
pub const D_MAJ7_HIGH: [i8; 6] = [-1, -1, 12, 11, 10, 9];
pub const SHAPES: [[i8; 6]; 6] = [E, C, D, A_MINOR, B_BARRE_7, D_MAJ7_HIGH];

/// How far off strings 1..=6 are, in semitones: a guitar as people pick it up, not one that was tuned a
/// minute ago.
pub const OFF: [f32; 6] = [0.07, 0.12, 0.15, 0.10, 0.04, -0.14];

/// Repeatable random numbers.
pub struct Random(pub u32);

impl Random {
    pub fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }
}

#[derive(Clone, Copy)]
struct Ringing {
    key: u8,
    vel: u8,
    since: f64,
    semis: f32,
}

pub struct Rig {
    pub input: GuitarInput,
    /// Where the guitar's switch is.
    pub switch: GuitarMode,
    /// Whether the guitar streams its string envelope. On in mode III, off otherwise, as shipped.
    pub envelope: bool,
    /// The low E is on the first channel, as the manual says.
    pub low_first: bool,
    /// How far each string is out of tune.
    pub off: [f32; 6],
    pub now: f64,
    pub log: Vec<InputEvent>,
    /// Index 0 is string 1.
    ringing: [Option<Ringing>; 6],
    pub noise: u32,
    /// The key struck last.
    pub struck: u8,
}

impl Rig {
    pub fn new(switch: GuitarMode) -> Self {
        Self::with_config(switch, InputConfig::default())
    }

    pub fn with_config(switch: GuitarMode, config: InputConfig) -> Self {
        let mut rig = Self {
            input: GuitarInput::new(),
            switch,
            envelope: switch == GuitarMode::Mpe,
            low_first: false,
            off: OFF,
            now: 1.0,
            log: Vec::new(),
            ringing: [None; 6],
            noise: 0x1234_5678,
            struck: 0,
        };
        rig.configure(config);
        rig
    }

    pub fn configure(&mut self, config: InputConfig) {
        let log = &mut self.log;
        self.input.set_config(config, &mut |event| log.push(event));
    }

    pub fn send(&mut self, bytes: &[u8]) {
        let log = &mut self.log;
        self.input
            .feed(bytes, self.now, &mut |event| log.push(event));
    }

    /// The status byte for a string's channel in the current switch position.
    fn status(&self, kind: u8, string: u8) -> u8 {
        let place = if self.low_first {
            6 - string
        } else {
            string - 1
        };
        kind | match self.switch {
            GuitarMode::Single => 0,
            GuitarMode::Multi => place,
            GuitarMode::Mpe => place + 1,
        }
    }

    pub fn pluck(&mut self, string: u8, fret: u8, vel: u8) {
        self.strike(string, OPEN[usize::from(string) - 1] + fret, vel);
    }

    /// Sound a key on a string, whether or not the string has it.
    pub fn strike(&mut self, string: u8, key: u8, vel: u8) {
        self.damp(string);
        self.begin(string, key, vel);
    }

    /// Move a ringing string to another fret: the new note starts before the old one ends.
    pub fn slide(&mut self, string: u8, fret: u8, vel: u8) {
        let old = self.ringing[usize::from(string) - 1].take();
        self.begin(string, OPEN[usize::from(string) - 1] + fret, vel);
        if let Some(old) = old {
            self.send(&[self.status(0x80, string), old.key, 0]);
        }
    }

    fn begin(&mut self, string: u8, key: u8, vel: u8) {
        self.struck = key;
        let semis = self.off[usize::from(string) - 1];
        if self.switch == GuitarMode::Single {
            self.send(&[0xE0, 0, 64]);
        } else {
            // The pluck pulls the string a little sharp.
            self.send_bend(string, semis + 0.04);
        }
        self.send(&[self.status(0x90, string), key, vel]);
        let since = self.now;
        self.ringing[usize::from(string) - 1] = Some(Ringing {
            key,
            vel,
            since,
            semis,
        });
    }

    pub fn damp(&mut self, string: u8) {
        if let Some(note) = self.ringing[usize::from(string) - 1].take() {
            self.send(&[self.status(0xE0, string), 0, 64]);
            self.send(&[self.status(0x80, string), note.key, 0]);
        }
    }

    pub fn damp_all(&mut self) {
        (1..=6).for_each(|string| self.damp(string));
    }

    /// Strum down (low strings first), 8 ms from string to string.
    pub fn strum(&mut self, shape: [i8; 6], vel: u8) {
        for (i, fret) in shape.into_iter().enumerate().filter(|(_, fret)| *fret >= 0) {
            self.pluck(6 - i as u8, fret as u8, vel);
            self.ring(0.008);
        }
    }

    pub fn strum_up(&mut self, shape: [i8; 6], vel: u8) {
        for (i, fret) in shape
            .into_iter()
            .enumerate()
            .rev()
            .filter(|(_, fret)| *fret >= 0)
        {
            self.pluck(6 - i as u8, fret as u8, vel);
            self.ring(0.008);
        }
    }

    /// Let everything ring: envelopes decay and the pitch wobbles by half a cent.
    pub fn ring(&mut self, secs: f64) {
        let mut left = secs;
        while left > 1e-9 {
            let step = left.min(0.01);
            self.now += step;
            left -= step;
            for string in 1..=6 {
                let Some(note) = self.ringing[usize::from(string) - 1] else {
                    continue;
                };
                if self.envelope {
                    let age = (self.now - note.since) as f32;
                    let level = f32::from(note.vel) * (age / 0.02).min(1.0) * (-age / 2.5).exp();
                    self.send(&[self.status(0xB0, string), 11, level as u8]);
                }
                self.noise = self
                    .noise
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223);
                let wobble = ((self.noise >> 24) as f32 / 255.0 - 0.5) * 0.01;
                self.send_bend(string, note.semis + wobble);
            }
        }
    }

    /// Push a string over some time to a true pitch, in semitones from its key.
    pub fn bend(&mut self, string: u8, semis: f32, secs: f64) {
        let Some(Ringing { semis: from, .. }) = self.ringing[usize::from(string) - 1] else {
            panic!("string {string} is not ringing");
        };
        let steps = (secs / 0.01).ceil().max(1.0) as i32;
        for step in 1..=steps {
            let semis = from + (semis - from) * step as f32 / steps as f32;
            if let Some(note) = &mut self.ringing[usize::from(string) - 1] {
                note.semis = semis;
            }
            self.ring(secs / f64::from(steps));
        }
        self.send_bend(string, semis);
    }

    fn send_bend(&mut self, string: u8, semis: f32) {
        let range = if self.switch == GuitarMode::Mpe {
            48.0
        } else {
            2.0
        };
        let wide = ((semis / range * 8192.0).round() as i32 + 8192).clamp(0, 16383);
        self.send(&[
            self.status(0xE0, string),
            (wide & 127) as u8,
            (wide >> 7) as u8,
        ]);
    }

    /// Move the switch without a word from the guitar: its announcement got lost, or this is another
    /// guitar. It forgets what was ringing and sends no note offs.
    pub fn flip(&mut self, switch: GuitarMode) {
        self.now += 1.0;
        self.switch = switch;
        self.envelope = switch == GuitarMode::Mpe;
        self.ringing = [None; 6];
    }

    /// Move the switch by one position, with the announcement the real guitar makes.
    pub fn flip_and_tell(&mut self, switch: GuitarMode) {
        self.flip(switch);
        let mpe = switch == GuitarMode::Mpe;
        let reset = |rig: &mut Self| (0..16).for_each(|c| rig.send(&[0xB0 | c, 121, 0]));
        reset(self);
        for (number, value) in [(101, 0), (100, 6), (6, if mpe { 6 } else { 0 })] {
            self.send(&[0xB0, number, value]);
        }
        self.now += 0.004;
        reset(self);
        (0..16).for_each(|c| self.send(&[0xE0 | c, 0, 64]));
        let (channels, range) = if mpe { (1..=6, 48) } else { (0..=0, 2) };
        for channel in channels {
            for (number, value) in [(101, 0), (100, 0), (6, range), (38, 0)] {
                self.send(&[0xB0 | channel, number, value]);
            }
        }
        reset(self);
    }

    /// Play for a while the way this guitar reports ordinary picking, which is very softly, so that there is
    /// nothing left to learn.
    pub fn warm_up(&mut self) {
        const VELOCITIES: [u8; 12] = [21, 13, 26, 10, 33, 17, 23, 30, 11, 42, 15, 50];
        for i in 0..60u32 {
            let string = (i % 6) as u8 + 1;
            self.pluck(
                string,
                5 + (i % 3) as u8,
                VELOCITIES[((i * 7 + i / 6) % 12) as usize],
            );
            self.ring(0.15);
            self.damp(string);
            self.now += 0.05;
        }
        self.now += 1.0;
        self.log.clear();
    }

    // ------------------------------------------------------------------- reading the log

    pub fn modes(&self) -> Vec<GuitarMode> {
        self.log
            .iter()
            .filter_map(|event| match event {
                InputEvent::ModeChanged(mode) => Some(*mode),
                _ => None,
            })
            .collect()
    }

    pub fn perf(&self) -> impl Iterator<Item = PerfEvent> + '_ {
        self.log.iter().filter_map(|event| match event {
            InputEvent::Play(perf) => Some(*perf),
            _ => None,
        })
    }

    /// `(key, velocity, string)` of every note started.
    pub fn ons(&self) -> Vec<(u8, u8, u8)> {
        self.perf()
            .filter_map(|perf| match perf {
                PerfEvent::On {
                    key, vel, string, ..
                } => Some((key, vel, string)),
                _ => None,
            })
            .collect()
    }

    pub fn keys(&self) -> Vec<u8> {
        self.ons().into_iter().map(|on| on.0).collect()
    }

    pub fn bends(&self) -> Vec<f32> {
        self.perf()
            .filter_map(|perf| match perf {
                PerfEvent::Bend { semis, .. } => Some(semis),
                _ => None,
            })
            .collect()
    }

    /// The bend a string shows now.
    pub fn bend_of(&self, string: u8) -> f32 {
        self.input.strings()[usize::from(string) - 1].bend
    }

    pub fn exprs(&self) -> Vec<f32> {
        self.perf()
            .filter_map(|perf| match perf {
                PerfEvent::Expr { value, .. } => Some(value),
                _ => None,
            })
            .collect()
    }

    pub fn remotes(&self) -> Vec<RemoteCommand> {
        self.log
            .iter()
            .filter_map(|event| match event {
                InputEvent::Remote(command) => Some(*command),
                _ => None,
            })
            .collect()
    }

    pub fn release_all(&mut self) {
        let log = &mut self.log;
        self.input.release_all(&mut |event| log.push(event));
        self.ringing = [None; 6];
    }

    /// Notes started and not ended, by id. Panics if the log breaks the rules every consumer
    /// relies on.
    pub fn sounding(&self) -> HashMap<NoteId, u8> {
        let mut sounding = HashMap::new();
        let mut last_id = GuitarInput::FIRST_NOTE_ID - 1;
        for perf in self.perf() {
            match perf {
                PerfEvent::On {
                    note,
                    key,
                    vel,
                    string,
                } => {
                    // The log may have been cleared since the first note.
                    assert!(note > last_id && note <= 0x7fff_ffff, "ids rise");
                    last_id = note;
                    assert!(key < 128 && (1..=127).contains(&vel) && string <= 6);
                    sounding.insert(note, key);
                }
                PerfEvent::Off { note } => {
                    assert!(sounding.remove(&note).is_some(), "off without on: {note:x}");
                }
                PerfEvent::Bend { note, semis } => {
                    assert!(sounding.contains_key(&note), "bend of a dead note");
                    assert!(semis.is_finite() && semis.abs() <= 200.0);
                }
                PerfEvent::Expr { note, value } => {
                    assert!(sounding.contains_key(&note), "envelope of a dead note");
                    assert!((0.0..=1.0).contains(&value));
                }
            }
        }
        sounding
    }

    /// Unplug, and check that nothing is left hanging.
    pub fn finish(mut self) {
        self.release_all();
        assert!(self.sounding().is_empty(), "stuck notes");
        assert_eq!(self.input.keys(), [0; 4]);
        assert!(self.input.strings().iter().all(|string| !string.on));
    }
}
