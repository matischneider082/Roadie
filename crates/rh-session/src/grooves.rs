//! Drummer patterns: `data/grooves.json`, played with a human touch.
//!
//! A pattern has one to four bars. Each drum has a line of steps in which a digit is a hit, 1 being
//! a whisper and 9 the hardest, and anything else is a rest. To add a groove, add it to the JSON.
//! A line may have more steps than the others, for rolls: it still lasts one bar.
//!
//! | field     | meaning                                                              |
//! |-----------|----------------------------------------------------------------------|
//! | `beats`   | length of a bar in quarter notes; 3 with 12 steps is a 6/8 bar       |
//! | `knobs`   | where the knobs stand on a track made for this groove, if not as usual |
//! | `steps`   | steps in a bar, for all lines but rolls                              |
//! | `swing`   | 0..=1, delays every second step, 1 being full triplet swing          |
//! | `lag`     | ticks a drum plays behind (or ahead of) the beat: the drummer's feel |
//! | `loose`   | largest random timing error in ticks                                 |
//! | `breath`  | largest random change in velocity                                    |
//! | `fill`    | replaces the last bar of every four-bar phrase and of the whole part |
//! | `landing` | extra hits on the first beat after a fill                            |

use crate::sounds;
use rh_model::*;
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

const PHRASE: Tick = 4;
const HIT_LEN: Tick = PPQ / 8;

type Lines = BTreeMap<Drum, String>;

/// General MIDI percussion keys.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
enum Drum {
    Kick = 36,
    Rim = 37,
    Snare = 38,
    Clap = 39,
    LowTom = 41,
    Hat = 42,
    Pedal = 44,
    Tom = 45,
    OpenHat = 46,
    HighTom = 48,
    Crash = 49,
    Ride = 51,
    Tambourine = 54,
    Cowbell = 56,
    /// A conga struck flat and stopped with the hand.
    Slap = 62,
    Conga = 63,
    LowConga = 64,
    Shaker = 70,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Groove {
    pub id: String,
    pub name: String,
    pub blurb: String,
    pub tempo: f32,
    pub kit: Kit,
    /// By name, as in [`MACRO_NAMES`].
    #[serde(default)]
    knobs: BTreeMap<String, f32>,
    beats: Tick,
    steps: usize,
    swing: f32,
    loose: Tick,
    breath: i32,
    lag: BTreeMap<Drum, Tick>,
    bars: Vec<Lines>,
    fill: Lines,
    #[serde(default)]
    landing: Lines,
}

pub fn all() -> &'static [Groove] {
    static ALL: OnceLock<Vec<Groove>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("../data/grooves.json")).expect("groove JSON is valid")
    })
}

pub fn find(id: &str) -> Option<&'static Groove> {
    all().iter().find(|g| g.id == id)
}

impl Groove {
    /// Play the same pattern and kit as Add drummer without touching any project tracks.
    pub fn preview(&self) -> EngineCmd {
        let sig = TimeSig::default();
        let ticks = sig.bar_ticks() * PHRASE;
        let mut region = crate::regions::blank(0, &self.name, 0, ticks);
        region.notes = self.notes(sig, PHRASE);
        crate::regions::Ids(&mut 1).renew(&mut region);
        EngineCmd::PreviewGroove {
            track: EngineTrack {
                id: 0,
                patch: self.patch(),
                mix: Mix {
                    volume: 0.68,
                    ..Mix::default()
                },
                events: crate::compile::compile(&[region]),
            },
            bpm: self.tempo,
            ticks,
        }
    }

    pub fn info(&self) -> GrooveInfo {
        GrooveInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            blurb: self.blurb.clone(),
            tempo: self.tempo,
        }
    }

    /// How far every second sixteenth is delayed, for others who play along. Grooves in triplets have none.
    pub fn sixteenth_swing(&self) -> f32 {
        if self.steps == 16 {
            self.swing
        } else {
            0.0
        }
    }

    /// The sound of a track made for this groove.
    pub fn patch(&self) -> Patch {
        let mut patch = sounds::drums(self.kit);
        for (value, name) in patch.macros.iter_mut().zip(MACRO_NAMES) {
            if let Some(wanted) = self.knobs.get(&name.to_lowercase()) {
                *value = *wanted;
            }
        }
        patch
    }

    /// The length of one pattern bar when played in `sig`. Patterns in six keep their eighths in
    /// compound time and become triplets, two bars to a 4/4 bar, everywhere else.
    fn bar_ticks(&self, sig: TimeSig) -> Tick {
        let in_six = self.beats == 3;
        let compound = sig.den == 8 && sig.num.is_multiple_of(3);
        if in_six && !compound {
            PPQ * 2
        } else {
            PPQ * self.beats
        }
    }

    /// Notes for `bars` bars, starting at 0 and all inside. Ids are left for the caller.
    pub fn notes(&self, sig: TimeSig, bars: Tick) -> Vec<Note> {
        let song_bar = sig.bar_ticks();
        let own_bar = self.bar_ticks(sig);
        // Long bars take several pattern bars, short ones the beginning of one.
        let per_bar = (song_bar + own_bar - 1) / own_bar;
        let mut notes = vec![];
        for bar in 0..bars {
            let last_of_phrase = bar % PHRASE == PHRASE - 1 || (bar == bars - 1 && bars > 1);
            let after_fill = bar > 0 && bar % PHRASE == 0;
            for part in 0..per_bar {
                let index = bar * per_bar + part;
                let from = bar * song_bar + part * own_bar;
                let to = (from + own_bar).min((bar + 1) * song_bar);
                let play_fill = last_of_phrase && part == per_bar - 1;
                let lines = if play_fill {
                    &self.fill
                } else {
                    &self.bars[index as usize % self.bars.len()]
                };
                self.play(lines, index, from, to, own_bar, &mut notes);
                if after_fill && part == 0 {
                    self.play(&self.landing, index, from, to, own_bar, &mut notes);
                }
            }
        }
        let end = bars * song_bar;
        notes
            .iter_mut()
            .for_each(|n| n.start = n.start.clamp(0, end - 1));
        crate::regions::sort_notes(&mut notes);
        notes
    }

    fn play(&self, lines: &Lines, bar: Tick, from: Tick, to: Tick, len: Tick, out: &mut Vec<Note>) {
        for (&drum, line) in lines {
            let step_ticks = len / line.len().max(1) as Tick;
            for (step, digit) in line.bytes().enumerate().filter(|(_, c)| c.is_ascii_digit()) {
                let at = step as Tick * step_ticks;
                if from + at >= to {
                    break;
                }
                let mut dice = Dice::new(&self.id, [bar as u32, step as u32, drum as u32]);
                let lag = self.lag.get(&drum).copied().unwrap_or(0);
                let slip = dice.roll(self.loose as i32) as Tick;
                let vel = (digit - b'0') as i32 * 13 + 4 + dice.roll(self.breath);
                out.push(Note {
                    id: 0,
                    start: from + at + self.swing_at(at, len) + lag + slip,
                    len: HIT_LEN,
                    key: drum as u8,
                    vel: vel.clamp(1, 127) as u8,
                    string: 0,
                    bends: vec![],
                    expr: vec![],
                });
            }
        }
    }

    /// How late swing makes a place in a bar of `len` ticks: every second step the most, the
    /// strokes of a roll in between accordingly.
    fn swing_at(&self, at: Tick, len: Tick) -> Tick {
        let step = len / self.steps as Tick;
        let late = (self.swing * step as f32 / 3.0).round() as Tick;
        let from_pair = at % (2 * step);
        late * from_pair.min(2 * step - from_pair) / step
    }
}

/// The same groove always comes out the same, but no two bars of it do.
struct Dice(u32);

impl Dice {
    fn new(groove: &str, place: [u32; 3]) -> Self {
        let bytes = groove.bytes().map(u32::from).chain(place);
        Self(bytes.fold(0x811C_9DC5, |h, b| (h ^ b).wrapping_mul(0x0100_0193)))
    }

    /// `-most..=most`, small values more likely than large ones.
    fn roll(&mut self, most: i32) -> i32 {
        (self.die(most) + self.die(most)) / 2
    }

    fn die(&mut self, most: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as i32 % (2 * most + 1) - most
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOUR: TimeSig = TimeSig { num: 4, den: 4 };
    const SIX: TimeSig = TimeSig { num: 6, den: 8 };

    #[test]
    fn patterns_are_well_formed() {
        assert!(all().len() >= 8);
        for g in all() {
            assert!((1..=4).contains(&g.bars.len()), "{}", g.id);
            assert_eq!(PPQ * g.beats % g.steps as Tick, 0, "{}", g.id);
            for (knob, value) in &g.knobs {
                let known = MACRO_NAMES.iter().any(|n| n.to_lowercase() == *knob);
                assert!(known && (0.0..=1.0).contains(value), "{}: {knob}", g.id);
            }
            for (drum, line) in g.bars.iter().chain([&g.fill]).flatten() {
                let (steps, bar) = (line.len(), (PPQ * g.beats) as usize);
                let roll = steps > g.steps && bar % steps == 0;
                assert!(steps == g.steps || roll, "{} {drum:?}: {line}", g.id);
                assert!(
                    line.bytes().all(|c| c == b'.' || c.is_ascii_digit()),
                    "{line}"
                );
            }
            assert!(g.bars.iter().all(|b| *b != g.fill), "{} has no fill", g.id);
        }
    }

    #[test]
    fn every_groove_fills_the_length_in_every_meter() {
        for sig in [
            FOUR,
            SIX,
            TimeSig { num: 3, den: 4 },
            TimeSig { num: 5, den: 4 },
            TimeSig { num: 12, den: 8 },
        ] {
            let bar = sig.bar_ticks();
            for g in all() {
                for bars in [1, 2, 7, 16] {
                    let notes = g.notes(sig, bars);
                    assert!(notes.iter().all(|n| (0..bars * bar).contains(&n.start)));
                    for b in 0..bars {
                        let hits = notes.iter().filter(|n| n.start / bar == b).count();
                        assert!(hits >= 3, "{} bar {b} of {bars} in {sig:?}: {hits}", g.id);
                    }
                }
            }
        }
    }

    #[test]
    fn six_eight_becomes_triplets_in_four() {
        let g = find("slow-soul-68").unwrap();
        let snares = |sig| -> Vec<Tick> {
            let loud = |n: &Note| n.key == 38 && n.vel > 80;
            g.notes(sig, 1)
                .iter()
                .filter(|n| loud(n))
                .map(|n| n.start)
                .collect()
        };
        // On the second big beat of 6/8, and on two and four in 4/4, a little late.
        let near = |ticks: Vec<Tick>, beats: &[Tick]| {
            ticks.len() == beats.len()
                && ticks
                    .iter()
                    .zip(beats)
                    .all(|(t, b)| (0..60).contains(&(t - b)))
        };
        assert!(near(snares(SIX), &[1440]), "{:?}", snares(SIX));
        assert!(near(snares(FOUR), &[960, 2880]), "{:?}", snares(FOUR));
    }

    /// The sixteenths on which a drum is struck hard in a bar of 4/4, whatever its feel.
    fn accents(id: &str, bar: Tick, drum: Drum) -> Vec<Tick> {
        let notes = find(id).unwrap().notes(FOUR, 4);
        let sixteenth = |n: &Note| (n.start + 60).div_euclid(240) - bar * 16;
        let hard = |n: &&Note| n.key == drum as u8 && n.vel > 72;
        let struck = notes.iter().filter(hard).map(sixteenth);
        struck.filter(|s| (0..16).contains(s)).collect()
    }

    #[test]
    fn patterns_have_what_makes_their_style() {
        use Drum::*;
        for bar in 0..3 {
            assert_eq!(accents("dembow", bar, Kick), [0, 4, 8, 12]);
            assert_eq!(accents("dembow", bar, Snare), [3, 6, 11, 14]);
            assert_eq!(accents("one-drop", bar, Kick), [4, 12], "not on the one");
            assert_eq!(accents("trap-half-time", bar, Clap), [8]);
            assert_eq!(accents("train-beat", bar, Snare), [2, 6, 10, 14]);
            assert_eq!(accents("son-clave", bar, Rim), [0, 3, 6, 10, 12]);
            for id in ["eighties-snare", "blues-shuffle", "double-kick"] {
                assert_eq!(accents(id, bar, Snare), [4, 12], "{id}");
            }
        }
    }

    #[test]
    fn amapiano_leaves_the_low_notes_to_the_player() {
        let notes = find("amapiano").unwrap().notes(FOUR, 8);
        let low = [Drum::LowTom, Drum::Tom, Drum::LowConga].map(|d| d as u8);
        assert!(!notes.iter().any(|n| low.contains(&n.key)));
    }

    #[test]
    fn rolls_are_even_and_grow() {
        let notes = find("trap-half-time").unwrap().notes(FOUR, 4);
        let hats: Vec<&Note> = notes.iter().filter(|n| n.key == 42).collect();
        // The last four strokes of the second bar are thirty-seconds.
        let end = hats.iter().filter(|n| n.start < 2 * 3840 - 60).count();
        let roll = &hats[end - 4..end];
        assert!(roll
            .windows(2)
            .all(|w| (105..=135).contains(&(w[1].start - w[0].start))));
        assert!(roll[3].vel > roll[0].vel + 20);
    }

    #[test]
    fn swing_carries_rolls_along() {
        let groove = |swing| Groove {
            swing,
            ..serde_json::from_value(serde_json::json!({
                "id": "x", "name": "X", "blurb": "", "tempo": 90, "kit": "studio", "beats": 4,
                "steps": 16, "swing": 0, "loose": 0, "breath": 0, "lag": {}, "bars": [], "fill": {}
            }))
            .unwrap()
        };
        let at = |swing, tick| tick + groove(swing).swing_at(tick, 3840);
        assert_eq!([0, 240, 480, 720].map(|t| at(0.0, t)), [0, 240, 480, 720]);
        // On the last triplet of each pair, as before there were rolls.
        assert_eq!([0, 240, 480, 720].map(|t| at(1.0, t)), [0, 320, 480, 800]);
        assert_eq!([120, 360].map(|t| at(1.0, t)), [160, 400]);
    }

    #[test]
    fn a_groove_sets_the_knobs_of_its_own_kit() {
        let (plain, big) = (
            find("straight-pop").unwrap(),
            find("eighties-snare").unwrap(),
        );
        assert_eq!(plain.patch(), sounds::drums(Kit::Studio));
        assert_eq!(big.patch().macros[3], big.knobs["space"]);
        assert_eq!(big.patch().id, plain.patch().id);
    }

    #[test]
    fn hits_breathe() {
        let notes = find("straight-pop").unwrap().notes(FOUR, 8);
        let bar = |b: Tick| -> Vec<(Tick, u8, u8)> {
            let inside = notes.iter().filter(|n| (n.start + 60) / 3840 == b);
            inside.map(|n| (n.start - b * 3840, n.key, n.vel)).collect()
        };
        assert_ne!(
            bar(0),
            bar(2),
            "same bar of the pattern, different performance"
        );
        assert_eq!(notes, find("straight-pop").unwrap().notes(FOUR, 8));
        let hats: Vec<_> = notes
            .iter()
            .filter(|n| n.key == 42)
            .map(|n| n.vel)
            .collect();
        assert!(hats.iter().max().unwrap() - hats.iter().min().unwrap() > 30);
    }
}
