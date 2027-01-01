//! Writing a song from a [`Brief`]: real tracks with real notes, which can be changed like any others.
//!
//! `data/styles.json` says what is usual in a style; this file knows how to play it. To add a style, add it to
//! the JSON. All of it is ours: patterns and chord sequences that belong to a kind of music, not to a song.
//!
//! | field      | meaning                                                                             |
//! |------------|-------------------------------------------------------------------------------------|
//! | `words`    | names of the style; `moods` are words that go with it but count for less             |
//! | `major`    | chord sequences in major, `minorKey` in minor: `semitones above the key:kind`, a bar each |
//! | `bars`     | 16 steps, or 12 in triplets. `x` loud, `o` soft, `-` goes on, `.` rests               |
//! |            | for the bass `R` root, `5` fifth, `3` third, `O` octave, `A` a step before the next chord |
//! | `lines`    | rhythms for the tune, two bars each                                                 |
//! | `quiet`    | parts that only play when they are asked for                                        |

use crate::brief::{plain_name, Brief, Length, Part, ALL_PARTS};
use crate::{edit::push_track, grooves, regions, repair, sounds, templates};
use rh_dsp::find_patch;
use rh_model::*;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

const BAR: Tick = PPQ * 4;
/// How far from the line a hand lands, in ticks.
const LOOSE: i32 = 5;
/// The bass begins here: the lowest string of a bass guitar.
const LOWEST_BASS: u8 = 28;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Style {
    pub id: String,
    pub name: String,
    pub words: Vec<String>,
    pub moods: Vec<String>,
    pub tempo: [f32; 2],
    pub minor: bool,
    grooves: Vec<String>,
    major: Vec<String>,
    minor_key: Vec<String>,
    chords: Player,
    bass: Player,
    pad: Vec<String>,
    lead: Vec<String>,
    lines: Vec<String>,
    pub quiet: Vec<Part>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Player {
    sounds: Vec<String>,
    bars: Vec<String>,
}

impl Style {
    /// The sounds that a part chooses from. The drummer's belongs to the groove.
    pub(crate) fn usual(&self, part: Part) -> &[String] {
        match part {
            Part::Drums => &[],
            Part::Bass => &self.bass.sounds,
            Part::Chords => &self.chords.sounds,
            Part::Pad => &self.pad,
            Part::Lead => &self.lead,
        }
    }
}

pub static STYLES: LazyLock<Vec<Style>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/styles.json")).expect("style JSON is valid")
});

/// The style with this id, or pop.
pub fn style(id: &str) -> &'static Style {
    let find = |id: &str| STYLES.iter().find(|s| s.id == id);
    find(id).or_else(|| find("pop")).unwrap_or(&STYLES[0])
}

/// What an interface offers.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct StyleInfo {
    pub id: String,
    pub name: String,
    pub tempo: [f32; 2],
    pub minor: bool,
    pub parts: Vec<Part>,
}

pub fn styles() -> Vec<StyleInfo> {
    let info = |s: &Style| StyleInfo {
        id: s.id.clone(),
        name: s.name.clone(),
        tempo: s.tempo,
        minor: s.minor,
        parts: ALL_PARTS
            .into_iter()
            .filter(|p| !s.quiet.contains(p))
            .collect(),
    };
    STYLES.iter().map(info).collect()
}

/// Write the song. Whatever a brief says that is not possible is put right.
pub fn compose(brief: &Brief) -> Project {
    let style = style(&brief.style);
    let mut dice = Dice(brief.seed);
    let groove = grooves::find(dice.pick(&style.grooves)).unwrap_or(&grooves::all()[0]);
    let band = Band {
        root: brief.root % 12,
        minor: brief.minor,
        swing: groove.sixteenth_swing(),
        verse: sequence(dice.pick(chords_of(style, brief.minor))),
        chorus: sequence(dice.pick(chords_of(style, brief.minor))),
        style,
    };
    let sections = sections(brief.length);
    let wanted: Vec<Part> = ALL_PARTS
        .into_iter()
        .filter(|p| brief.parts.is_empty() || brief.parts.contains(p))
        .collect();

    let mut song = templates::build(Template::Empty);
    song.name = repair::name(&brief.name, &plain_name(brief));
    song.tempo = if (40.0..=240.0).contains(&brief.tempo) {
        brief.tempo
    } else {
        ((style.tempo[0] + style.tempo[1]) / 2.0).round()
    };
    if brief.length == Length::Loop {
        song.cycle = Cycle {
            on: true,
            start: 0,
            end: sections.iter().map(|s| s.bars).sum::<Tick>() * BAR,
        };
    }
    if brief.length != Length::Loop {
        let mut start = 0;
        for section in &sections {
            let id = regions::Ids(&mut song.next_id).next();
            song.sections.push(rh_model::Section {
                id,
                start,
                name: section.name.into(),
            });
            start += section.bars * BAR;
        }
    }
    for part in &wanted {
        // Each part has its own luck, so that leaving one out does not change the others.
        let mut dice = Dice(brief.seed.wrapping_mul(31).wrapping_add(*part as u32 + 7));
        let sound = sound(*part, brief, style, groove, &mut dice);
        push_track(&mut song, sound);
        let mut from = 0;
        for section in &sections {
            let nobody = !section.plays.iter().any(|p| wanted.contains(p));
            if nobody || section.plays.contains(part) {
                let notes = match part {
                    Part::Drums => groove
                        .notes(TimeSig::default(), section.bars)
                        .iter()
                        .map(|n| Hit(n.start, n.len, n.key, n.vel))
                        .collect(),
                    Part::Bass => band.bass(section, &mut dice),
                    Part::Chords => band.chords(section, is_guitar(&song), &mut dice),
                    Part::Pad => band.pad(section),
                    Part::Lead => band.lead(section, &mut dice),
                };
                add_region(&mut song, section, from, notes);
            }
            from += section.bars * BAR;
        }
        if let Some(track) = song.tracks.last_mut() {
            (track.mix.volume, track.mix.pan) = match part {
                Part::Drums => (0.76, 0.0),
                Part::Bass => (0.66, 0.0),
                Part::Chords => (0.62, -0.14),
                Part::Pad => (0.5, 0.12),
                Part::Lead => (0.64, 0.08),
            };
        }
    }
    song
}

// ------------------------------------------------------------------------------------- the shape

struct Section {
    name: &'static str,
    bars: Tick,
    is_chorus: bool,
    /// The last bar holds the first chord of the key.
    comes_home: bool,
    plays: &'static [Part],
}

fn sections(length: Length) -> Vec<Section> {
    use Part::{Bass, Chords, Lead, Pad};
    let section = |name, bars, plays| Section {
        name,
        bars,
        is_chorus: matches!(name, "Chorus" | "Loop"),
        comes_home: name == "Ending",
        plays,
    };
    let intro = || section("Intro", 4, &[Chords, Pad]);
    let verse = || section("Verse", 8, &[Part::Drums, Bass, Chords]);
    let chorus = || section("Chorus", 8, &ALL_PARTS);
    let ending = || section("Ending", 4, &[Bass, Chords, Pad]);
    match length {
        Length::Loop => vec![section("Loop", 8, &ALL_PARTS)],
        Length::Short => vec![intro(), verse(), chorus(), ending()],
        Length::Full => vec![
            intro(),
            verse(),
            chorus(),
            verse(),
            chorus(),
            section("Break", 4, &[Chords, Lead]),
            chorus(),
            ending(),
        ],
    }
}

// ------------------------------------------------------------------------------------- the sounds

fn sound(
    part: Part,
    brief: &Brief,
    style: &Style,
    groove: &grooves::Groove,
    dice: &mut Dice,
) -> Patch {
    if part == Part::Drums {
        return groove.patch();
    }
    // The dice are thrown in any case, or a chosen sound would change the notes.
    let usual = dice.pick(style.usual(part));
    let asked = brief.sounds.get(&part).and_then(|id| find_patch(id));
    let category = match part {
        Part::Bass => Category::Bass,
        Part::Pad => Category::Pads,
        Part::Lead => Category::Leads,
        _ => Category::Keys,
    };
    asked
        .cloned()
        .unwrap_or_else(|| sounds::pick(category, &[usual]))
}

fn is_guitar(song: &Project) -> bool {
    song.tracks
        .last()
        .is_some_and(|t| t.patch.category == Category::Guitar)
}

// ------------------------------------------------------------------------------------- the chords

/// Semitones above the key, and the chord tones above that.
#[derive(Clone, Debug)]
struct Chord {
    root: u8,
    tones: &'static [u8],
}

impl Chord {
    fn third(&self) -> u8 {
        *self
            .tones
            .iter()
            .find(|t| (2..=5).contains(*t))
            .unwrap_or(&7)
    }
    fn fifth(&self) -> u8 {
        *self
            .tones
            .iter()
            .find(|t| (6..=8).contains(*t))
            .unwrap_or(&7)
    }
    fn is_power(&self) -> bool {
        self.tones.len() == 2
    }
}

/// Tall chords leave the fifth to the bass, as two hands would.
fn tones(kind: &str) -> &'static [u8] {
    match kind {
        "m" => &[0, 3, 7],
        "5" => &[0, 7],
        "6" => &[0, 4, 7, 9],
        "7" => &[0, 4, 7, 10],
        "m7" => &[0, 3, 7, 10],
        "maj7" => &[0, 4, 7, 11],
        "9" => &[0, 4, 10, 14],
        "m9" => &[0, 3, 10, 14],
        "maj9" => &[0, 4, 11, 14],
        "add9" => &[0, 4, 7, 14],
        "13" => &[0, 4, 10, 21],
        "7b9" => &[0, 4, 10, 13],
        "m7b5" => &[0, 3, 6, 10],
        "sus2" => &[0, 2, 7],
        _ => &[0, 4, 7],
    }
}

fn chords_of(style: &Style, minor: bool) -> &[String] {
    if minor {
        &style.minor_key
    } else {
        &style.major
    }
}

/// `0:m9 5:9` is one bar of the key's own chord and one of the fourth.
fn sequence(text: &str) -> Vec<Chord> {
    text.split(' ')
        .map(|chord| {
            let (root, kind) = chord.split_once(':').unwrap_or((chord, ""));
            Chord {
                root: root.parse().unwrap_or(0),
                tones: tones(kind),
            }
        })
        .collect()
}

/// The keys of a chord around `middle`, with as little movement from the last ones as there can be.
fn voice(key: u8, chord: &Chord, last: &[u8], middle: u8) -> Vec<u8> {
    let inversion = |lowest: u8| -> Vec<u8> {
        let mut keys: Vec<u8> = chord
            .tones
            .iter()
            .map(|t| lowest + (key + chord.root + t + 120 - lowest) % 12)
            .collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    };
    let cost = |keys: &Vec<u8>| -> u32 {
        let centre: u32 =
            keys.iter().map(|k| u32::from(*k)).sum::<u32>() / keys.len().max(1) as u32;
        let moved: u32 = keys
            .iter()
            .zip(last)
            .map(|(a, b)| u32::from(a.abs_diff(*b)))
            .sum();
        // Two notes next to each other at the bottom sound like mud.
        let mud = keys.windows(2).take(1).any(|w| w[1] - w[0] < 3);
        moved * 2 + centre.abs_diff(u32::from(middle)) * 3 + if mud { 12 } else { 0 }
    };
    (middle - 12..=middle + 2)
        .map(inversion)
        .min_by_key(cost)
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------------- the players

/// `(start, length, key, velocity)`.
struct Hit(Tick, Tick, u8, u8);

struct Band {
    style: &'static Style,
    root: u8,
    minor: bool,
    swing: f32,
    verse: Vec<Chord>,
    chorus: Vec<Chord>,
}

impl Band {
    fn chord(&self, section: &Section, bar: Tick) -> Chord {
        if section.comes_home && bar + 1 == section.bars {
            return sequence(if self.minor { "0:m" } else { "0:" }).remove(0);
        }
        let list = if section.is_chorus {
            &self.chorus
        } else {
            &self.verse
        };
        list[bar as usize % list.len()].clone()
    }

    /// Where a step of a bar begins, with the swing of the drummer.
    fn step(&self, step: usize, of: usize) -> Tick {
        let len = BAR / of as Tick;
        let late = if step % 2 == 1 {
            self.swing * len as f32 / 3.0
        } else {
            0.0
        };
        step as Tick * len + late.round() as Tick
    }

    /// The hits of one written line: what is there, when, and for how long.
    fn read<'a>(
        &'a self,
        line: &'a str,
        bars: usize,
    ) -> impl Iterator<Item = (char, usize, Tick, Tick)> + 'a {
        let steps: Vec<char> = line.chars().collect();
        let of = steps.len() / bars;
        let at = move |step: usize| (step / of) as Tick * BAR + self.step(step % of, of);
        (0..steps.len()).filter_map(move |i| {
            let hit = steps[i];
            if hit == '.' || hit == '-' {
                return None;
            }
            let held = steps[i + 1..].iter().take_while(|s| **s == '-').count();
            Some((hit, i, at(i), at(i + 1 + held) - at(i)))
        })
    }

    fn chords(&self, section: &Section, strummed: bool, dice: &mut Dice) -> Vec<Hit> {
        let line = dice.pick(&self.style.chords.bars).clone();
        let (mut hits, mut last) = (vec![], vec![]);
        for bar in 0..section.bars {
            let chord = self.chord(section, bar);
            let keys = if chord.is_power() {
                let root = 40 + (self.root + chord.root + 120 - 40) % 12;
                vec![root, root + 7, root + 12]
            } else {
                voice(self.root, &chord, &last, 60)
            };
            let from = bar * BAR;
            if section.comes_home && bar + 1 == section.bars {
                hits.extend(
                    keys.iter()
                        .enumerate()
                        .map(|(i, k)| Hit(from + i as Tick * 40, BAR - 200, *k, 66)),
                );
                break;
            }
            for (hit, _, at, len) in self.read(&line, 1) {
                let (soft, late) = (hit == 'o', dice.loose());
                for (i, key) in keys.iter().enumerate() {
                    // Down strokes start with the low string, up strokes with the high one.
                    let order = if soft { keys.len() - 1 - i } else { i };
                    let strum = if strummed { order as Tick * 14 } else { 0 };
                    let vel = if soft { 56 } else { 76 } + dice.below(9) as u8;
                    hits.push(Hit(from + at + late + strum, len - 10, *key, vel));
                }
            }
            last = keys;
        }
        hits
    }

    /// One chord a bar, held.
    fn pad(&self, section: &Section) -> Vec<Hit> {
        let mut last = vec![];
        let bar = |bar: Tick| {
            let chord = self.chord(section, bar);
            last = voice(self.root, &chord, &last, 66);
            last.iter()
                .map(|k| Hit(bar * BAR, BAR - 20, *k, 58))
                .collect::<Vec<_>>()
        };
        (0..section.bars).flat_map(bar).collect()
    }

    fn bass(&self, section: &Section, dice: &mut Dice) -> Vec<Hit> {
        let line = dice.pick(&self.style.bass.bars).clone();
        let deep = |chord: &Chord| LOWEST_BASS + (self.root + chord.root + 120 - LOWEST_BASS) % 12;
        let mut hits: Vec<Hit> = vec![];
        for bar in 0..section.bars {
            let chord = self.chord(section, bar);
            let root = deep(&chord);
            if section.comes_home && bar + 1 == section.bars {
                hits.push(Hit(bar * BAR, BAR - 200, root, 88));
                break;
            }
            for (hit, step, at, len) in self.read(&line, 1) {
                let key = match hit {
                    '5' => root + chord.fifth(),
                    '3' => root + chord.third(),
                    'O' => root + 12,
                    'A' => {
                        let next = deep(&self.chord(section, (bar + 1) % section.bars));
                        if next > LOWEST_BASS {
                            next - 1
                        } else {
                            next + 1
                        }
                    }
                    _ => root,
                };
                let vel = if step == 0 { 96 } else { 76 } + dice.below(9) as u8;
                hits.push(Hit(
                    bar * BAR + at + dice.loose().max(0),
                    len - 12,
                    key,
                    vel,
                ));
            }
        }
        // A bass plays one note at a time, whatever the hands did.
        for i in 1..hits.len() {
            let next = hits[i].0;
            let note = &mut hits[i - 1];
            note.1 = note.1.min(next - note.0).max(1);
        }
        hits
    }

    /// A tune of two bars that comes back: as it was, then an answer, then the first again on its way home.
    fn lead(&self, section: &Section, dice: &mut Dice) -> Vec<Hit> {
        let scale: &[u8] = if self.minor {
            &[0, 3, 5, 7, 10]
        } else {
            &[0, 2, 4, 7, 9]
        };
        let ladder: Vec<u8> = (62..=86)
            .filter(|k| scale.contains(&((k + 120 - self.root) % 12)))
            .collect();
        let near = |key: u8| ladder.partition_point(|k| *k < key).min(ladder.len() - 1) as i32;
        let mut tune = |line: &str| -> Vec<i32> {
            // Small steps mostly, and back when it has gone far.
            let mut at = 0i32;
            line.chars()
                .filter(|c| *c == 'x')
                .map(|_| {
                    let step = [-2, -1, -1, 1, 1, 2, 0][dice.below(7) as usize];
                    at += if (at + step).abs() > 4 { -step } else { step };
                    at
                })
                .collect()
        };
        let (first, answer) = (
            &self.style.lines[0],
            &self.style.lines[self.style.lines.len() - 1],
        );
        let (theme, reply) = (tune(first), tune(answer));
        let mut hits = vec![];
        for pair in 0..section.bars / 2 {
            let is_reply = pair % 4 == 2;
            let (line, steps, middle) = if is_reply {
                (answer, &reply, 77)
            } else {
                (first, &theme, 72)
            };
            let is_last = (pair + 1) * 2 == section.bars;
            let count = steps.len();
            for (n, ((_, step, at, len), offset)) in self.read(line, 2).zip(steps).enumerate() {
                let of = line.len() / 2;
                let chord = self.chord(section, pair * 2 + (step / of) as Tick);
                let place = (near(middle) + offset).clamp(0, ladder.len() as i32 - 1);
                let mut key = ladder[place as usize];
                let is_heavy = step % (of / 2) == 0 || n + 1 == count;
                if is_last && n + 1 == count {
                    key = closest(key, &[self.root]);
                } else if is_heavy {
                    let known: Vec<u8> = chord
                        .tones
                        .iter()
                        .map(|t| (self.root + chord.root + t) % 12)
                        .collect();
                    key = closest(key, &known);
                }
                let vel = if is_heavy { 88 } else { 74 } + dice.below(8) as u8;
                hits.push(Hit(
                    pair * 2 * BAR + at + dice.loose().max(0),
                    len - 16,
                    key,
                    vel,
                ));
            }
        }
        hits
    }
}

/// The nearest key to this one that is one of these notes, in any octave.
fn closest(key: u8, notes: &[u8]) -> u8 {
    (0..=6u8)
        .flat_map(|d| [key - d, key + d])
        .find(|k| notes.contains(&(k % 12)))
        .unwrap_or(key)
}

fn add_region(song: &mut Project, section: &Section, from: Tick, hits: Vec<Hit>) {
    let len = section.bars * BAR;
    let mut ids = regions::Ids(&mut song.next_id);
    let mut region = regions::blank(ids.next(), section.name, from, len);
    region.notes = hits
        .into_iter()
        .map(|Hit(start, length, key, vel)| {
            let start = start.clamp(0, len - 1);
            Note {
                id: ids.next(),
                start,
                len: length.clamp(1, len - start),
                key,
                vel: vel.clamp(1, 127),
                string: 0,
                bends: vec![],
                expr: vec![],
            }
        })
        .collect();
    regions::sort_notes(&mut region.notes);
    if let Some(track) = song.tracks.last_mut() {
        regions::insert(&mut track.regions, region);
    }
}

// ------------------------------------------------------------------------------------- the dice

/// Luck that can be repeated: the same number to begin with, the same throws. SplitMix32.
struct Dice(u32);

impl Dice {
    fn throw(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9);
        let mut z = self.0;
        z = (z ^ (z >> 16)).wrapping_mul(0x21f0_aaad);
        z = (z ^ (z >> 15)).wrapping_mul(0x735a_2d97);
        z ^ (z >> 15)
    }
    fn below(&mut self, end: u32) -> u32 {
        self.throw() % end.max(1)
    }
    fn pick<'a>(&mut self, list: &'a [String]) -> &'a String {
        &list[self.below(list.len() as u32) as usize]
    }
    fn loose(&mut self) -> Tick {
        Tick::from(self.below(LOOSE as u32 * 2 + 1) as i32 - LOOSE)
    }
}
