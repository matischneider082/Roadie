//! Makes up what a MIDI guitar sends while somebody plays it, for the tests. No person ever played this.
//!
//! ```text
//! cargo run -p rh-guitar --example made_playing
//! ```
//!
//! It writes `crates/rh-guitar/tests/data/made-*.csv` and `crates/rh-tuner/tests/data/made-tuning.csv`,
//! always the same. The notes are written down below, in the order of the files. How the guitar puts them
//! into messages is what a Jamstik Core was seen to do:
//!
//! * The high e is on the first string channel. In position I everything is on channel 1, in II strings are
//!   on 1 to 6, in III on 2 to 7. Bends span 2 semitones, in III 48.
//! * Every 26 ms a ringing string tells its pitch as a bend, and in III its loudness as controller 11. No
//!   string is quite in tune, a pluck pulls it sharp for a moment, and the pitch never stands still.
//! * A bend comes just before a plucked note, and a reset to the middle just before its end. A hammered or
//!   slid note begins without one, a moment before the old one ends.
//! * In position I there is only one pitch for all strings, so chords are sent without any.
//! * The switch announces a new position with a burst of resets.
//!
//! And hands do what hands do: they pick softly, brush other strings, leave a string sagging, and lose
//! contact while they slide.

use std::{fmt::Write, fs, path::Path};

/// Time between two reports of a string, in 100ths of a millisecond.
const FRAME: u32 = 2565;
const OPEN: [u8; 6] = [64, 59, 55, 50, 45, 40];

/// As it is written on the guitar.
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, PartialEq)]
enum Switch {
    I,
    II,
    III,
}
use Switch::*;

/// One note: a string from 1 (high e) to 6, its fret, when it begins and ends in milliseconds, and how hard
/// it is struck.
#[derive(Clone, Copy)]
struct Note {
    string: u8,
    fret: i8,
    from: u32,
    to: u32,
    vel: u8,
    /// Hammered or slid from the note before, which ends here.
    tied: bool,
    /// Pushed to this many semitones, from one moment after its beginning to another.
    push: (f64, u32, u32),
    /// How many semitones the pitch sags as the finger leaves.
    sag: f64,
}

const fn n(string: u8, fret: i8, from: u32, to: u32, vel: u8) -> Note {
    Note {
        string,
        fret,
        from,
        to,
        vel,
        tied: false,
        push: (0.0, 0, 0),
        sag: 0.0,
    }
}

impl Note {
    const fn tied(self) -> Self {
        Self { tied: true, ..self }
    }
    const fn push(self, semis: f64, from: u32, to: u32) -> Self {
        let push = (semis, from, to);
        Self { push, ..self }
    }
    const fn sag(self, sag: f64) -> Self {
        Self { sag, ..self }
    }
    fn key(&self) -> u8 {
        (OPEN[usize::from(self.string) - 1] as i8 + self.fret) as u8
    }
}

/// What is sent in the same millisecond keeps this order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Before,
    On,
    TiedOff,
    Report,
    Reset,
    Off,
    Switch,
}

struct Guitar {
    switch: Switch,
    /// How far each string is out of tune, in semitones.
    off: [f64; 6],
    lines: Vec<(u32, Rank, [u8; 3])>,
    noise: u32,
}

impl Guitar {
    fn new(switch: Switch, off: [f64; 6]) -> Self {
        let (lines, noise) = (vec![], 2_463_534_242);
        Self {
            switch,
            off,
            lines,
            noise,
        }
    }

    /// Between -1 and 1.
    fn noise(&mut self) -> f64 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        f64::from(self.noise >> 16) / 32_768.0 - 1.0
    }

    fn send(&mut self, at: u32, rank: Rank, bytes: [u8; 3]) {
        self.lines.push((at, rank, bytes));
    }

    fn channel(&self, string: u8) -> u8 {
        match self.switch {
            I => 0,
            II => string - 1,
            III => string,
        }
    }

    fn bend(&mut self, at: u32, rank: Rank, string: u8, semis: f64) {
        let range = if self.switch == III { 48.0 } else { 2.0 };
        let wide = ((semis / range * 8192.0) as i32 + 8192).clamp(0, 16383);
        let bytes = [
            0xE0 | self.channel(string),
            (wide & 127) as u8,
            (wide >> 7) as u8,
        ];
        self.send(at, rank, bytes);
    }

    /// The pitch of a note so many milliseconds after its beginning, in semitones from its key.
    fn pitch(&mut self, note: &Note, age: u32) -> f64 {
        let frames = f64::from(age) / 26.0;
        // A pluck pulls it sharp, and that is gone by half after a quarter of a second.
        let pluck = f64::from(note.vel) * 0.0011 / (1.0 + frames / 9.0);
        let (semis, from, to) = note.push;
        let pushed = match age {
            _ if age <= from => 0.0,
            _ if age >= to => semis,
            _ => semis * f64::from(age - from) / f64::from(to - from),
        };
        let left = (note.to - note.from).saturating_sub(age);
        let sag = note.sag * f64::from(60u32.saturating_sub(left)) / 60.0;
        self.off[usize::from(note.string) - 1] + pluck + pushed - sag + 0.004 * self.noise()
    }

    /// `alone` says that no other string rings, which matters in position I only.
    fn play(&mut self, note: Note, ends_tied: bool, alone: bool) {
        let (string, key) = (note.string, note.key());
        let channel = self.channel(string);
        let silent = self.switch == I && !alone;
        if silent {
            self.bend(note.from, Rank::Before, string, 0.0);
        } else if !note.tied && self.switch != I {
            let first = self.pitch(&note, 0);
            self.bend(note.from, Rank::Before, string, first);
        }
        self.send(note.from, Rank::On, [0x90 | channel, key, note.vel]);

        // The reports go on at their own pace, whenever the note began.
        let phase = 900 + 800 * u32::from(string % 3);
        let mut report = note.from * 100 + phase;
        // The envelope starts with the string, not with the note, and has its own idea of loud.
        let mut level = f64::from(note.vel) * 0.9 + 3.0;
        while !silent && report / 100 < note.to {
            let at = report / 100;
            let semis = self.pitch(&note, at - note.from);
            self.bend(at, Rank::Report, string, semis);
            if self.switch == III {
                self.send(at, Rank::Report, [0xB0 | channel, 11, level as u8]);
                level = 1.0 + (level - 1.0) * 0.965;
            }
            report += FRAME;
        }
        if ends_tied {
            self.send(note.to, Rank::TiedOff, [0x80 | channel, key, 0]);
        } else {
            self.bend(note.to, Rank::Reset, string, 0.0);
            self.send(note.to, Rank::Off, [0x80 | channel, key, 0]);
        }
    }

    fn play_all(&mut self, notes: &[Note]) -> &mut Self {
        for (i, note) in notes.iter().enumerate() {
            let others = || notes.iter().enumerate().filter(|(j, _)| *j != i);
            let ends_tied = others()
                .any(|(_, next)| next.tied && next.string == note.string && next.from == note.to);
            let alone = !others().any(|(_, o)| o.from < note.to && o.to > note.from && !o.tied);
            self.play(*note, ends_tied, alone);
        }
        self
    }

    /// The switch arrives in another position.
    fn flip(&mut self, at: u32, switch: Switch) -> &mut Self {
        self.switch = switch;
        let mpe = switch == III;
        let reset = |guitar: &mut Self, at| {
            (0..16).for_each(|c| guitar.send(at, Rank::Switch, [0xB0 | c, 121, 0]));
        };
        reset(self, at);
        for (number, value) in [(101, 0), (100, 6), (6, if mpe { 6 } else { 0 })] {
            self.send(at + 1, Rank::Switch, [0xB0, number, value]);
        }
        reset(self, at + 3);
        (0..16).for_each(|c| self.send(at + 4, Rank::Switch, [0xE0 | c, 0, 64]));
        let (channels, range) = if mpe { (1..=6, 48) } else { (0..=0, 2) };
        for channel in channels {
            for (number, value) in [(101, 0), (100, 0), (6, range), (38, 0)] {
                self.send(at + 5, Rank::Switch, [0xB0 | channel, number, value]);
            }
        }
        reset(self, at + 7);
        self
    }

    /// A header, and then a line for every message: port, milliseconds and its three bytes.
    fn csv(&mut self) -> String {
        self.lines.sort_by_key(|(at, rank, _)| (*at, *rank));
        let mut text = String::from("port,ms,status,data1,data2\n");
        for (at, _, [status, a, b]) in &self.lines {
            writeln!(text, "0,{at},{status},{a},{b}").expect("memory");
        }
        text
    }
}

/// A guitar tuned in a hurry. In position III the fine print is lost anyway.
const HASTY: [f64; 6] = [0.09, 0.15, 0.19, 0.14, 0.06, -0.13];

fn made(switch: Switch, notes: &[Note]) -> String {
    Guitar::new(switch, HASTY).play_all(notes).csv()
}

// ---------------------------------------------------------------- what is played

/// C7 in the first position with nothing announced, a scrape as it is damped, and Fmaj7 twice.
fn chords_ii() -> String {
    made(
        II,
        &[
            n(5, 3, 0, 930, 27),
            n(4, 2, 2, 912, 21),
            n(3, 3, 5, 921, 30),
            n(2, 1, 19, 905, 24),
            n(3, 3, 985, 1041, 14),
            n(4, 3, 1330, 1605, 26),
            n(3, 2, 1336, 1611, 34),
            n(2, 1, 1337, 1598, 22),
            n(4, 3, 1980, 4460, 24),
            n(3, 2, 1987, 4391, 29),
            n(2, 1, 1991, 4437, 31),
            n(1, 0, 1994, 4405, 28),
        ],
    )
}

/// The switch arrives in III while notes of II still ring that began long before. Then A, held and twice
/// short, and F sharp minor 7.
fn chords_iii() -> String {
    let mut guitar = Guitar::new(II, HASTY);
    guitar.play_all(&[
        n(5, 3, 0, 290, 19),
        n(3, 0, 4, 290, 22),
        n(2, 1, 6, 290, 17),
    ]);
    guitar.lines.retain(|(_, rank, _)| *rank != Rank::On);
    guitar.flip(290, III);
    guitar.play_all(&[
        n(5, 0, 810, 2215, 25),
        n(4, 2, 813, 2230, 19),
        n(3, 2, 821, 2202, 38),
        n(2, 2, 832, 2198, 21),
        n(5, 0, 2540, 2671, 41).sag(0.3),
        n(4, 2, 2544, 2659, 22).sag(0.2),
        n(3, 2, 2549, 2683, 17),
        n(2, 2, 2551, 2664, 29),
        n(5, 0, 3390, 3480, 23),
        n(4, 2, 3394, 3491, 31),
        n(3, 2, 3397, 3478, 26),
        n(6, 2, 4230, 7940, 33),
        n(4, 2, 4242, 7964, 24),
        n(3, 2, 4247, 7921, 18),
        n(2, 2, 4255, 7946, 36),
    ]);
    guitar.csv()
}

/// The app was started after the guitar, and a chord in III is the first thing it hears: Fmaj7. It rings for
/// long, and is struck twice more.
fn seventh_iii() -> String {
    made(
        III,
        &[
            n(4, 3, 0, 4110, 21),
            n(3, 2, 6, 4205, 25),
            n(2, 1, 11, 4160, 17),
            n(1, 0, 14, 3890, 19),
            n(4, 3, 4720, 5170, 31),
            n(3, 2, 4723, 5162, 28),
            n(2, 1, 4731, 5184, 37),
            n(1, 0, 4737, 5155, 24),
            n(1, 0, 5410, 5790, 16),
            n(2, 1, 5419, 5802, 22),
        ],
    )
}

/// The same chord, and then a ninth on top.
fn ninth_iii() -> String {
    made(
        III,
        &[
            n(4, 3, 0, 1480, 26),
            n(3, 2, 3, 3010, 18),
            n(2, 1, 9, 1890, 23),
            n(1, 0, 12, 2960, 29),
            n(1, 3, 2960, 3150, 11).tied(),
            n(2, 1, 1960, 3080, 20),
            n(4, 3, 1950, 3115, 22),
        ],
    )
}

/// From II to I, back through II into III, and to II again, with strings ringing.
fn switch() -> String {
    let mut guitar = Guitar::new(II, HASTY);
    guitar.flip(0, I);
    guitar.play_all(&[
        n(4, 5, 620, 780, 31),
        n(3, 4, 890, 1910, 26).push(0.6, 180, 400),
        n(2, 5, 2030, 2210, 33),
        n(2, 3, 2320, 2480, 14),
        n(3, 5, 3300, 5190, 24),
    ]);
    guitar.flip(5200, II).flip(5222, III);
    // Something rubs along a string on the way.
    guitar.play_all(&[n(5, 2, 5390, 5480, 6).sag(0.8)]);
    guitar.flip(5810, II);
    guitar.play_all(&[
        // The A string rumbles, then D5.
        n(5, 0, 6140, 6470, 3).sag(0.7),
        n(4, 0, 6590, 7680, 25),
        n(3, 2, 6602, 7665, 20),
        n(2, 3, 6641, 7650, 17),
        // The hand slides off.
        n(3, 4, 7700, 7722, 5),
        n(3, 5, 7722, 7745, 4).tied(),
        n(6, 5, 8060, 8230, 19),
        n(4, 7, 8340, 9410, 22),
        n(4, 8, 9410, 9520, 12).tied(),
        n(4, 9, 9520, 9790, 8).tied(),
    ]);
    guitar.csv()
}

/// A bass line on the low strings with octaves above it. An open A string shakes along with a loud note
/// next to it, and a finger comes down on a string that has just been let go.
fn octaves_ii() -> String {
    made(
        II,
        &[
            n(6, 7, 30, 350, 34),
            n(4, 9, 390, 520, 28),
            n(4, 9, 610, 700, 22),
            n(6, 7, 790, 1390, 44).push(-0.1, 40, 160),
            n(5, 0, 794, 841, 5),
            n(5, 5, 1480, 1610, 21),
            n(3, 7, 1660, 1790, 26),
            n(5, 5, 1870, 2350, 39).sag(0.4),
            n(6, 5, 2420, 2560, 47),
            n(4, 7, 2650, 2740, 31),
            n(4, 7, 2830, 2920, 20),
            n(6, 5, 3010, 3700, 36),
            n(5, 7, 3780, 3950, 26),
            n(3, 9, 3990, 4120, 24),
            n(4, 9, 4010, 4160, 17),
            n(5, 7, 4240, 5020, 42).sag(0.2),
            n(4, 7, 5130, 5310, 31),
            n(4, 10, 5327, 5354, 7),
            n(5, 9, 5510, 5680, 50),
            n(6, 7, 5760, 7110, 38),
        ],
    )
}

/// The same fret again and again, faster than it dies away, softer and softer. Then a third above it, hardly
/// touched.
fn soft_iii() -> String {
    made(
        III,
        &[
            n(6, 8, 120, 700, 22),
            n(6, 8, 760, 1180, 36),
            n(6, 8, 1240, 1650, 29),
            n(6, 8, 1690, 2890, 20),
            n(6, 8, 2950, 3240, 13),
            n(6, 8, 3290, 3560, 8),
            n(6, 8, 3600, 3830, 5),
            n(6, 8, 3870, 4950, 4),
            n(5, 7, 5340, 5630, 25),
            n(5, 7, 6210, 6720, 9),
            n(5, 7, 6760, 6830, 6),
        ],
    )
}

/// The blue third in E: G hammered up to G sharp, three times, over a bass that is left ringing.
fn hammer_iii() -> String {
    made(
        III,
        &[
            n(5, 7, 0, 1480, 22),
            n(2, 5, 390, 610, 27),
            n(2, 8, 700, 815, 18),
            n(2, 9, 815, 1370, 12).tied(),
            n(1, 7, 1550, 2080, 30),
            n(2, 8, 2600, 2722, 26),
            n(2, 9, 2722, 3180, 6).tied(),
            n(3, 9, 3300, 3900, 20),
            n(6, 0, 4300, 6900, 24),
            n(4, 9, 4720, 5500, 16),
            n(2, 8, 5720, 5838, 21),
            n(2, 9, 5838, 6700, 9).tied(),
        ],
    )
}

/// E minor and F sharp minor in turn, picked string by string, up and down again, while the hand slides.
/// Strings that are not picked again come along, and tell so with next to no velocity. It breaks off with all
/// strings ringing.
fn arpeggio_ii() -> String {
    let mut guitar = Guitar::new(II, HASTY);
    guitar.play_all(&[
        n(4, 9, 90, 1190, 47),
        n(3, 9, 370, 1200, 29),
        n(2, 8, 640, 1210, 33),
        // Up.
        n(3, 11, 1200, 1760, 8).tied(),
        n(2, 10, 1210, 1500, 14).tied(),
        n(4, 11, 1290, 2350, 58),
        n(2, 10, 1560, 2060, 26),
        n(3, 11, 1820, 2360, 34),
        n(2, 10, 2110, 2340, 31),
        // Down.
        n(2, 8, 2340, 2690, 9).tied(),
        n(3, 9, 2360, 2950, 6).tied(),
        n(4, 9, 2430, 4570, 61),
        n(2, 8, 2750, 3250, 28),
        n(3, 9, 3010, 3540, 31),
        n(2, 8, 3300, 3820, 24),
        n(3, 9, 3600, 4100, 36),
        n(2, 8, 3880, 4590, 27),
        n(3, 9, 4160, 4580, 22),
        // Up again, and there for longer.
        n(3, 11, 4580, 5170, 7).tied(),
        n(2, 10, 4590, 4890, 15).tied(),
        n(4, 11, 4660, 6730, 55),
        n(2, 10, 4950, 5450, 29),
        n(3, 11, 5230, 5730, 33),
        n(2, 10, 5510, 6010, 25),
        n(3, 11, 5790, 6290, 30),
        n(2, 10, 6070, 7130, 41),
        n(3, 11, 6350, 7400, 35),
        n(4, 11, 6790, 8500, 63),
        n(2, 10, 7190, 7690, 27),
        n(3, 11, 7460, 7960, 32),
        n(2, 10, 7750, 8900, 23),
        n(3, 11, 8020, 8900, 28),
        n(4, 11, 8560, 8900, 46),
    ]);
    guitar.lines.retain(|(at, _, _)| *at < 8_800);
    guitar.csv()
}

/// The hand moves up two frets, and the G string loses contact for a moment. It comes back with next to no
/// velocity and rings on.
fn shift_ii() -> String {
    made(
        II,
        &[
            n(4, 9, 0, 260, 38),
            n(3, 9, 300, 1090, 27),
            n(2, 8, 480, 700, 35),
            n(3, 11, 1102, 2010, 6),
            n(4, 11, 1320, 2170, 29),
            n(2, 10, 1890, 2160, 21),
        ],
    )
}

/// Real notes, and between them fingers that leave the strings: a note below the lowest string there is, a
/// fret that is not on the neck, open strings that hum. One note of a chord is struck very softly.
fn release_iii() -> String {
    made(
        III,
        &[
            n(4, 9, 0, 1610, 37),
            n(5, 9, 8, 1621, 21),
            n(6, 7, 11, 1635, 27),
            n(6, 5, 1980, 2260, 32),
            n(6, 5, 2330, 2905, 19).sag(1.1),
            n(6, -1, 2905, 2933, 2).tied(),
            n(6, 0, 2933, 3006, 1).tied(),
            n(6, 0, 3070, 3230, 3),
            n(3, 9, 3710, 4980, 16),
            n(4, 9, 3714, 4995, 18),
            n(5, 9, 3715, 5012, 7),
            n(5, 7, 5400, 5660, 14),
            n(4, 0, 5680, 5701, 2),
            n(4, 7, 5790, 6010, 15),
            n(3, 6, 6090, 6330, 20),
            n(3, 22, 6420, 6465, 2),
            n(6, 7, 6900, 7450, 30),
        ],
    )
}

/// A melody in position I. Then a high B rings, and four times in a row the guitar takes it for the B below.
fn melody_i() -> String {
    // Fret and length in 100ths of a second, on the two highest strings.
    const LINE: [(u8, i8, u32, u8); 24] = [
        (2, 5, 38, 24),
        (2, 8, 22, 31),
        (1, 5, 55, 40),
        (1, 3, 20, 22),
        (2, 8, 41, 27),
        (2, 5, 30, 19),
        (2, 6, 62, 36),
        (1, 5, 24, 29),
        (1, 7, 48, 45),
        (1, 8, 21, 33),
        (1, 7, 35, 26),
        (1, 5, 70, 38),
        (2, 8, 28, 21),
        (2, 6, 33, 25),
        (2, 5, 51, 30),
        (1, 3, 26, 18),
        (1, 5, 37, 34),
        (1, 8, 58, 48),
        (1, 10, 23, 28),
        (1, 8, 31, 23),
        (1, 7, 44, 39),
        (1, 5, 27, 20),
        (2, 8, 36, 32),
        (2, 6, 60, 27),
    ];
    let mut notes = vec![];
    let mut at = 180;
    for (string, fret, length, vel) in LINE {
        notes.push(n(string, fret, at, at + length * 10 - 45, vel));
        at += length * 10 + 20;
    }
    notes.extend([
        n(1, 7, 10_800, 11_480, 19).push(0.2, 400, 650),
        n(1, -5, 11_480, 11_499, 5).tied(),
        n(1, 7, 11_499, 11_530, 4).tied(),
        n(1, -5, 11_530, 11_601, 3).tied(),
        n(1, 7, 11_601, 11_740, 4).tied(),
        n(1, 7, 12_010, 12_110, 96),
        n(1, 5, 12_110, 12_240, 24).tied(),
        n(1, 3, 12_240, 12_390, 21).tied(),
        n(1, 5, 12_620, 13_050, 57),
    ]);
    made(I, &notes)
}

/// E flat for a moment, E that is pushed up to F and stays there, and a C so flat that it is a B.
fn bends_iii() -> String {
    made(
        III,
        &[
            n(3, 8, 0, 260, 59),
            n(3, 9, 275, 1040, 44).push(1.16, 30, 190),
            n(4, 10, 1330, 1980, 37).push(-0.78, 0, 1),
            n(5, 5, 2070, 2230, 21),
            n(3, 9, 2310, 2620, 13),
            n(3, 8, 2620, 2900, 6).tied(),
        ],
    )
}

/// Chords in position I, and once between them a single string.
fn chords_i() -> String {
    made(
        I,
        &[
            n(2, 3, 0, 640, 26),
            n(3, 0, 4, 655, 52),
            n(5, 2, 7, 671, 31),
            n(2, 3, 900, 1510, 34),
            n(3, 0, 903, 1498, 69),
            n(5, 2, 909, 1533, 40),
            n(3, 2, 1840, 2790, 29).sag(0.3),
            n(2, 1, 3120, 6340, 12),
            n(3, 2, 3121, 6313, 38),
            n(4, 3, 3129, 6362, 23),
        ],
    )
}

/// For the tuner: single strings in every position on the neck, a strum, and one string that rings for long.
/// How far each is out of tune is written here, so the tests know what to expect.
fn tuning() -> String {
    // Cents, from the high e to the low E.
    let cents = [9.0, 5.0, -4.0, 7.0, 3.0, -17.0];
    let mut guitar = Guitar::new(II, cents.map(|cents| cents / 100.0));
    guitar.flip(0, II);
    // Three strings by themselves, and at 5.2 s C sharp minor, for two and a half seconds.
    guitar.play_all(&[
        n(4, 4, 610, 1480, 24),
        n(5, 4, 1690, 2570, 19),
        n(3, 6, 2800, 3710, 31),
        n(6, 9, 5200, 7702, 34),
        n(5, 11, 5207, 7690, 22),
        n(3, 9, 5216, 7695, 27),
        n(2, 9, 5221, 7681, 25),
    ]);
    guitar.flip(9000, III);
    let mut at = 9400;
    for i in 0..34u32 {
        let string = 1 + (i * 5 % 6) as u8;
        let fret = (i * 7 % 13) as i8;
        let ring = 720 + 97 * (i % 5);
        let vel = [24, 17, 33, 21, 28, 12, 41][i as usize % 7];
        let note = n(string, fret, at, at + ring, vel);
        // Some are pushed on purpose, and most sag as the finger leaves.
        guitar.play_all(&[match i % 6 {
            5 => note.push(0.7, 300, 520),
            2 => note,
            _ => note.sag(0.3 + 0.1 * f64::from(i % 3)),
        }]);
        at += ring + 90;
    }
    // Then one string rings for almost five seconds, 7 cents sharp once the pluck is forgotten.
    assert!(at < 43_500, "{at}");
    guitar.play_all(&[n(4, 9, 44_000, 48_800, 26)]);
    guitar.csv()
}

fn main() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    let crates = crates.expect("a folder with all crates");
    let write = |of: &str, name: &str, text: String| {
        let path = crates.join(of).join("tests/data").join(name);
        fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        println!("{}", path.display());
    };
    for (what, text) in [
        ("arpeggio-ii", arpeggio_ii()),
        ("bends-iii", bends_iii()),
        ("chords-i", chords_i()),
        ("chords-ii", chords_ii()),
        ("chords-iii", chords_iii()),
        ("hammer-iii", hammer_iii()),
        ("melody-i", melody_i()),
        ("ninth-iii", ninth_iii()),
        ("octaves-ii", octaves_ii()),
        ("release-iii", release_iii()),
        ("seventh-iii", seventh_iii()),
        ("shift-ii", shift_ii()),
        ("soft-iii", soft_iii()),
        ("switch", switch()),
    ] {
        write("rh-guitar", &format!("made-{what}.csv"), text);
    }
    write("rh-tuner", "made-tuning.csv", tuning());
}
