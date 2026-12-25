//! What a guitar sends, `tests/data/made-*.csv`, played back message by message. Each file is a header line
//! and then `port,milliseconds,status,data1,data2`. Nobody ever played this: it is made up by
//! `examples/made_playing.rs`.

use rh_guitar::{GuitarInput, InputEvent};
use rh_model::*;
use std::path::Path;

#[derive(Clone, Copy, Debug)]
pub struct Message {
    /// Seconds.
    pub at: f64,
    pub bytes: [u8; 3],
}

impl Message {
    pub fn is_note_on(&self) -> bool {
        self.bytes[0] & 0xF0 == 0x90 && self.bytes[2] > 0
    }
    /// 1..=16.
    pub fn channel(&self) -> u8 {
        (self.bytes[0] & 0x0F) + 1
    }
}

/// What became of a note the guitar sent.
#[derive(Clone, Copy, Debug)]
pub struct Heard {
    pub at: f64,
    pub key: u8,
    pub vel: u8,
    /// `(string, fret, velocity given to the sound)`, or `None` for a ghost.
    pub played: Option<(u8, u8, u8)>,
}

pub fn load(name: &str) -> Vec<Message> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    read(&folder.join(format!("made-{name}.csv")))
}

pub fn read(path: &Path) -> Vec<Message> {
    let text = std::fs::read_to_string(path);
    let text = text.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .skip(1)
        .map(|line| {
            // The port may be missing.
            let n: Vec<u32> = line.split(',').map(|x| x.parse().unwrap()).collect();
            let [.., ms, status, first, second] = n[..] else {
                panic!("not a message: {line}")
            };
            Message {
                at: f64::from(ms) / 1000.0,
                bytes: [status as u8, first as u8, second as u8],
            }
        })
        .collect()
}

pub struct Player {
    pub input: GuitarInput,
    pub messages: Vec<Message>,
    next: usize,
    pub log: Vec<InputEvent>,
    pub heard: Vec<Heard>,
}

impl Player {
    pub fn new(name: &str) -> Self {
        Self::with_config(name, InputConfig::default())
    }

    pub fn with_config(name: &str, config: InputConfig) -> Self {
        Self::with_messages(load(name), config)
    }

    pub fn with_messages(messages: Vec<Message>, config: InputConfig) -> Self {
        let mut input = GuitarInput::new();
        input.set_config(config, &mut |_| {});
        Self {
            input,
            messages,
            next: 0,
            log: vec![],
            heard: vec![],
        }
    }

    /// Play until this many seconds into the excerpt.
    pub fn until(&mut self, at: f64) -> &mut Self {
        while let Some(message) = self.messages.get(self.next).filter(|m| m.at <= at) {
            let message = *message;
            self.next += 1;
            self.feed(message);
        }
        self
    }

    pub fn play_out(&mut self) -> &mut Self {
        self.until(f64::INFINITY)
    }

    pub fn feed(&mut self, message: Message) {
        let first = self.log.len();
        let log = &mut self.log;
        let bytes = message.bytes;
        self.input
            .feed(&bytes, message.at + 1.0, &mut |event| log.push(event));
        if !message.is_note_on() {
            return;
        }
        let on = self.log[first..].iter().find_map(|event| match event {
            InputEvent::Play(PerfEvent::On { string, vel, .. }) => Some((*string, *vel)),
            _ => None,
        });
        let strings = self.input.strings();
        let played = on.map(|(string, loud)| {
            let live = usize::from(string)
                .checked_sub(1)
                .map(|s| strings[s])
                .unwrap_or_default();
            (string, live.fret, loud)
        });
        self.heard.push(Heard {
            at: message.at,
            key: bytes[1],
            vel: bytes[2],
            played,
        });
    }

    /// Sounding keys, lowest first.
    pub fn keys(&self) -> Vec<u8> {
        let keys = self.input.keys();
        (0..128u8)
            .filter(|k| keys[usize::from(k / 32)] >> (k % 32) & 1 == 1)
            .collect()
    }

    /// Frets from the low E to the high e; `None` where nothing sounds.
    pub fn frets(&self) -> [Option<u8>; 6] {
        let mut frets = self.input.strings().map(|s| s.on.then_some(s.fret));
        frets.reverse();
        frets
    }

    pub fn modes(&self) -> Vec<GuitarMode> {
        let modes = self.log.iter().filter_map(|event| match event {
            InputEvent::ModeChanged(mode) => Some(*mode),
            _ => None,
        });
        modes.collect()
    }

    /// `(key, velocity)` of every note that was taken for a ghost.
    pub fn ghosts(&self) -> Vec<(u8, u8)> {
        let ghosts = self.heard.iter().filter(|note| note.played.is_none());
        ghosts.map(|note| (note.key, note.vel)).collect()
    }
}
